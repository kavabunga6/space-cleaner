use super::*;
use std::time::Duration;

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = crate::test_temp_dir().join(format!(
            "space-cleaner-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Relaxed),
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn localized_progress_keeps_equal_user_folder_names_verbatim() {
    let progress = Progress::default();
    progress.record(0, "", 10);
    progress.record(1, "Файлы в корне", 20);
    let preview = crate::i18n::Language::En.with(|| progress.preview());
    assert_eq!(
        preview,
        json!([["Файлы в корне", 20], ["Files in the root", 10]])
    );
    assert_eq!(progress.preview()[1][0], "Файлы в корне");
}

#[test]
fn narrow_timestamp_changes_in_the_same_second_are_not_ignored() {
    let dir = TestDir::new();
    let path = dir.0.join("file");
    fs::write(&path, b"old").unwrap();
    let set_time = |millis| {
        fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(
                UNIX_EPOCH + Duration::from_secs(1_730_000_000) + Duration::from_millis(millis),
            )
            .unwrap();
    };
    set_time(100);
    let before = fs::metadata(&path).unwrap();
    let index = scan(&dir.0, &Progress::default()).unwrap();
    assert!(index.matches_file(1, &before));
    fs::write(&path, b"new").unwrap();
    set_time(600);
    let after = fs::metadata(&path).unwrap();
    if before.modified().unwrap() != after.modified().unwrap() {
        assert_eq!(modified_seconds(&before), modified_seconds(&after));
        assert!(!index.matches_file(1, &after));
    }
}

#[test]
fn a_deep_root_can_be_refreshed_and_keep_its_unicode_paths() {
    let dir = TestDir::new();
    let deep = dir
        .0
        .join("parent".repeat(24))
        .join("📷".repeat(25))
        .join("z".repeat(90));
    fs::create_dir_all(&deep).unwrap();
    let file = deep.join("before");
    fs::write(&file, b"item").unwrap();
    let mut index = scan(&dir.0, &Progress::default()).unwrap();
    let id = index.find_directory(&deep).unwrap();
    let next = deep.join("after");
    fs::rename(file, &next).unwrap();
    let fresh = scan(&deep, &Progress::default()).unwrap();
    index.replace_subtree(id, fresh).unwrap();
    assert_eq!(index.list(id, 0, 10)["items"][0]["path"], json!(next));
}

#[cfg(windows)]
#[test]
fn legacy_listing_without_file_ids_is_read_only() {
    let dir = TestDir::new();
    let path = dir.0.join("read-only.dat");
    fs::write(&path, b"data").unwrap();
    let mut batch = Batch::default();
    batch
        .read(
            dir.0.to_str().unwrap(),
            &Policy::new(0),
            &Progress::default(),
            (0, [0; 16]),
        )
        .unwrap();
    assert_eq!(batch.entries.len(), 1);
    assert_eq!(batch.entries[0].size, 4);
    let mut index = scan(&dir.0, &Progress::default()).unwrap();
    index.entries[1].file_id = batch.entries[0].file_id;
    assert_eq!(index.list(0, 0, 10)["items"][0]["blocked"], true);
    assert!(!index.matches_file(1, &fs::metadata(path).unwrap()));
    index.entries[1].kind |= OLD;
    let rows = index
        .cleanup_selection("", "old", &AtomicBool::new(false))
        .unwrap();
    assert_eq!(rows.ids, [1]);
    assert_eq!(rows.blocked, HashSet::from([1]));
}

#[cfg(windows)]
#[test]
fn long_directory_records_span_batches_without_losing_names_or_ids() {
    let dir = TestDir::new();
    for i in 0..235 {
        fs::write(
            dir.0.join(format!("{i:03}-{}.dat", "📷".repeat(118))),
            [0; 2],
        )
        .unwrap();
    }
    let index = scan(&dir.0, &Progress::default()).unwrap();
    let paths = index.descendants(0);
    assert_eq!(paths.len(), 235);
    assert_eq!(index.stats()["bytes"], 470);
    for (path, id) in paths {
        assert_eq!(index.identity(id), windows::path_identity(&path).unwrap());
    }
}

#[test]
fn nested_sizes_breadcrumbs_search_and_validation() {
    let dir = TestDir::new();
    let nested = dir.0.join("Фото").join("Море");
    fs::create_dir_all(&nested).unwrap();
    let photo = nested.join("МАЙ 📷.JPG");
    fs::write(&photo, [0; 7]).unwrap();
    fs::write(dir.0.join("Фото").join("Readme.TXT"), [0; 4]).unwrap();
    fs::write(dir.0.join("winter.MP4"), [0; 9]).unwrap();
    let progress = Progress::default();
    let index = scan(&dir.0, &progress).unwrap();
    assert_eq!(progress.bytes.load(Relaxed), 20);
    assert_eq!(progress.files.load(Relaxed), 3);
    assert_eq!(progress.dirs.load(Relaxed), 2);
    assert_eq!(
        progress.preview(),
        json!([["Фото", 11], ["Файлы в корне", 9]])
    );
    assert_eq!(index.stats()["bytes"], 20);
    assert_eq!(index.stats()["types"][1]["size"], 7);
    let top = index.list(0, 0, 1);
    assert_eq!(top["total"], 2);
    assert_eq!(top["items"][0]["size"], 11);
    assert_eq!(top["items"][0]["files"], 2);
    assert_eq!(top["ancestors"][0]["size"], 20);
    let branches = index.branches(0, 1);
    assert_eq!(branches.len(), 1);
    assert_eq!(branches[0].1, "Фото");
    let photos = index.list(branches[0].0, 0, 1);
    assert_eq!(photos["ancestors"][1]["name"], "Фото");
    assert_eq!(photos["items"][0]["name"], "Море");
    let hits = index.search("май 📷", "images", 0, 5);
    assert_eq!(hits["total"], 1);
    let id = hits["items"][0]["id"].as_u64().unwrap() as u32;
    assert_eq!(index.path(id).as_ref(), Some(&photo));
    assert!(index.matches_file(id, &fs::metadata(&photo).unwrap()));
    assert!(!index.matches_file(id, &fs::metadata(&nested).unwrap()));
    fs::write(&photo, [1; 16]).unwrap();
    assert!(!index.matches_file(id, &fs::metadata(&photo).unwrap()));
    assert_eq!(index.search("ФОтО/МоРе/май", "all", 0, 5)["total"], 1);
    assert_eq!(index.search("фото/", "all", 0, 5)["total"], 3);
    assert_eq!(index.search("readme", "documents", 0, 5)["total"], 1);
    assert_eq!(index.search("readme", "video", 0, 5)["total"], 0);
    assert_eq!(index.search("winter", "video", 0, 5)["total"], 1);
    assert_eq!(index.search("", "all", 0, 5)["total"], 5);
    assert!(index.path(u32::MAX).is_none());
}

#[test]
fn paging_is_stable_across_threads_and_equal_sizes() {
    let dir = TestDir::new();
    for i in 0..24 {
        let folder = dir.0.join(i.to_string());
        fs::create_dir(&folder).unwrap();
        fs::write(folder.join("data.txt"), vec![0; i % 5]).unwrap();
    }
    let index = scan(&dir.0, &Progress::default()).unwrap();
    let whole = index.search("", "documents", 0, 100);
    assert_eq!(whole["total"], 24);
    for i in 0..24 {
        assert_eq!(
            index.search("", "documents", i, 1)["items"][0],
            whole["items"][i]
        );
        if i > 0 {
            assert!(whole["items"][i - 1]["size"].as_u64() >= whole["items"][i]["size"].as_u64());
        }
    }
    assert_eq!(index.list(0, usize::MAX, usize::MAX)["items"], json!([]));
    assert_eq!(index.list(0, 0, 0)["items"], json!([]));
}

// Make a flat cache and a protected sibling in memory, without touching disk.
fn cleanup_fixture(files: u32) -> Index {
    let mut index = Index {
        dirs: (0..3).map(|_| Directory::default()).collect(),
        ..Index::default()
    };
    let mut add = |name: &str, parent, kind, size| {
        index.entries.push(Entry {
            name_start: index.names.len() as u32,
            parent,
            kind,
            size,
            signature: signature(name),
            #[cfg(windows)]
            file_id: (index.entries.len() as u128 + 1).to_le_bytes(),
            ..Entry::default()
        });
        index.names.push_str(name);
    };
    add(if cfg!(windows) { "D:\\" } else { "/" }, 0, FOLDER, 0);
    add("Кэш", 0, FOLDER + 1, 0);
    add(
        if cfg!(windows) { "Windows" } else { "usr" },
        0,
        FOLDER + 2,
        0,
    );
    add("top.tmp", 0, TEMP | OLD, 1);
    add("protected.tmp", 2, TEMP | OLD, 17);
    for i in 0..files {
        let flags = match i % 4 {
            0 => CACHE | OLD,
            1 => TEMP | LARGE,
            2 => TEMP | OLD | LARGE,
            _ => CACHE,
        };
        add(
            &format!("Отчёт-{i:06}.tmp"),
            1,
            flags,
            u64::from(i % 37 + 1),
        );
    }
    index.aggregate(None).unwrap();
    index
}

#[test]
fn cleanup_uses_search_filters_and_keeps_protected_files_visible() {
    let index = cleanup_fixture(12);
    let cancel = AtomicBool::new(false);
    for mode in ["clean", "old", "large"] {
        for query in [
            "",
            " ОТЧЁТ-0 ",
            "кэш/",
            "КЭШ/отч",
            "кэш/чёт",
            "top.tmp",
            "missing",
        ] {
            let rows = index.cleanup_selection(query, mode, &cancel).unwrap();
            let search = index.search(query, mode, 0, 120);
            assert_eq!(search, index.cleanup_page(&rows.ids, 0, 120, mode));
            let items = search["items"].as_array().unwrap();
            assert_eq!(
                rows.bytes,
                items
                    .iter()
                    .map(|r| r["size"].as_u64().unwrap())
                    .sum::<u64>()
            );
            let protected: HashSet<_> = rows
                .ids
                .iter()
                .copied()
                .filter(|&id| crate::recycle::blocked(&index.full_path(id)))
                .collect();
            assert_eq!(rows.blocked, protected);
            assert_eq!(rows.blocked.contains(&4), rows.ids.contains(&4));
        }
    }
    assert_eq!(index.parent_id(0), None);
    assert_eq!(index.parent_id(3), Some(0));
    assert_eq!(index.parent_id(5), Some(1));
    assert_eq!(index.parent_id(u32::MAX), None);
    let groups = index.cleanup_page(&[1, 2], 0, 1, "large");
    assert_eq!(groups["total"], 2);
    assert_eq!(groups["items"][0]["name"], "Кэш");
    assert!(groups["items"][0]["dir"].as_bool().unwrap());
    assert!(groups["items"][0].get("reason").is_none());
    assert_eq!(index.file_size(4), Some(17));
    assert_eq!(index.file_size(1), None);
    assert_eq!(index.file_size(u32::MAX), None);
    for mode in ["", "all", "video", "unknown"] {
        assert!(index.cleanup_selection("", mode, &cancel).is_err());
    }
    cancel.store(true, Relaxed);
    assert!(index.cleanup_selection("", "old", &cancel).is_err());
    assert!(index.cleanup_selection("no hits", "old", &cancel).is_err());
}

#[test]
fn cleanup_covers_every_page_once_in_a_large_cache() {
    let n = 60_127;
    let index = cleanup_fixture(n);
    let start = std::time::Instant::now();
    let rows = index
        .cleanup_selection("кэш/", "clean", &AtomicBool::new(false))
        .unwrap();
    println!("Selected {n} indexed cache files in {:?}", start.elapsed());
    assert_eq!(rows.ids.len(), n as usize);
    assert_eq!(
        rows.bytes,
        (0..n).map(|i| u64::from(i % 37 + 1)).sum::<u64>()
    );
    assert!(rows.blocked.is_empty());
    assert!(rows.ids.windows(2).all(|pair| {
        let [a, b] = [pair[0], pair[1]];
        let x = index.file_size(a).unwrap();
        let y = index.file_size(b).unwrap();
        x > y || (x == y && a < b)
    }));
    for offset in [0, 120, 501, 60_120, usize::MAX] {
        let page = index.cleanup_page(&rows.ids, offset, 120, "clean");
        assert_eq!(page, index.search("кэш/", "clean", offset, 120));
    }
}

#[test]
fn temporary_files_require_age_and_regular_attributes() {
    let dir = TestDir::new();
    let old = dir.0.join("old.TMP");
    fs::write(&old, [0; 7]).unwrap();
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(370 * 86_400))
        .unwrap();
    fs::write(dir.0.join("today.tmp"), [0; 8]).unwrap();
    let index = scan(&dir.0, &Progress::default()).unwrap();
    assert_eq!(index.stats()["cleanBytes"], 7);
    assert_eq!(index.stats()["oldCount"], 1);
    assert_eq!(
        index.search("", "clean", 0, 5)["items"][0]["reason"],
        "temp"
    );
    assert_eq!(index.search("", "old", 0, 5)["items"][0]["reason"], "old");
    assert_eq!(index.search("", "large", 0, 5)["total"], 0);
}

#[cfg(windows)]
#[test]
fn analysis_observes_boundaries() {
    let policy = Policy::new(2_000_000_000);
    let mut summary = Summary::default();
    let file = Entry {
        modified: 1_900_000_000,
        size: 100 * 1024 * 1024,
        ..Entry::default()
    };
    let protected = policy.folder(r"C:\Windows\Temp");
    let ordinary = policy.folder(r"C:\Windows123");
    let flags = summary.record("x.TMP", &file, 0, protected, &policy);
    let progress = Progress::default();
    summary.report(&progress);
    assert_eq!(flags & CLEAN, 0);
    assert_eq!(flags & LARGE, LARGE);
    assert_eq!(
        summary.record("x.tmp", &file, 0, ordinary, &policy) & CLEAN,
        TEMP
    );
    assert_eq!(
        summary.record("x.tmp", &file, 1, ordinary, &policy) & CLEAN,
        0
    );
    assert_eq!(
        summary.record("x.tmp.bak", &file, 0, ordinary, &policy) & CLEAN,
        0
    );
    let cache = policy.folder(&format!(
        r"{}\Microsoft\Edge\User Data\Profile 3\Cache\Cache_Data",
        std::env::var("LOCALAPPDATA").unwrap(),
    ));
    assert_eq!(
        summary.record("f_032", &file, 0, cache, &policy) & CLEAN,
        CACHE
    );
    summary.report(&progress);
    assert_eq!(progress.files.load(Relaxed), 5);
    assert_eq!(progress.bytes.load(Relaxed), 5 * file.size);
}

#[test]
fn empty_cancelled_and_invalid_roots() {
    let dir = TestDir::new();
    let progress = Progress::default();
    let index = scan(&dir.0, &progress).unwrap();
    assert_eq!(index.stats()["files"], 0);
    assert_eq!(index.list(0, 0, 1)["items"], json!([]));
    assert!(scan(&dir.0.join("missing"), &progress).is_err());
    progress.cancel.store(true, Relaxed);
    assert!(scan(&dir.0, &progress).is_err());
}

#[test]
fn selected_subtree_lists_only_its_exact_descendants() {
    let dir = TestDir::new();
    let selected = dir.0.join("выбор");
    let nested = selected.join("📷");
    let empty = nested.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let first = selected.join("same.txt");
    let second = nested.join("same.txt");
    fs::write(&first, [0; 7]).unwrap();
    fs::write(&second, [0; 11]).unwrap();
    fs::write(dir.0.join("same.txt"), [0; 23]).unwrap();
    let mut index = scan(&dir.0, &Progress::default()).unwrap();
    let base = index.find_directory(&selected).unwrap();
    assert_eq!(index.selection_info(0), Some((41, 3, 0)));
    assert_eq!(index.selection_info(base), Some((18, 2, 0)));
    let children = index.descendants(base);
    assert_eq!(children.len(), 4);
    for path in [&first, &second, &nested, &empty] {
        assert_eq!(index.path(children[path]).as_ref(), Some(path));
    }
    assert_eq!(index.selection_info(children[&first]), Some((7, 1, 0)));
    assert_eq!(index.selection_info(children[&empty]), Some((0, 0, 0)));
    assert!(index.descendants(children[&second]).is_empty());
    assert!(index.descendants(u32::MAX).is_empty());
    assert!(index.selection_info(u32::MAX).is_none());
    index.remove_subtrees(&[children[&nested]]).unwrap();
    let base = index.find_directory(&selected).unwrap();
    assert_eq!(index.selection_info(base), Some((7, 1, 0)));
    assert_eq!(index.descendants(base).len(), 1);
}

#[test]
fn refresh_preserves_siblings_and_recalculates_ancestors() {
    let dir = TestDir::new();
    let parent = dir.0.join("родитель");
    let target = parent.join("обновить");
    let sibling = parent.join("сосед");
    fs::create_dir_all(target.join("old")).unwrap();
    fs::create_dir_all(&sibling).unwrap();
    fs::write(target.join("old").join("before.txt"), [0; 11]).unwrap();
    fs::write(sibling.join("keep.png"), [0; 5]).unwrap();
    let mut index = scan(&dir.0, &Progress::default()).unwrap();
    let id = index.find_directory(&target).unwrap();
    let original = index.stats();
    assert!(index
        .replace_subtree(id, scan(&sibling, &Progress::default()).unwrap())
        .is_err());
    assert_eq!(index.stats(), original);

    fs::remove_dir_all(target.join("old")).unwrap();
    fs::create_dir_all(target.join("new")).unwrap();
    fs::write(target.join("new").join("after.mp4"), [0; 17]).unwrap();
    fs::write(target.join("extra.jpg"), [0; 3]).unwrap();
    // Must stay invisible until the sibling or an ancestor is refreshed.
    fs::write(sibling.join("not_scanned.txt"), [0; 37]).unwrap();
    index
        .replace_subtree(id, scan(&target, &Progress::default()).unwrap())
        .unwrap();
    assert_eq!(index.stats()["bytes"], 25);
    assert_eq!(index.stats()["files"], 3);
    assert_eq!(index.stats()["dirs"], 4);
    assert_eq!(index.stats()["types"][1]["size"], 8);
    assert_eq!(index.search("", "documents", 0, 10)["total"], 0);
    assert_eq!(index.search("new/after", "video", 0, 10)["total"], 1);
    assert!(index.find_directory(&target.join("old")).is_none());
    let nested = index.find_directory(&target.join("new")).unwrap();
    let updated = index.find_directory(&target).unwrap();
    assert_eq!(index.selection_info(updated), Some((20, 2, 0)));
    let children = index.descendants(updated);
    assert_eq!(children.len(), 3);
    assert_eq!(children[&target.join("new")], nested);
    assert!(children.contains_key(&target.join("new").join("after.mp4")));
    let items = index.list(nested, 0, 10);
    assert_eq!(items["ancestors"][0]["size"], 25);
    assert_eq!(items["ancestors"][1]["size"], 25);
    assert_eq!(items["ancestors"][2]["size"], 20);
    assert_eq!(items["ancestors"][3]["size"], 17);
    assert_eq!(items["items"][0]["name"], "after.mp4");
    let updated = index.find_directory(&sibling).unwrap();
    index
        .replace_subtree(updated, scan(&sibling, &Progress::default()).unwrap())
        .unwrap();
    let full = scan(&dir.0, &Progress::default()).unwrap();
    assert_eq!(index.stats(), full.stats());
    assert_eq!(index.branches(0, 5)[0].2, 62);
    index.replace_subtree(0, full).unwrap();
    assert_eq!(index.stats()["bytes"], 62);
}

#[test]
fn compact_after_partial_removal_handles_duplicates_and_nested_selections() {
    let dir = TestDir::new();
    let removed = dir.0.join("remove");
    let retained = dir.0.join("keep");
    fs::create_dir_all(removed.join("inside")).unwrap();
    fs::create_dir_all(&retained).unwrap();
    fs::write(removed.join("inside").join("gone.mp3"), [0; 30]).unwrap();
    fs::write(retained.join("still_here.jpg"), [0; 20]).unwrap();
    fs::write(retained.join("drop.mp4"), [0; 10]).unwrap();
    let mut index = scan(&dir.0, &Progress::default()).unwrap();
    let folder = index.find_directory(&removed).unwrap();
    let nested = index.find_directory(&removed.join("inside")).unwrap();
    let file = index.search("drop", "video", 0, 1)["items"][0]["id"]
        .as_u64()
        .unwrap() as u32;
    assert!(index.remove_subtrees(&[folder, 0]).is_err());
    assert!(index.remove_subtrees(&[u32::MAX]).is_err());
    assert_eq!(index.stats()["bytes"], 60);
    index
        .remove_subtrees(&[file, nested, folder, file])
        .unwrap();
    assert_eq!(index.stats()["bytes"], 20);
    assert_eq!(index.stats()["dirs"], 1);
    assert_eq!(index.stats()["files"], 1);
    assert_eq!(index.list(0, 0, 10)["items"][0]["files"], 1);
    assert_eq!(index.search("", "video", 0, 10)["total"], 0);
    assert_eq!(index.search("", "audio", 0, 10)["total"], 0);
    let id = index.find_directory(&retained).unwrap();
    assert_eq!(index.list(id, 0, 10)["items"][0]["name"], "still_here.jpg");
    index.remove_subtrees(&[id]).unwrap();
    assert_eq!(index.list(0, 0, 10)["total"], 0);
    assert_eq!(index.stats()["bytes"], 0);
    assert_eq!(index.find_directory(&dir.0), Some(0));
}

#[cfg(unix)]
#[test]
fn unix_special_files_symlinks_and_skipped_counts() {
    #[cfg(target_os = "linux")]
    use std::os::unix::ffi::OsStringExt;
    use std::os::unix::{ffi::OsStrExt, fs::symlink};
    let dir = TestDir::new();
    let sub = dir.0.join("listed");
    fs::create_dir(&sub).unwrap();
    let link = sub.join("loop");
    symlink(&dir.0, &link).unwrap();
    assert!(scan(&link.join(""), &Progress::default()).is_err());
    symlink(dir.0.join("missing"), dir.0.join("dangling")).unwrap();
    let fifo = std::ffi::CString::new(sub.join("pipe").as_os_str().as_bytes()).unwrap();
    // SAFETY: this is a NUL-terminated test path in a private fixture directory.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    #[cfg(target_os = "linux")]
    fs::write(sub.join(std::ffi::OsString::from_vec(vec![0xff])), [0; 8]).unwrap();
    let weird = sub.join(r"one\two.so.1");
    fs::write(&weird, [0; 5]).unwrap();
    let mut index = scan(&dir.0, &Progress::default()).unwrap();
    let skips = if cfg!(target_os = "linux") { 4 } else { 3 };
    assert_eq!(index.stats()["skipped"], skips);
    assert_eq!(index.selection_info(0), Some((5, 1, skips)));
    let id = index.find_directory(&sub).unwrap();
    assert_eq!(index.selection_info(id), Some((5, 1, skips - 1)));
    assert_eq!(index.descendants(id).len(), 1);
    assert_eq!(index.stats()["files"], 1);
    assert_eq!(index.stats()["dirs"], 1);
    let hits = index.search(r"one\two", "apps", 0, 5);
    assert_eq!(hits["total"], 1);
    assert_eq!(hits["items"][0]["path"], weird.to_str().unwrap());
    fs::remove_file(link).unwrap();
    let id = index.find_directory(&sub).unwrap();
    index
        .replace_subtree(id, scan(&sub, &Progress::default()).unwrap())
        .unwrap();
    assert_eq!(index.stats()["skipped"], skips - 1);
    let id = index.find_directory(&sub).unwrap();
    assert_eq!(index.selection_info(id), Some((5, 1, skips - 2)));
    assert_eq!(index.selection_info(0), Some((5, 1, skips - 1)));
    index.remove_subtrees(&[id]).unwrap();
    assert_eq!(index.stats()["skipped"], 1);
    assert_eq!(index.selection_info(0), Some((0, 0, 1)));
}

#[cfg(unix)]
#[test]
fn unix_permissions_and_device_checks() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TestDir::new();
    let script = dir.0.join("runme");
    fs::write(&script, [0; 9]).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(dir.0.join("app.dmg"), [0; 5]).unwrap();
    fs::write(dir.0.join("app.deb"), [0; 3]).unwrap();
    let shared = dir.0.join("old.tmp");
    fs::write(&shared, [0; 10]).unwrap();
    fs::File::options()
        .write(true)
        .open(&shared)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(30 * 86_400))
        .unwrap();
    fs::hard_link(&shared, dir.0.join("hardlink")).unwrap();
    let index = scan(&dir.0, &Progress::default()).unwrap();
    assert_eq!(index.search("", "apps", 0, 5)["total"], 3);
    assert_eq!(index.stats()["cleanCount"], 0);
    let other_device = fs::metadata(&dir.0).unwrap().dev() ^ 1;
    let policy = Policy::new(0, other_device);
    assert!(Batch::default()
        .read(
            dir.0.to_str().unwrap(),
            &policy,
            &Progress::default(),
            fs::metadata(&dir.0).unwrap().ino()
        )
        .is_err());
    assert!(scan(Path::new("/dev"), &Progress::default()).is_err());
}

/// Run with cargo test --release million_names -- --ignored --nocapture.
/// A reproducible search benchmark that reads no user data.
#[test]
#[ignore]
fn million_names() {
    let mut index = Index::default();
    index.names.push_str(if cfg!(windows) {
        r"C:\Sample"
    } else {
        "/Sample"
    });
    index.entries.push(Entry {
        kind: FOLDER,
        ..Entry::default()
    });
    index.dirs.push(Directory {
        first: 1,
        end: 1_000_001,
        files: 1_000_000,
        skipped: 0,
        nested_skipped: 0,
    });
    for i in 0u32..1_000_000 {
        let (name, category) = match i % 4 {
            0 => (format!("Видео-запись_{i:06}.mp4"), "video"),
            1 => (format!("Report-archive-{i:06}.zip"), "archives"),
            2 => (format!("photo_{i:06}.jpg"), "images"),
            _ => (format!("app_{i:06}.dll"), "apps"),
        };
        index.entries.push(Entry {
            name_start: index.names.len() as u32,
            signature: signature(&name),
            size: i.wrapping_mul(2_654_435_761) as u64,
            kind: classify::type_flag(category).unwrap() | if i % 4 == 3 { 0 } else { OLD },
            #[cfg(windows)]
            file_id: u128::from(i + 1).to_le_bytes(),
            ..Entry::default()
        });
        index.names.push_str(&name);
    }
    for query in ["archive-", "ВИДЕО", "0099", "a", "missing"] {
        let start = std::time::Instant::now();
        let result = index.search(query, "all", 0, 120);
        println!(
            "{query}: {} matches in {:?}",
            result["total"],
            start.elapsed()
        );
        if query == "ВИДЕО" {
            assert_eq!(result["total"], 250_000);
        }
    }
    let start = std::time::Instant::now();
    let selection = index
        .cleanup_selection("", "old", &AtomicBool::new(false))
        .unwrap();
    println!(
        "Selected {} indexed old files in {:?}",
        selection.ids.len(),
        start.elapsed()
    );
    assert_eq!(selection.ids.len(), 750_000);
    assert!(selection.blocked.is_empty());
    drop(selection);
    let start = std::time::Instant::now();
    index.remove_subtrees(&[1, 500_000, 1_000_000]).unwrap();
    println!(
        "Remove three entries and update totals in {:?}",
        start.elapsed()
    );
    assert_eq!(index.stats()["files"], 999_997);
    assert_eq!(index.search("", "video", 0, 1)["total"], 249_999);
}
