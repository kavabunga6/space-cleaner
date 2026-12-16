mod bulk;
mod selection;

use crate::i18n::{Language, Preference};
#[cfg(windows)]
use crate::system;
use crate::{platform, recycle, scan};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering::Relaxed},
        Arc, Mutex, RwLock,
    },
    time::Instant,
};

#[derive(Deserialize, Serialize)]
pub struct Settings {
    auto: bool,
    motion: bool,
    #[serde(default)]
    language: Preference,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            auto: true,
            motion: true,
            language: Preference::System,
        }
    }
}

#[derive(Default)]
struct Session {
    progress: Option<Arc<scan::Progress>>,
    index: Option<scan::Index>,
    generation: u64,
    root: String,
    picked: Option<String>,
}

pub struct Service {
    state: RwLock<Session>,
    done: AtomicU64,
    selection: Mutex<selection::Workspace>,
    operation: Mutex<()>,
    hwnd: isize,
    prefs: PathBuf,
}

type Response = Result<Value, String>;

fn number(v: &Value) -> Result<u32, String> {
    v.as_u64()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(|| tr!("Неизвестный объект.", "Unknown item.").into())
}
fn string(v: &Value) -> Result<&str, String> {
    v.as_str()
        .ok_or_else(|| tr!("Ожидалась строка.", "Expected a text value.").into())
}

// A bounded slice of the hierarchy for the radial visualization.
fn branches(index: &scan::Index, id: u32, total: u64, depth: u8) -> Vec<Value> {
    index
        .branches(id, 32)
        .into_iter()
        .enumerate()
        .take_while(|(i, (_, _, n, _))| *n > 0 && (*i < 6 || *n >= total / 240))
        .map(|(_, (id, name, size, dir))| {
            let children = if dir && depth > 1 && size > total / 120 {
                branches(index, id, total, depth - 1)
            } else {
                vec![]
            };
            json!({"id":id,"name":name,"size":size,"dir":dir,"children":children})
        })
        .collect()
}

fn home() -> Option<String> {
    #[cfg(windows)]
    {
        None
    }
    #[cfg(unix)]
    {
        platform::home()
    }
}
pub(crate) fn same_file(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if a.dev() != b.dev() || a.ino() != b.ino() {
            return false;
        }
    }
    a.file_type() == b.file_type()
        && a.len() == b.len()
        && a.modified().ok() == b.modified().ok()
        && a.created().ok() == b.created().ok()
}
impl Session {
    fn publish(&mut self, location: &Path, start: Instant) -> Value {
        let index = self.index.as_ref().expect("index committed");
        let current = location
            .ancestors()
            .find_map(|p| index.find_directory(p))
            .unwrap_or(0);
        self.generation += 1;
        json!({"generation":self.generation,"current":current,"stats":index.stats(),"ms":start.elapsed().as_millis()})
    }
}
impl Service {
    pub fn new(hwnd: isize, dir: &Path) -> Self {
        Self {
            state: RwLock::default(),
            done: AtomicU64::default(),
            selection: Mutex::default(),
            operation: Mutex::new(()),
            hwnd,
            prefs: dir.join("preferences.json"),
        }
    }

    fn start(&self, root: &str) -> Response {
        let progress = Arc::new(scan::Progress::default());
        let generation;
        {
            let _guard = self.operation.try_lock().map_err(|_| {
                tr!(
                    "Дождитесь завершения операции.",
                    "Wait for the current operation to finish."
                )
            })?;
            let mut s = self.state.write().unwrap();
            if s.progress.is_some() {
                return Err(tr!("Сканирование уже идёт.", "A scan is already running.").into());
            }
            if root.is_empty()
                || (s.picked.as_deref() != Some(root)
                    && home().as_deref() != Some(root)
                    && s.root != root
                    && !platform::drives().iter().any(|d| d["path"] == root))
            {
                return Err(tr!(
                    "Выберите диск или папку заново.",
                    "Select the drive or folder again."
                )
                .into());
            }
            s.generation += 1;
            generation = s.generation;
            self.selection.lock().unwrap().clear();
            s.root = root.into();
            s.progress = Some(progress.clone());
            s.index = None;
        }
        let start = Instant::now();
        let scanned = scan::scan(Path::new(root), &progress);
        let mut s = self.state.write().unwrap();
        s.progress = None;
        if progress.cancel.load(Relaxed) {
            return Ok(Value::Null);
        }
        let index = scanned?;
        let stats = index.stats();
        s.index = Some(index);
        Ok(json!({"generation":generation, "stats":stats, "ms":start.elapsed().as_millis()}))
    }

    fn index<'a>(&self, state: &'a Session, args: &Value) -> Result<&'a scan::Index, String> {
        if args["generation"] != state.generation {
            return Err(tr!("Результаты устарели.", "These results are out of date.").into());
        }
        state
            .index
            .as_ref()
            .ok_or_else(|| tr!("Сначала просканируйте диск.", "Scan a drive first.").into())
    }

    fn refresh(&self, args: &Value) -> Response {
        let start = Instant::now();
        let id = number(&args["id"])?;
        let progress = Arc::new(scan::Progress::default());
        let (path, current) = {
            let mut s = self.state.write().unwrap();
            let index = self.index(&s, args)?;
            let path = index
                .path(id)
                .ok_or(tr!("Неизвестная папка.", "Unknown folder."))?;
            if index.find_directory(&path) != Some(id) {
                return Err(tr!("Выберите папку.", "Select a folder.").into());
            }
            let current = index
                .path(number(&args["current"])?)
                .ok_or(tr!("Неизвестная папка.", "Unknown folder."))?;
            s.progress = Some(progress.clone());
            (path, current)
        };
        // Keep the old snapshot intact on cancellation or access errors.
        let fresh = scan::scan(&path, &progress);
        let mut s = self.state.write().unwrap();
        s.progress = None;
        if progress.cancel.load(Relaxed) {
            return Ok(Value::Null);
        }
        let index = s
            .index
            .as_mut()
            .ok_or(tr!("Повторите анализ.", "Scan again."))?;
        index.replace_subtree(id, fresh?)?;
        Ok(s.publish(&current, start))
    }

    fn cleanup(&self, args: &Value, permanent: bool) -> Response {
        self.done.store(0, Relaxed);
        if args["confirmed"] != if permanent { "deleteFiles" } else { "trash" } {
            return Err(tr!(
                "Не подтверждён способ очистки.",
                "Confirm the cleanup method."
            )
            .into());
        }
        let ids = args["ids"]
            .as_array()
            .ok_or(tr!("Нет выбранных объектов.", "No items selected."))?;
        if ids.is_empty() || ids.len() > 500 {
            return Err(tr!("Выберите от 1 до 500 объектов.", "Select 1 to 500 items.").into());
        }
        let mut seen = HashSet::new();
        let mut paths = Vec::new();
        let mut plans = Vec::new();
        #[cfg(windows)]
        let mut identities = Vec::new();
        let mut issues = Vec::new();
        let mut absent = Vec::new();
        let mut current = PathBuf::new();
        {
            let state = self.state.read().unwrap();
            let index = self.index(&state, args)?;
            current.push(
                index
                    .path(number(&args["current"])?)
                    .ok_or(tr!("Неизвестная папка.", "Unknown folder."))?,
            );
            // Validate the entire selection before walking a single directory.
            // An overlapping parent and child must never yield two removal plans.
            let mut selected = Vec::with_capacity(ids.len());
            for value in ids {
                let id = number(value)?;
                let path = index.path(id).filter(|_| id != 0).ok_or(tr!(
                    "Нельзя удалить корень анализа.",
                    "You cannot delete the scan root."
                ))?;
                if !seen.insert(path.clone()) {
                    return Err(
                        tr!("Повторяющийся объект.", "The same item was selected twice.").into(),
                    );
                }
                selected.push((id, path));
            }
            if seen
                .iter()
                .any(|path| path.ancestors().skip(1).any(|p| seen.contains(p)))
            {
                return Err(tr!(
                    "Выберите папку или объекты внутри неё по отдельности.",
                    "Select either the folder or individual items inside it."
                )
                .into());
            }
            for (id, path) in selected {
                let meta = match fs::symlink_metadata(&path) {
                    Ok(m) => m,
                    Err(e) => {
                        if e.kind() == std::io::ErrorKind::NotFound {
                            absent.push(id)
                        }
                        issues.push(format!("{} — {e}", path.display()));
                        continue;
                    }
                };
                if !index.matches_file(id, &meta) {
                    issues.push(tr_format!(
                        "Объект изменился — {}",
                        "Item changed — {}",
                        path.display()
                    ));
                    continue;
                }
                if let Err(e) = recycle::validate(&path) {
                    issues.push(e);
                    continue;
                }
                if permanent {
                    let (size, files, skipped) = index
                        .selection_info(id)
                        .ok_or(tr!("Обновите папку.", "Refresh the folder."))?;
                    if skipped != 0 {
                        issues.push(tr_format!(
                            "В папке есть пропущенные объекты — {}",
                            "This folder contains skipped items — {}",
                            path.display()
                        ));
                        continue;
                    }
                    let children = index.descendants(id);
                    let mut checked = HashSet::new();
                    let verified = crate::permanent::prepare(
                        &path,
                        &meta,
                        size,
                        files,
                        |p, m| {
                            children.get(p).is_some_and(|&child| {
                                checked.insert(child) && index.matches_file(child, m)
                            })
                        },
                        #[cfg(windows)]
                        |p| {
                            if p == path {
                                Some(index.identity(id))
                            } else {
                                children.get(p).map(|&child| index.identity(child))
                            }
                        },
                    );
                    match verified {
                        Ok(plan) if checked.len() == children.len() => plans.push(plan),
                        Ok(_) => {
                            issues.push(tr_format!(
                                "Состав папки изменился — {}",
                                "Folder contents changed — {}",
                                path.display()
                            ));
                            continue;
                        }
                        Err(e) => {
                            issues.push(format!("{} — {e}", path.display()));
                            continue;
                        }
                    }
                } else {
                    #[cfg(windows)]
                    identities.push(index.identity(id));
                }
                paths.push((id, path, meta));
            }
        }
        self.done.store((ids.len() - paths.len()) as u64, Relaxed);
        let mut changed_dirs = Vec::new();
        if !paths.is_empty() {
            let result = if permanent {
                crate::permanent::delete(&plans, &self.done)
            } else {
                let confirmed = paths
                    .iter()
                    .map(|(_, p, m)| (p.clone(), m.clone()))
                    .collect::<Vec<_>>();
                recycle::recycle(
                    &confirmed,
                    self.hwnd,
                    &self.done,
                    #[cfg(windows)]
                    &identities,
                )
            };
            if let Err(e) = result {
                issues.insert(0, e)
            }
        }
        drop(plans);
        // Verify absence even on partial success. If permanent deletion
        // stopped halfway inside a directory, update that directory only.
        for (id, path, meta) in &paths {
            match fs::symlink_metadata(path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => absent.push(*id),
                Err(e) => issues.push(tr_format!(
                    "Не удалось проверить результат для «{}» — {e}",
                    "Could not verify the result for “{}” — {e}",
                    path.display()
                )),
                Ok(m) => {
                    if issues.is_empty() {
                        issues.push(tr_format!(
                            "Путь всё ещё существует. Обновите папку — {}",
                            "The path still exists. Refresh the folder — {}",
                            path.display()
                        ));
                    }
                    if permanent && meta.is_dir() && m.is_dir() {
                        match scan::scan(path, &scan::Progress::default()) {
                            Ok(fresh) => changed_dirs.push((path, fresh)),
                            Err(e) => issues.push(e),
                        }
                    }
                }
            }
        }
        let start = Instant::now();
        let mut s = self.state.write().unwrap();
        let index = s
            .index
            .as_mut()
            .ok_or(tr!("Повторите анализ.", "Scan again."))?;
        index.remove_subtrees(&absent)?;
        for (path, fresh) in changed_dirs {
            if let Some(id) = index.find_directory(path) {
                // Compaction can reuse IDs. Always publish a new generation
                // after it, even when a remaining branch cannot be refreshed.
                if let Err(e) = index.replace_subtree(id, fresh) {
                    issues.push(e);
                }
            }
        }
        let mut result = s.publish(&current, start);
        result["remaining"] = json!(ids.len() - absent.len());
        result["error"] = json!(issues.into_iter().take(3).collect::<Vec<_>>().join("\n"));
        Ok(result)
    }

    #[cfg(windows)]
    fn system_change(&self, cmd: &str, args: &Value) -> Response {
        if args["confirmed"] != cmd {
            return Err(tr!(
                "Подтвердите выбранное действие.",
                "Confirm the selected action."
            )
            .into());
        }
        let id = string(&args["id"])?;
        let backup = self.prefs.with_file_name("MenuBackups");
        // Each operation rechecks its opaque ID against current registrations.
        match cmd {
            "uninstall" => system::uninstall(id),
            "toggleMenu" => system::set_disabled(
                id,
                args["disabled"]
                    .as_bool()
                    .ok_or(tr!("Не указан режим.", "No mode specified."))?,
            ),
            "removeMenu" => system::remove_menu(id, &backup),
            "restoreMenu" => system::restore_menu(id, &backup),
            _ => Err(tr!("Неизвестная команда.", "Unknown command.").into()),
        }
        .map(Value::String)
    }

    pub fn request(&self, cmd: &str, a: &Value) -> Response {
        Language::from_tag(a["lang"].as_str()).with(|| self.dispatch(cmd, a))
    }

    fn dispatch(&self, cmd: &str, a: &Value) -> Response {
        let _guard = match cmd {
            "trash" | "deleteFiles" | "refresh" | "pick" | "uninstall" | "toggleMenu"
            | "removeMenu" | "restoreMenu" | "save" => {
                Some(self.operation.try_lock().map_err(|_| {
                    tr!(
                        "Дождитесь завершения операции.",
                        "Wait for the current operation to finish."
                    )
                })?)
            }
            _ => None,
        };
        match cmd {
            "init" => {
                let settings: Settings = fs::read(&self.prefs)
                    .ok()
                    .and_then(|b| serde_json::from_slice(&b).ok())
                    .unwrap_or_default();
                // The first request knows the browser locale but has not yet
                // received the stored preference.
                let language = settings.language.resolve(Language::current());
                let drives = language.with(platform::drives);
                Ok(json!({
                    "platform": std::env::consts::OS, "home": home(),
                    "drives": drives, "settings": settings,
                    "version": env!("CARGO_PKG_VERSION")
                }))
            }
            "save" => {
                let settings: Settings = serde_json::from_value(a.clone()).map_err(|_| {
                    tr!(
                        "Проверьте параметры приложения.",
                        "Check the application settings."
                    )
                })?;
                fs::write(&self.prefs, serde_json::to_vec(&settings).unwrap())
                    .map_err(|e| e.to_string())?;
                Ok(Value::Null)
            }
            "drives" => Ok(json!(platform::drives())),
            "pick" => {
                let path = platform::pick(self.hwnd)?;
                self.state.write().unwrap().picked = path.clone();
                Ok(json!(path))
            }
            "cleanupProgress" => Ok(json!(self.done.load(Relaxed))),
            "cleanupOpen" | "cleanupPage" | "cleanupSelect" | "cleanupReview" | "cleanupStop"
            | "cleanupClose" => self.cleanup_view(cmd, a),
            "refresh" => self.refresh(a),
            "scan" => self.start(string(&a["path"])?),
            "progress" | "cancel" => {
                let s = self.state.read().unwrap();
                let Some(p) = &s.progress else {
                    return Ok(Value::Null);
                };
                if cmd == "cancel" {
                    p.cancel.store(true, Relaxed)
                }
                Ok(json!({
                    "files": p.files.load(Relaxed), "dirs": p.dirs.load(Relaxed),
                    "bytes": p.bytes.load(Relaxed), "skipped": p.skipped.load(Relaxed),
                    "top": p.preview()
                }))
            }
            "list" | "search" => {
                let s = self.state.read().unwrap();
                let index = self.index(&s, a)?;
                let offset = a["offset"]
                    .as_u64()
                    .unwrap_or_default()
                    .min(u32::MAX as u64) as usize;
                let mut page = if cmd == "list" {
                    let id = number(&a["parent"])?;
                    let mut listing = index.list(id, offset, 120);
                    if a["chart"] == true {
                        let size = listing["ancestors"]
                            .as_array()
                            .and_then(|rows| rows.last())
                            .and_then(|r| r["size"].as_u64())
                            .unwrap_or(0);
                        listing["branches"] = json!(branches(index, id, size, 3));
                    }
                    listing
                } else {
                    index.search(string(&a["query"])?, string(&a["mode"])?, offset, 120)
                };
                if let Some(items) = page["items"].as_array_mut() {
                    let protection = recycle::Protection::new();
                    for item in items {
                        if let Some((_, _, skipped)) = index.selection_info(number(&item["id"])?) {
                            item["skipped"] = json!(skipped);
                        }
                        if protection.blocked(string(&item["path"])?) {
                            item["blocked"] = Value::Bool(true);
                        }
                    }
                }
                Ok(page)
            }
            "reveal" => {
                let path = self
                    .index(&self.state.read().unwrap(), a)?
                    .path(number(&a["id"])?)
                    .ok_or(tr!("Файл не найден.", "File not found."))?;
                platform::reveal(&path)?;
                Ok(Value::Null)
            }
            "trash" | "deleteFiles" if a.get("token").is_some() => self.commit_selection(cmd, a),
            "trash" | "deleteFiles" => self.cleanup(a, cmd == "deleteFiles"),
            #[cfg(windows)]
            "programs" => system::programs(),
            #[cfg(windows)]
            "menu" => system::menu(),
            #[cfg(windows)]
            "appsSettings" => {
                platform::apps_settings(self.hwnd)?;
                Ok(Value::Null)
            }
            #[cfg(windows)]
            "uninstall" | "toggleMenu" | "removeMenu" | "restoreMenu" => self.system_change(cmd, a),
            #[cfg(windows)]
            "backups" => system::menu_backups(&self.prefs.with_file_name("MenuBackups")),
            _ => Err(tr!("Неизвестная команда.", "Unknown command.").into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = crate::test_temp_dir().join(format!(
                "space-cleaner-actions-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn scan(&self) -> (Service, Value) {
            let service = Service::new(0, &self.0);
            service.state.write().unwrap().picked = Some(self.0.to_str().unwrap().into());
            let scan = service.request("scan", &json!({"path":self.0})).unwrap();
            let generation = &scan["generation"];
            let list = service
                .request("list", &json!({"generation":generation,"parent":0}))
                .unwrap();
            let id = list["items"][0]["id"].as_u64().unwrap();
            (
                service,
                json!({"generation":generation,"current":0,"ids":[id],"confirmed":"deleteFiles"}),
            )
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn replacing_an_item_or_descendant_with_identical_length_and_mtime_is_not_a_confirmation() {
        for nested in [false, true] {
            let root = Fixture::new();
            let parent = if nested {
                let dir = root.0.join("folder");
                fs::create_dir(&dir).unwrap();
                dir
            } else {
                root.0.clone()
            };
            let path = parent.join("file");
            fs::write(&path, b"old").unwrap();
            let time = fs::metadata(&path).unwrap().modified().unwrap();
            let (service, args) = root.scan();
            // Retain the old object so even filesystems that recycle IDs
            // immediately cannot assign its ID to the new file.
            fs::rename(&path, root.0.join("original")).unwrap();
            fs::write(&path, b"new").unwrap();
            fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(time)
                .unwrap();
            let response = service.request("deleteFiles", &args).unwrap();
            assert_ne!(response["error"], "");
            assert_eq!(response["remaining"], 1);
            assert_eq!(fs::read(&path).unwrap(), b"new");
            assert_eq!(fs::read(root.0.join("original")).unwrap(), b"old");
        }
    }

    #[test]
    fn replacing_empty_directory_requires_explicit_refresh_before_removal() {
        let root = Fixture::new();
        let path = root.0.join("empty");
        fs::create_dir(&path).unwrap();
        let (service, mut args) = root.scan();
        fs::rename(&path, root.0.join("old")).unwrap();
        fs::create_dir(&path).unwrap();
        let response = service.request("deleteFiles", &args).unwrap();
        assert_ne!(response["error"], "");
        assert!(path.exists());
        let refresh = service
            .request(
                "refresh",
                &json!({"current":0,"id":args["ids"][0],
            "generation":response["generation"]}),
            )
            .unwrap();
        args["generation"] = refresh["generation"].clone();
        let response = service.request("deleteFiles", &args).unwrap();
        assert_eq!(response["error"], "");
        assert!(!path.exists());
        assert!(root.0.join("old").is_dir());
    }

    #[test]
    fn competing_requests_cannot_delete_the_next_item_after_compaction() {
        let root = Fixture::new();
        fs::write(root.0.join("first"), [0; 2]).unwrap();
        fs::write(root.0.join("keep"), [0; 1]).unwrap();
        let (service, args) = root.scan();
        let barrier = std::sync::Barrier::new(2);
        std::thread::scope(|scope| {
            let remove = || {
                barrier.wait();
                service.request("deleteFiles", &args)
            };
            let worker = scope.spawn(remove);
            let result = remove();
            let other = worker.join().unwrap();
            assert_ne!(result.is_ok(), other.is_ok());
            assert_eq!(result.or(other).unwrap()["error"], "");
        });
        assert!(!root.0.join("first").exists());
        assert!(service.request("deleteFiles", &args).is_err());
        assert!(root.0.join("keep").exists());
    }

    #[test]
    fn long_unicode_paths_survive_scan_refresh_and_removal() {
        let root = Fixture::new();
        let parent = root.0.join("part".repeat(36));
        fs::create_dir(&parent).unwrap();
        let name = format!(
            "{}{}",
            "📷".repeat(if cfg!(windows) { 118 } else { 60 }),
            "backup.tmp"
        );
        let file = parent.join(&name);
        assert!(file.as_os_str().len() > 260);
        fs::write(&file, b"item").unwrap();
        let (service, mut args) = root.scan();
        let refresh = service
            .request(
                "refresh",
                &json!({"current":0,"id":args["ids"][0],
            "generation":args["generation"]}),
            )
            .unwrap();
        args["generation"] = refresh["generation"].clone();
        let result = service
            .request(
                "search",
                &json!({"generation":args["generation"],
            "query":"backup","mode":"all"}),
            )
            .unwrap();
        assert_eq!(result["items"][0]["name"], name);
        assert_eq!(result["items"][0]["path"], json!(file));
        args["ids"] = json!([result["items"][0]["id"]]);
        let response = service.request("deleteFiles", &args).unwrap();
        assert_eq!(response["error"], "");
        assert!(!file.exists());
        assert!(parent.is_dir());
    }

    #[test]
    fn language_is_optional_in_existing_preferences_and_scoped_to_each_request() {
        let prefs: Settings = serde_json::from_value(json!({"auto":false,"motion":false})).unwrap();
        assert_eq!(
            json!(prefs),
            json!({"auto":false,"motion":false,"language":"system"})
        );
        for mode in ["system", "en", "ru"] {
            let prefs: Settings = serde_json::from_value(json!({"auto":true,"motion":false,
                "language":mode, "lang":"en"}))
            .unwrap();
            assert_eq!(
                json!(prefs),
                json!({"auto":true,"motion":false,"language":mode})
            );
        }
        let service = Service::new(0, Path::new("."));
        assert_eq!(
            service
                .request("unknown", &json!({"lang":"en"}))
                .unwrap_err(),
            "Unknown command."
        );
        assert_eq!(
            service
                .request("unknown", &json!({"lang":"ru"}))
                .unwrap_err(),
            "Неизвестная команда."
        );
        assert_eq!(
            service.request("unknown", &Value::Null).unwrap_err(),
            "Неизвестная команда."
        );
    }

    #[test]
    fn refresh_and_cleanup_stay_inside_the_requested_branch() {
        let root =
            crate::test_temp_dir().join(format!("space-cleaner-service-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let service = Service::new(0, &root);
        service.state.write().unwrap().picked = Some(root.to_str().unwrap().into());
        let target = root.join("active");
        let other = root.join("other");
        fs::create_dir(&target).unwrap();
        fs::create_dir(&other).unwrap();
        fs::write(target.join("old.txt"), b"12345").unwrap();
        fs::write(other.join("keep.txt"), b"12").unwrap();
        let first = service.request("scan", &json!({"path":root})).unwrap();
        let gen = first["generation"].clone();
        let top = service
            .request("list", &json!({"generation":gen,"parent":0}))
            .unwrap();
        let folder = &top["items"][0];
        assert_eq!(folder["name"], "active");
        fs::remove_file(target.join("old.txt")).unwrap();
        fs::write(target.join("new.txt"), b"123").unwrap();
        fs::write(other.join("unseen.txt"), b"12345678").unwrap();
        let refresh = json!({"generation":gen,"id":folder["id"],"current":folder["id"]});
        let updated = service.request("refresh", &refresh).unwrap();
        assert_eq!(updated["stats"]["bytes"], 5);
        assert!(service.request("refresh", &refresh).is_err());
        let children = service
            .request(
                "list",
                &json!({"generation":updated["generation"],"parent":updated["current"]}),
            )
            .unwrap();
        assert_eq!(children["items"][0]["name"], "new.txt");
        let mut args = json!({"generation":updated["generation"],"current":updated["current"],"ids":[updated["current"]],"confirmed":"trash"});
        assert!(service.request("deleteFiles", &args).is_err());
        assert!(target.join("new.txt").exists());
        args["confirmed"] = json!("deleteFiles");
        let result = service.request("deleteFiles", &args).unwrap();
        assert_eq!(result["error"], "");
        assert_eq!(result["stats"]["bytes"], 2);
        assert_eq!(result["current"], 0);
        assert!(!target.exists());
        assert!(other.join("unseen.txt").exists());
        assert!(service.request("deleteFiles", &args).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn windows_actions_are_unavailable() {
        let service = Service::new(0, Path::new("/"));
        for cmd in [
            "programs",
            "menu",
            "uninstall",
            "toggleMenu",
            "removeMenu",
            "restoreMenu",
            "backups",
            "appsSettings",
        ] {
            assert_eq!(
                service.request(cmd, &json!({})).unwrap_err(),
                "Неизвестная команда."
            );
        }
    }
}
