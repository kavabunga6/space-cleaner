//! Permanent removal only from an explicitly confirmed inventory. Reject
//! unknown descendants before the first removal. Never call remove_dir_all:
//! it would also delete objects that arrived after the inventory was taken.
use crate::recycle;
#[cfg(windows)]
use crate::scan::windows::{self, Identity};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(windows)]
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

fn contents_changed() -> &'static str {
    tr!(
        "Содержимое изменилось. Повторите анализ.",
        "The contents changed. Scan again."
    )
}

// A parent always precedes its children. The reverse order removes children
// first without recursion, including for very deep directory hierarchies.
pub struct Prepared {
    nodes: Vec<Node>,
}

struct Node {
    path: PathBuf,
    meta: fs::Metadata,
    #[cfg(windows)]
    identity: Identity,
    #[cfg(unix)]
    parent_id: (u64, u64),
}

fn changed(path: &Path) -> String {
    tr_format!("«{}» — {}", "“{}” — {}", path.display(), contents_changed())
}

fn protected(path: &Path) -> String {
    tr_format!(
        "Объект защищён, недоступен или является ссылкой — {}",
        "This item is protected, unavailable or a link — {}",
        path.display()
    )
}

fn same_metadata(current: &fs::Metadata, expected: &fs::Metadata) -> bool {
    #[cfg(windows)]
    let matches = current.creation_time() == expected.creation_time()
        && current.file_attributes() == expected.file_attributes();
    #[cfg(unix)]
    let matches = current.dev() == expected.dev()
        && current.ino() == expected.ino()
        && current.uid() == expected.uid()
        && current.mode() == expected.mode()
        && (current.is_file() && current.nlink() < expected.nlink()
            || current.ctime() == expected.ctime()
                && current.ctime_nsec() == expected.ctime_nsec());
    matches
        && current.file_type() == expected.file_type()
        && current.len() == expected.len()
        && current.modified().ok() == expected.modified().ok()
}

#[cfg(windows)]
fn inspect(path: &Path) -> io::Result<(fs::Metadata, Identity)> {
    // Keep metadata and the physical ID tied to the same object. NTFS can
    // preserve a previous creation time when a name is reused.
    let file = windows::open(path, 0)?;
    Ok((file.metadata()?, windows::identity(&file)?))
}

impl Node {
    fn capture(
        path: PathBuf,
        #[cfg(windows)] expected_id: &impl Fn(&Path) -> Option<Identity>,
        #[cfg(unix)] parent: &fs::Metadata,
    ) -> Result<Self, String> {
        // Check descendants before even opening them. A Win32 device name
        // or a trailing dot can resolve to something other than this entry.
        if path.to_str().is_none_or(recycle::blocked) {
            return Err(protected(&path));
        }
        let error = |e| format!("«{}» — {e}", path.display());
        #[cfg(windows)]
        let (meta, identity) = inspect(&path).map_err(error)?;
        #[cfg(windows)]
        if expected_id(&path) != Some(identity) {
            return Err(changed(&path));
        }
        #[cfg(unix)]
        let meta = fs::symlink_metadata(&path).map_err(error)?;
        Ok(Self {
            path,
            meta,
            #[cfg(windows)]
            identity,
            #[cfg(unix)]
            parent_id: (parent.dev(), parent.ino()),
        })
    }

    fn unchanged(&self) -> Result<(), String> {
        let error = |e| format!("«{}» — {e}", self.path.display());
        #[cfg(windows)]
        let (current, id) = inspect(&self.path).map_err(error)?;
        #[cfg(windows)]
        if id != self.identity {
            return Err(changed(&self.path));
        }
        #[cfg(unix)]
        let current = fs::symlink_metadata(&self.path).map_err(error)?;
        if !same_metadata(&current, &self.meta) {
            return Err(changed(&self.path));
        }
        Ok(())
    }
}

fn allowed(path: &Path, meta: &fs::Metadata, root: &fs::Metadata) -> Result<(), String> {
    #[cfg(windows)]
    let invalid = {
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM,
        };
        let _ = root;
        meta.file_attributes() & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_SYSTEM) != 0
    };
    #[cfg(unix)]
    let invalid = meta.uid() != root.uid() || meta.dev() != root.dev() || meta.mode() & 0o200 == 0;
    if invalid || !(meta.is_dir() || meta.is_file()) || meta.permissions().readonly() {
        return Err(protected(path));
    }
    Ok(())
}

/// 'indexed' checks the exact descendant name and metadata against the scan,
/// including for empty directories. Totals alone cannot detect renames or
/// replacement with an unrelated file of the same length.
pub fn prepare(
    path: &Path,
    expected: &fs::Metadata,
    indexed_size: u64,
    indexed_files: u64,
    mut indexed: impl FnMut(&Path, &fs::Metadata) -> bool,
    #[cfg(windows)] expected_id: impl Fn(&Path) -> Option<Identity>,
) -> Result<Prepared, String> {
    // Validate the entire selected prefix. On Unix this includes the mount
    // table, rejecting any mount at or below the selected directory.
    recycle::validate(path)?;
    allowed(path, expected, expected)?;
    #[cfg(unix)]
    let parent = fs::symlink_metadata(path.parent().ok_or_else(|| changed(path))?)
        .map_err(|e| format!("«{}» — {e}", path.display()))?;
    let root = Node::capture(
        path.to_owned(),
        #[cfg(windows)]
        &expected_id,
        #[cfg(unix)]
        &parent,
    )?;
    if !same_metadata(&root.meta, expected) {
        return Err(changed(path));
    }
    let mut nodes = vec![root];
    let (mut bytes, mut files) = (0u64, 0u64);
    let mut cursor = 0;
    while cursor < nodes.len() {
        let parent = &nodes[cursor];
        cursor += 1;
        if parent.meta.is_file() {
            bytes = bytes
                .checked_add(parent.meta.len())
                .ok_or(contents_changed())?;
            files += 1;
            continue;
        }
        parent.unchanged()?;
        let children = fs::read_dir(&parent.path).map_err(|e| {
            tr_format!(
                "Не удалось прочитать «{}» — {e}",
                "Could not read “{}” — {e}",
                parent.path.display()
            )
        })?;
        #[cfg(unix)]
        let parent_meta = parent.meta.clone();
        for item in children {
            let item = item.map_err(|e| e.to_string())?;
            let path = item.path();
            // Directory enumeration can return a cached NTFS timestamp
            // predating changes to a child. Snapshot the live object.
            let child = Node::capture(
                path,
                #[cfg(windows)]
                &expected_id,
                #[cfg(unix)]
                &parent_meta,
            )?;
            allowed(&child.path, &child.meta, expected)?;
            if !indexed(&child.path, &child.meta) {
                return Err(changed(&child.path));
            }
            nodes.push(child);
        }
    }
    if (files, bytes) != (indexed_files, indexed_size) {
        return Err(changed(path));
    }
    Ok(Prepared { nodes })
}

fn remove_plan(plan: &Prepared) -> Result<(), String> {
    recycle::validate(&plan.nodes[0].path)?;
    // Validate an entire folder before removing its first child. A single
    // regular file has no siblings to protect. remove_checked already compares
    // the same identity and metadata on the final handle or directory fd.
    if plan.nodes[0].meta.is_dir() {
        for node in &plan.nodes {
            node.unchanged()?;
        }
    }
    for (removed, node) in plan.nodes.iter().rev().enumerate() {
        if let Err(e) = remove_checked(node) {
            let partial = if removed == 0 {
                String::new()
            } else {
                tr_format!(
                    " Уже удалено вложенных объектов — {removed}. Обновите папку.",
                    " Items already deleted from this folder — {removed}. Refresh the folder."
                )
            };
            return Err(format!("«{}» — {e}.{partial}", node.path.display()));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn remove_checked(node: &Node) -> io::Result<()> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FileDispositionInfo, GetFinalPathNameByHandleW, SetFileInformationByHandle, DELETE,
        FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM,
        FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
    };

    // Deny competing writers and renames. Opening the final component as a
    // reparse point lets us reject it even if swapped after validation.
    let path = &node.path;
    let expected = &node.meta;
    let flags = if expected.is_dir() {
        FILE_FLAG_BACKUP_SEMANTICS
    } else {
        0
    };
    let file = fs::OpenOptions::new()
        .access_mode(DELETE | FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | flags)
        .open(path)?;
    let current = file.metadata()?;
    let forbidden = FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_REPARSE_POINT;
    // Removing children changes the parent directory's timestamp and size.
    if windows::identity(&file)? != node.identity
        || current.file_type() != expected.file_type()
        || current.file_attributes() & forbidden != 0
        || current.file_attributes() != expected.file_attributes()
        || current.creation_time() != expected.creation_time()
        || (expected.is_file()
            && (current.last_write_time() != expected.last_write_time()
                || current.len() != expected.len()))
    {
        return Err(io::Error::other(contents_changed()));
    }

    let handle = file.as_raw_handle();
    let mut name = vec![0u16; path.as_os_str().len() + 8];
    // SAFETY: file owns handle throughout both calls and name is writable
    // for the stated number of UTF-16 code units.
    let len = unsafe { GetFinalPathNameByHandleW(handle, name.as_mut_ptr(), name.len() as u32, 0) };
    if len == 0 {
        return Err(io::Error::last_os_error());
    }
    let final_path = name
        .get(..len as usize)
        .and_then(|s| String::from_utf16(s).ok());
    if !final_path
        .as_deref()
        .and_then(|s| s.strip_prefix(r"\\?\"))
        .zip(path.to_str())
        .is_some_and(|(real, shown)| real.eq_ignore_ascii_case(shown))
    {
        return Err(io::Error::other(contents_changed()));
    }
    // Nonrecursive disposition on this exact handle. The filesystem refuses
    // a nonempty directory. No ignore-read-only disposition flag.
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    let ok = unsafe {
        SetFileInformationByHandle(
            handle,
            FileDispositionInfo,
            std::ptr::from_ref(&disposition).cast(),
            std::mem::size_of_val(&disposition) as u32,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
#[allow(clippy::unnecessary_cast)] // Fields have different widths on Darwin and Linux.
fn remove_checked(node: &Node) -> io::Result<()> {
    use std::{
        ffi::CString,
        os::{
            fd::{AsRawFd, FromRawFd},
            unix::ffi::OsStrExt,
        },
        path::Component,
    };
    let path = &node.path;
    let expected = &node.meta;
    let changed = || io::Error::other(contents_changed());
    let parent = path.parent().ok_or_else(changed)?;
    let name = CString::new(path.file_name().ok_or_else(changed)?.as_bytes())?;
    let mut directory: Option<fs::File> = None;
    for component in parent.components() {
        if !matches!(component, Component::RootDir | Component::Normal(_)) {
            return Err(changed());
        }
        let part = CString::new(component.as_os_str().as_bytes())?;
        let base = directory
            .as_ref()
            .map_or(libc::AT_FDCWD, AsRawFd::as_raw_fd);
        // SAFETY: each path component is NUL terminated. Walk relative to an
        // open directory, refusing symlinks at every level.
        let fd = unsafe {
            libc::openat(
                base,
                part.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: openat returned a new descriptor owned by this scope.
        directory = Some(unsafe { fs::File::from_raw_fd(fd) });
    }
    let parent = directory.ok_or_else(changed)?;
    let parent_meta = parent.metadata()?;
    if (parent_meta.dev(), parent_meta.ino()) != node.parent_id {
        return Err(changed());
    }
    let fd = parent.as_raw_fd();
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: parent and name remain live through unlinkat. fstatat fills
    // stat on success, without following a symlink at the final component.
    if unsafe {
        libc::fstatat(
            fd,
            name.as_ptr(),
            stat.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } != 0
    {
        return Err(io::Error::last_os_error());
    }
    let st = unsafe { stat.assume_init() };
    let kind = if expected.is_dir() {
        libc::S_IFDIR
    } else {
        libc::S_IFREG
    };
    if st.st_mode & libc::S_IFMT != kind
        || st.st_mode & 0o200 == 0
        || st.st_mode as u32 != expected.mode()
        || st.st_uid != expected.uid()
        || st.st_dev as u64 != expected.dev()
        || st.st_ino as u64 != expected.ino()
        || (expected.is_file()
            && (st.st_size as u64 != expected.len()
                || st.st_mtime as i64 != expected.mtime()
                || st.st_mtime_nsec as i64 != expected.mtime_nsec()
                // Removing another selected hard link changes ctime.
                || (st.st_nlink as u64 >= expected.nlink()
                    && (st.st_ctime as i64 != expected.ctime()
                        || st.st_ctime_nsec as i64 != expected.ctime_nsec()))))
    {
        return Err(changed());
    }
    // AT_REMOVEDIR is a nonrecursive rmdir operation, so new arrivals stay.
    let flags = if expected.is_dir() {
        libc::AT_REMOVEDIR
    } else {
        0
    };
    if unsafe { libc::unlinkat(fd, name.as_ptr(), flags) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Report progress per selected item, not per descendant.
pub fn delete(plans: &[Prepared], done: &AtomicU64) -> Result<(), String> {
    if plans.is_empty() {
        return Err(tr!("Выберите хотя бы один объект.", "Select at least one item.").into());
    }
    let mut failures = 0;
    let mut messages = Vec::new();
    for plan in plans {
        if let Err(e) = remove_plan(plan) {
            failures += 1;
            if messages.len() < 3 {
                messages.push(e);
            }
        }
        done.fetch_add(1, Ordering::Relaxed);
    }
    if failures > 0 {
        return Err(tr_format!(
            "Удалено {} из {}. Ошибок — {failures}.\n{}",
            "Deleted {} of {}. Errors — {failures}.\n{}",
            plans.len() - failures,
            plans.len(),
            messages.join("\n")
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            #[cfg(target_os = "macos")]
            let base = PathBuf::from("/private/tmp");
            #[cfg(not(target_os = "macos"))]
            let base = crate::test_temp_dir();
            let dir = base.join(format!(
                "space-cleaner-delete-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            let fixture = Self(dir);
            fs::write(fixture.0.join("file"), b"fixture").unwrap();
            fixture
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join("child").join("inner"));
            let _ = fs::remove_dir(self.0.join("child"));
            let _ = fs::remove_file(self.0.join("link"));
            let _ = fs::remove_file(self.0.join("file"));
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[cfg(windows)]
    fn test_identity(path: &Path) -> Option<Identity> {
        inspect(path).ok().map(|(_, id)| id)
    }

    fn prepare_test(
        path: &Path,
        expected: &fs::Metadata,
        size: u64,
        files: u64,
        indexed: impl FnMut(&Path, &fs::Metadata) -> bool,
    ) -> Result<Prepared, String> {
        prepare(
            path,
            expected,
            size,
            files,
            indexed,
            #[cfg(windows)]
            test_identity,
        )
    }

    fn capture(path: &Path) -> Node {
        Node::capture(
            path.to_owned(),
            #[cfg(windows)]
            &test_identity,
            #[cfg(unix)]
            &fs::symlink_metadata(path.parent().unwrap()).unwrap(),
        )
        .unwrap()
    }

    fn snapshot(path: &Path) -> Prepared {
        let meta = fs::symlink_metadata(path).unwrap();
        let plan = prepare_test(path, &meta, meta.len(), 1, |_, _| false);
        #[cfg(unix)]
        if unsafe { libc::geteuid() } == 0 {
            assert!(plan.is_err());
            // Confirm the operation also fails closed at execution.
            return Prepared {
                nodes: vec![capture(path)],
            };
        }
        plan.unwrap()
    }

    #[test]
    fn refuses_unindexed_descendants_and_mismatched_totals() {
        let fixture = Fixture::new();
        let expected = fs::symlink_metadata(&fixture.0).unwrap();
        assert!(prepare_test(&fixture.0, &expected, 7, 1, |_, _| false).is_err());
        assert!(prepare_test(&fixture.0, &expected, 7, 2, |_, _| true).is_err());
        assert!(prepare_test(&fixture.0, &expected, 8, 1, |_, _| true).is_err());
        #[cfg(windows)]
        assert!(prepare(&fixture.0, &expected, 7, 1, |_, _| true, |_| None).is_err());
        assert!(fixture.0.join("file").is_file());
    }

    #[test]
    fn removes_confirmed_tree_including_empty_folders() {
        let fixture = Fixture::new();
        let child = fixture.0.join("child");
        fs::create_dir(&child).unwrap();
        let nested = child.join("inner");
        fs::write(&nested, [42; 4]).unwrap();
        let expected = fs::symlink_metadata(&fixture.0).unwrap();
        let mut names = vec![fixture.0.join("file"), child.clone(), nested.clone()];
        let plan = prepare_test(&fixture.0, &expected, 11, 2, |path, _| {
            let Some(i) = names.iter().position(|name| name == path) else {
                return false;
            };
            names.swap_remove(i);
            true
        });
        #[cfg(unix)]
        if unsafe { libc::geteuid() } == 0 {
            assert!(plan.is_err());
            return;
        }
        let plan = plan.unwrap();
        assert!(names.is_empty());
        let done = AtomicU64::new(0);
        delete(&[plan], &done).unwrap();
        assert_eq!(done.load(Ordering::Relaxed), 1);
        assert!(!fixture.0.exists());
    }

    #[test]
    fn refuses_a_changed_descendant_before_removing_siblings() {
        let fixture = Fixture::new();
        let another = fixture.0.join("link");
        fs::write(&another, b"another").unwrap();
        let root = fs::symlink_metadata(&fixture.0).unwrap();
        let plan = prepare_test(&fixture.0, &root, 14, 2, |_, _| true);
        #[cfg(unix)]
        if unsafe { libc::geteuid() } == 0 {
            assert!(plan.is_err());
            return;
        }
        fs::write(&another, b"new contents").unwrap();
        let done = AtomicU64::new(0);
        assert!(delete(&[plan.unwrap()], &done).is_err());
        assert_eq!(done.load(Ordering::Relaxed), 1);
        assert!(another.exists() && fixture.0.join("file").exists());
    }

    #[test]
    fn final_directory_removal_is_nonrecursive() {
        let fixture = Fixture::new();
        assert!(remove_checked(&capture(&fixture.0)).is_err());
        assert!(fixture.0.join("file").exists());
    }

    #[cfg(windows)]
    #[test]
    fn refuses_ambiguous_names_before_lookup() {
        let fixture = Fixture::new();
        let alias = fixture.0.join("file.");
        let result = Node::capture(alias.clone(), &|_| panic!("unexpected lookup"));
        assert_eq!(result.err(), Some(protected(&alias)));
        assert_eq!(fs::read(fixture.0.join("file")).unwrap(), b"fixture");
    }

    #[test]
    fn refuses_replacement_with_the_same_length_and_timestamps() {
        let fixture = Fixture::new();
        let file = fixture.0.join("file");
        let kept = fixture.0.join("link");
        let node = capture(&file);
        fs::rename(&file, &kept).unwrap();
        fs::write(&file, b"changed").unwrap();
        let times = fs::FileTimes::new().set_modified(node.meta.modified().unwrap());
        #[cfg(windows)]
        let times = {
            use std::os::windows::fs::FileTimesExt;
            times.set_created(node.meta.created().unwrap())
        };
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_times(times)
            .unwrap();
        #[cfg(windows)]
        {
            let current = fs::symlink_metadata(&file).unwrap();
            assert!(same_metadata(&current, &node.meta));
            let plan = prepare(&file, &current, 7, 1, |_, _| false, |_| Some(node.identity));
            assert!(plan.is_err());
        }
        assert!(node.unchanged().is_err());
        assert!(remove_checked(&node).is_err());
        assert_eq!(fs::read(&file).unwrap(), b"changed");
        assert_eq!(fs::read(&kept).unwrap(), b"fixture");
    }

    #[test]
    fn accepts_long_paths_and_near_limit_unicode_names() {
        let fixture = Fixture::new();
        let folder = fixture.0.join("deep-".repeat(45));
        fs::create_dir(&folder).unwrap();
        // 255 UTF-8 bytes, 252 UTF-16 code units, total path over MAX_PATH.
        let long = folder.join(format!("{}я📁", "a".repeat(249)));
        fs::write(&long, b"data").unwrap();
        let root = fs::symlink_metadata(&fixture.0).unwrap();
        let plan = prepare_test(&fixture.0, &root, 11, 2, |p, _| {
            p == folder || p == long || p == fixture.0.join("file")
        });
        let result = plan.and_then(|plan| delete(&[plan], &AtomicU64::new(0)));
        let gone = !fixture.0.exists();
        let _ = fs::remove_file(&long);
        let _ = fs::remove_dir(&folder);
        #[cfg(unix)]
        if unsafe { libc::geteuid() } == 0 {
            assert!(result.is_err() && !gone);
            return;
        }
        result.unwrap();
        assert!(gone);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_replaced_parent_even_if_another_hard_link_matches() {
        let fixture = Fixture::new();
        let first = fixture.0.join("child");
        fs::create_dir(&first).unwrap();
        let inner = first.join("inner");
        fs::hard_link(fixture.0.join("file"), &inner).unwrap();
        let mut node = capture(&inner);
        node.path = fixture.0.join("file");
        assert!(remove_checked(&node).is_err());
        assert!(inner.is_file() && node.path.is_file());
    }

    #[cfg(unix)]
    #[test]
    fn selected_hard_links_can_be_removed_together() {
        let fixture = Fixture::new();
        let file = fixture.0.join("file");
        let link = fixture.0.join("link");
        fs::hard_link(&file, &link).unwrap();
        let plans = [snapshot(&file), snapshot(&link)];
        let result = delete(&plans, &AtomicU64::new(0));
        if unsafe { libc::geteuid() } == 0 {
            assert!(result.is_err() && file.is_file() && link.is_file());
            return;
        }
        result.unwrap();
        assert!(!file.exists() && !link.exists());
    }

    #[test]
    fn skips_changed_file_and_processes_rest_of_selection() {
        let changed = Fixture::new();
        let first = changed.0.join("file");
        let other = Fixture::new();
        let last = other.0.join("file");
        let selection = [snapshot(&first), snapshot(&last)];
        fs::write(&first, b"replacement contents").unwrap();
        let done = AtomicU64::new(0);
        let error = delete(&selection, &done).unwrap_err();
        assert_eq!(done.load(Ordering::Relaxed), 2);
        assert!(first.is_file());
        #[cfg(unix)]
        if unsafe { libc::geteuid() } == 0 {
            assert!(last.is_file());
            return;
        }
        assert!(error.contains("Удалено 1 из 2."), "{error}");
        assert!(!last.exists());
    }

    #[test]
    fn never_clears_the_read_only_attribute() {
        let fixture = Fixture::new();
        let file = fixture.0.join("file");
        let selection = [snapshot(&file)];
        let original = fs::metadata(&file).unwrap().permissions();
        let mut protected = original.clone();
        protected.set_readonly(true);
        fs::set_permissions(&file, protected).unwrap();
        let done = AtomicU64::new(0);
        let result = delete(&selection, &done);
        let unchanged = fs::metadata(&file).unwrap().permissions().readonly();
        fs::set_permissions(&file, original).unwrap();
        assert!(result.is_err() && unchanged);
        assert_eq!(done.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn removes_only_confirmed_fixture_and_reports_progress() {
        let fixture = Fixture::new();
        let file = fixture.0.join("file");
        let done = AtomicU64::new(0);
        let result = delete(&[snapshot(&file)], &done);
        #[cfg(unix)]
        if unsafe { libc::geteuid() } == 0 {
            assert!(result.is_err() && file.is_file());
            return;
        }
        result.unwrap();
        assert!(!file.exists() && fixture.0.is_dir());
        assert_eq!(done.load(Ordering::Relaxed), 1);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_replaced_parent_even_if_target_inode_matches() {
        let fixture = Fixture::new();
        let file = fixture.0.join("file");
        let link = fixture.0.join("link");
        std::os::unix::fs::symlink(&fixture.0, &link).unwrap();
        let mut node = capture(&file);
        node.path = link.join("file");
        assert!(remove_checked(&node).is_err());
        assert!(file.exists() && link.is_symlink());
        let root = fs::symlink_metadata(&fixture.0).unwrap();
        assert!(prepare_test(&fixture.0, &root, 7, 1, |_, _| true).is_err());
    }
}
