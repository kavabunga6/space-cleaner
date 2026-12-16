use super::*;
use std::{
    fs,
    path::PathBuf,
    sync::atomic::AtomicU64,
    time::{Duration, SystemTime},
};

// Only files created under this per-test root are submitted for permanent removal.
struct Fixture {
    root: PathBuf,
    service: Service,
    args: Value,
}

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = crate::test_temp_dir().join(format!(
            "space-cleaner-filter-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let service = Service::new(0, &root);
        service.state.write().unwrap().picked = Some(root.to_str().unwrap().into());
        Self {
            root,
            service,
            args: json!({}),
        }
    }

    fn old(&self, path: &str, bytes: u64) {
        let file = fs::File::create_new(self.root.join(path)).unwrap();
        file.set_len(bytes).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(370 * 86_400))
            .unwrap();
    }

    fn open(&mut self, token: u64, query: &str) -> Value {
        if self.args["generation"].is_null() {
            let scanned = self
                .service
                .request("scan", &json!({"path":self.root}))
                .unwrap();
            self.args["generation"] = scanned["generation"].clone();
        }
        self.args["token"] = json!(token);
        self.args["mode"] = json!("old");
        self.args["query"] = json!(query);
        self.args["revision"] = json!(0);
        self.args["current"] = json!(0);
        self.request("cleanupOpen", json!({"parent":0})).unwrap()
    }

    fn request(&self, cmd: &str, extra: Value) -> Response {
        let mut args = self.args.clone();
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        self.service.request(cmd, &args)
    }

    fn select(&mut self, id: &Value, checked: bool) -> Value {
        let result = self
            .request("cleanupSelect", json!({"id":id, "checked":checked}))
            .unwrap();
        self.args["revision"] = result["summary"]["revision"].clone();
        self.args["count"] = result["summary"]["count"].clone();
        result
    }

    fn page(&self, parent: &Value) -> Value {
        self.request("cleanupPage", json!({"parent":parent}))
            .unwrap()
    }

    fn confirmation(&self) -> Value {
        let mut args = self.args.clone();
        args["confirmed"] = json!("deleteFiles");
        args
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}

#[test]
fn filtered_tree_selects_unloaded_pages_and_removes_only_reviewed_files() {
    let mut test = Fixture::new();
    let folder = test.root.join("cache/deep/leaf");
    fs::create_dir_all(&folder).unwrap();
    for n in 0..521 {
        test.old(&format!("cache/deep/leaf/item-{n:03}.tmp"), 3);
    }
    test.old("item-top.tmp", 11);
    test.old("cache/deep/item-\u{202e}unsafe.tmp", 7);
    test.old("cache/deep/leaf/keep.tmp", 20);
    fs::write(folder.join("item-fresh.tmp"), b"fresh").unwrap();
    let top = test.open(1, "ITEM-");
    assert_eq!(top["summary"]["total"], 523);
    assert_eq!(top["summary"]["available"], 522);
    assert_eq!(top["summary"]["protected"], 1);
    assert_eq!(top["total"], 2);
    let branch = &top["items"][0];
    assert_eq!(branch["name"], "cache");
    assert_eq!(branch["files"], 522);
    assert_eq!(branch["size"], 521 * 3 + 7);
    let cache = &branch["id"];
    let deep = &test.page(cache)["items"][0]["id"];
    let children = test.page(deep);
    let leaf = &children["items"][0]["id"];
    let blocked = &children["items"][1];
    assert_eq!(blocked["blocked"], true);
    assert!(test
        .request("cleanupSelect", json!({"id":blocked["id"],"checked":true}))
        .is_err());

    let first = test.page(leaf);
    assert_eq!(first["items"].as_array().unwrap().len(), PAGE);
    assert_eq!(first["total"], 521);
    let selected = test.select(leaf, true);
    assert_eq!(selected["summary"]["count"], 521);
    assert_eq!(selected["summary"]["size"], 521 * 3);
    assert_eq!(test.page(&json!(0))["items"][0]["chosen"], 521);
    assert_eq!(test.select(cache, false)["summary"]["count"], 0);
    assert_eq!(test.page(deep)["items"][0]["chosen"], 0);

    let all = test.select(&json!(0), true);
    assert_eq!(all["summary"]["count"], 522);
    assert_eq!(all["summary"]["size"], 521 * 3 + 11);
    let later = test.request("cleanupPage", json!({"offset":480})).unwrap();
    assert_eq!(later["total"], 523);
    assert!(later["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item["chosen"] == 1));
    let review = test
        .request("cleanupReview", json!({"offset":520}))
        .unwrap();
    assert_eq!(review["total"], 522);
    assert_eq!(review["largest"], 11);
    assert_eq!(review["items"].as_array().unwrap().len(), 2);
    let excluded = &review["items"][1];
    let stale = test.confirmation();
    let changed = test.select(&excluded["id"], false);
    assert_eq!(changed["summary"]["count"], 521);
    assert_eq!(changed["summary"]["size"], 520 * 3 + 11);
    assert_eq!(test.page(&json!(0))["items"][0]["chosen"], 520);
    assert!(test.service.request("deleteFiles", &stale).is_err());
    let confirmation = test.confirmation();
    assert!(test.service.request("deleteFiles", &confirmation).is_err());
    let final_page = test
        .request("cleanupReview", json!({"offset":520}))
        .unwrap();
    assert_eq!(final_page["items"].as_array().unwrap().len(), 1);
    assert_ne!(final_page["items"][0]["id"], excluded["id"]);

    // Even an otherwise matching file added after the scan must survive.
    test.old("cache/deep/leaf/item-new.tmp", 4);
    let result = test.service.request("deleteFiles", &confirmation).unwrap();
    assert_eq!(result["error"], "");
    assert_eq!(result["removed"], 521);
    assert_eq!(result["remaining"], 0);
    assert_eq!(result["stats"]["files"], 4);
    assert_eq!(result["stats"]["bytes"], 3 + 7 + 20 + 5);
    assert!(test.service.request("deleteFiles", &confirmation).is_err());
    assert!(folder.is_dir());
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 4);
    assert!(folder.join(excluded["name"].as_str().unwrap()).is_file());
    assert!(folder.join("item-new.tmp").is_file());
    assert!(folder.join("keep.tmp").is_file());
    assert!(folder.join("item-fresh.tmp").is_file());
    assert!(test
        .root
        .join("cache/deep/item-\u{202e}unsafe.tmp")
        .is_file());
    assert!(!test.root.join("item-top.tmp").exists());
}

#[test]
fn stop_before_worker_start_preserves_every_selected_file() {
    let mut test = Fixture::new();
    test.old("keep.tmp", 4);
    test.open(1, "");
    test.select(&json!(0), true);
    test.request("cleanupReview", json!({})).unwrap();
    test.request("cleanupStop", json!({})).unwrap();
    let result = test
        .service
        .request("deleteFiles", &test.confirmation())
        .unwrap();
    assert_eq!(result["cancelled"], true);
    assert_eq!(result["processed"], 0);
    assert_eq!(result["removed"], 0);
    assert!(test.root.join("keep.tmp").is_file());
}

#[test]
fn changed_filter_revision_and_generation_invalidate_confirmations() {
    let mut test = Fixture::new();
    test.old("match-a.tmp", 3);
    test.old("match-b.tmp", 4);
    let first = test.open(10, "match-a");
    let a = &first["items"][0]["id"];
    test.select(a, true);
    test.request("cleanupReview", json!({})).unwrap();
    let old = test.confirmation();
    let second = test.open(11, "match-b");
    assert_eq!(second["summary"]["count"], 0);
    assert!(test.request("cleanupOpen", json!({"token":10})).is_err());
    assert!(test
        .request("cleanupSelect", json!({"id":a,"checked":true}))
        .is_err());
    test.select(&json!(0), true);
    test.request("cleanupReview", json!({})).unwrap();
    // Same generation, count and revision but a different result set.
    assert!(test.service.request("deleteFiles", &old).is_err());
    test.service.request("cleanupClose", &old).unwrap();
    assert_eq!(test.page(&Value::Null)["summary"]["count"], 1);
    let approved = test.confirmation();
    for (field, invalid) in [
        ("mode", json!("large")),
        ("revision", json!(0)),
        ("count", json!(2)),
        ("ids", json!([a])),
        ("confirmed", json!("trash")),
    ] {
        let mut altered = approved.clone();
        altered[field] = invalid;
        assert!(test.service.request("deleteFiles", &altered).is_err());
    }
    test.request("refresh", json!({"id":0})).unwrap();
    assert!(test.service.request("deleteFiles", &approved).is_err());
    assert!(test.root.join("match-a.tmp").is_file());
    assert!(test.root.join("match-b.tmp").is_file());
}
