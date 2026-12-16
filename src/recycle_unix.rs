//! Native Trash only. Neither backend has a permanent-delete fallback.
use crate::volumes;
use std::{
    collections::HashSet,
    env, fs,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

// The writable macOS data volume also exposes home directories under the
// physical APFS path. Apply the same rules through either name.
fn public_name(path: &str) -> &str {
    #[cfg(target_os = "macos")]
    if let Some(name) = path.strip_prefix("/System/Volumes/Data") {
        if name.starts_with("/Users/") || name.starts_with("/private/var/folders/") {
            return name;
        }
    }
    path
}

fn ordinary(path: &str) -> bool {
    path.starts_with('/')
        && !path[1..].split('/').any(|p| matches!(p, "" | "." | ".."))
        && !path.chars().any(|c| {
            c.is_control()
                || matches!(c, '\u{fffd}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

#[cfg(target_os = "macos")]
fn verified_temp_root() -> Option<PathBuf> {
    // macOS normally gives each user /var/folders/<bucket>/<id>/T/.
    // Never let a redirected TMPDIR grant access to arbitrary paths.
    let configured = env::var("TMPDIR").ok()?;
    let configured = configured.trim_end_matches('/');
    if !ordinary(configured) {
        return None;
    }
    let root = Path::new(public_name(configured));
    let root = match root.strip_prefix("/var") {
        Ok(relative) => Path::new("/private/var").join(relative),
        Err(_) => root.to_owned(),
    };
    if !root.starts_with("/private/var/folders")
        || fs::canonicalize(&root).ok()?.to_str().map(public_name) != root.to_str()
    {
        return None;
    }
    // SAFETY: geteuid has no pointer arguments.
    let uid = unsafe { libc::geteuid() };
    let meta = fs::symlink_metadata(&root).ok()?;
    (uid != 0 && meta.is_dir() && meta.uid() == uid && meta.mode() & 0o022 == 0).then_some(root)
}

#[cfg(target_os = "macos")]
fn under_temp(path: &Path, root: &Path) -> bool {
    root.strip_prefix("/private/var/folders")
        .is_ok_and(|suffix| suffix.components().count() == 3)
        && matches!(
            root.file_name().and_then(|n| n.to_str()),
            Some("T" | "tmp" | "Temp" | "temp")
        )
        && path != root
        && path.starts_with(root)
}

/// Reuse location lookups only within one listing or selection. At deletion
/// time inspect() requests fresh paths, mount boundaries and file metadata.
pub(crate) struct Protection {
    home: Option<PathBuf>,
    trash: Option<PathBuf>,
    executable: Option<PathBuf>,
    #[cfg(target_os = "macos")]
    temp: std::sync::OnceLock<Option<PathBuf>>,
}

impl Protection {
    pub(crate) fn new() -> Self {
        Self {
            home: env::var("HOME")
                .ok()
                .map(|home| PathBuf::from(public_name(&home).to_lowercase())),
            trash: env::var("XDG_DATA_HOME")
                .ok()
                .map(|data| PathBuf::from(data.to_lowercase()).join("trash")),
            executable: env::current_exe()
                .ok()
                .map(|exe| PathBuf::from(public_name(&exe.to_string_lossy()).to_lowercase())),
            #[cfg(target_os = "macos")]
            temp: Default::default(),
        }
    }

    pub(crate) fn blocked(&self, path: &str) -> bool {
        !ordinary(path) || self.protected(public_name(path))
    }

    fn protected(&self, raw: &str) -> bool {
        let lower = raw.to_lowercase();
        let path = lower.as_str();
        let mut parts = path[1..].split('/');
        let (Some(first), Some(second)) = (parts.next(), parts.next()) else {
            return true;
        };
        match first {
            "bin" | "boot" | "dev" | "etc" | "lib" | "lib32" | "lib64" | "opt" | "proc"
            | "root" | "sbin" | "srv" | "sys" | "usr" | "applications" | "cores" | "library"
            | "network" | "system" | "nix" | "snap" | "lost+found" => return true,
            "run" if second != "media" || parts.nth(2).is_none() => return true,
            "var" | "private" if second != "tmp" || parts.next().is_none() => {
                #[cfg(target_os = "macos")]
                if !self
                    .temp
                    .get_or_init(verified_temp_root)
                    .as_ref()
                    .is_some_and(|root| under_temp(Path::new(raw), root))
                {
                    return true;
                }
                #[cfg(not(target_os = "macos"))]
                return true;
            }
            "users" | "home" | "volumes" | "mnt" | "media" if parts.next().is_none() => {
                return true
            }
            _ => {}
        }
        if path.ends_with("/.local/share/trash")
            || path.contains("/.local/share/trash/")
            || path[1..].split('/').any(|p| {
                matches!(
                    p,
                    ".trash"
                        | ".trashes"
                        | ".spotlight-v100"
                        | ".fseventsd"
                        | ".documentrevisions-v100"
                        | "$recycle.bin"
                        | "system volume information"
                        | ".ssh"
                        | ".gnupg"
                ) || p.starts_with(".trash-")
            })
        {
            return true;
        }
        let target = Path::new(path);
        if let Some(home) = &self.home {
            if home.starts_with(target) {
                return true;
            }
            if let Ok(child) = target.strip_prefix(home) {
                if matches!(
                    child.to_str(),
                    Some(
                        "desktop"
                            | "documents"
                            | "downloads"
                            | "pictures"
                            | "public"
                            | "music"
                            | "movies"
                            | "videos"
                            | "library"
                            | "library/caches"
                            | "library/application support"
                            | ".config"
                            | ".cache"
                            | ".local"
                            | ".local/share"
                    )
                ) || child.starts_with("library/keychains")
                    || child.starts_with("library/preferences")
                {
                    return true;
                }
            }
        }
        self.trash
            .as_ref()
            .is_some_and(|trash| trash.starts_with(target) || target.starts_with(trash))
            || self
                .executable
                .as_ref()
                .is_some_and(|exe| exe.starts_with(target))
    }
}

pub fn blocked(path: &str) -> bool {
    Protection::new().blocked(path)
}

fn at_or_above_mount(path: &Path, mounts: &HashSet<String>) -> bool {
    mounts
        .iter()
        .any(|m| Path::new(public_name(m)).starts_with(path))
}

fn long_path_error() -> &'static str {
    tr!(
        "Имя или путь слишком длинные для Корзины. Сократите имя или путь и обновите папку.",
        "The name or path is too long for the Trash. Shorten it and refresh the folder."
    )
}

fn checked_metadata(path: &Path) -> Result<fs::Metadata, String> {
    let inaccessible = |e: std::io::Error| {
        if e.raw_os_error() == Some(libc::ENAMETOOLONG) {
            return long_path_error().to_owned();
        }
        tr_format!(
            "Не удалось проверить «{}». {e}",
            "Could not check “{}”. {e}",
            path.display()
        )
    };
    let mut prefix = PathBuf::new();
    let mut parent_device = None;
    for part in path.components() {
        prefix.push(part);
        let meta = fs::symlink_metadata(&prefix).map_err(inaccessible)?;
        if meta.is_symlink() {
            return Err(tr_format!(
                "Путь проходит через ссылку — {}",
                "The path passes through a link — {}",
                prefix.display()
            ));
        }
        if prefix == path {
            if !meta.is_dir() && !meta.is_file() {
                return Err(tr!(
                    "Для очистки доступны только обычные файлы и папки.",
                    "Only regular files and folders can be cleaned up."
                )
                .into());
            }
            if Some(meta.dev()) != parent_device {
                return Err(tr!(
                    "Корень тома защищён от очистки.",
                    "The volume root is protected from cleanup."
                )
                .into());
            }
            // SAFETY: geteuid reads the effective user ID, with no pointer arguments.
            let uid = unsafe { libc::geteuid() };
            if uid == 0 || meta.uid() != uid {
                return Err(tr!(
                    "Для очистки выберите собственные файлы и запустите приложение без прав root.",
                    "Select files you own and run the app without root privileges."
                )
                .into());
            }
            let actual = fs::canonicalize(path).map_err(inaccessible)?;
            if actual.to_str().map(public_name) != path.to_str().map(public_name) {
                return Err(tr!(
                    "Адрес объекта изменился. Повторите анализ.",
                    "The item location changed. Scan again."
                )
                .into());
            }
            return Ok(meta);
        }
        parent_device = Some(meta.dev());
    }
    Err(tr!("Пустой путь.", "Empty path.").into())
}

fn inspect<'a>(
    path: &'a Path,
    mounts: &HashSet<String>,
) -> Result<(&'a Path, fs::Metadata), String> {
    let raw = path.to_str().ok_or(tr!(
        "Недопустимая кодировка пути.",
        "Invalid path encoding."
    ))?;
    if blocked(raw) {
        return Err(tr_format!(
            "Объект защищён от очистки — {raw}",
            "This item is protected from cleanup — {raw}"
        ));
    }
    let visible = Path::new(public_name(raw));
    if mounts.is_empty() {
        return Err(tr!(
            "Не удалось проверить подключённые тома. Очистка остановлена.",
            "Could not check mounted volumes. Cleanup stopped."
        )
        .into());
    }
    if at_or_above_mount(visible, mounts) {
        return Err(tr_format!(
            "Нельзя переместить том или папку с точкой подключения — {raw}",
            "Cannot move a volume or a folder with a mount point — {raw}"
        ));
    }
    let meta = checked_metadata(path)?;
    if visible != path {
        let alias = checked_metadata(visible)?;
        if !crate::service::same_file(&alias, &meta) {
            return Err(tr!(
                "Адрес объекта изменился. Повторите анализ.",
                "The item location changed. Scan again."
            )
            .into());
        }
        return Ok((visible, alias));
    }
    Ok((visible, meta))
}

pub fn validate(path: &Path) -> Result<(), String> {
    inspect(path, &volumes::mount_points()).map(|_| ())
}

#[cfg(target_os = "linux")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use gtk::gio::{self, prelude::FileExt};
    gio::File::for_path(path)
        .trash(None::<&gio::Cancellable>)
        .map_err(|error| {
            if error.matches(gio::IOErrorEnum::FilenameTooLong) {
                long_path_error().to_owned()
            } else {
                error.to_string()
            }
        })
}

#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use trash::macos::{DeleteMethod, TrashContextExtMacos};
    let mut context = trash::TrashContext::new();
    context.set_delete_method(DeleteMethod::NsFileManager);
    context.delete(path).map_err(|error| error.to_string())
}

fn check_source(current: &fs::Metadata, expected: &fs::Metadata) -> Result<(), String> {
    if current.uid() != expected.uid()
        || current.mode() != expected.mode()
        || !crate::service::same_file(current, expected)
    {
        return Err(tr!(
            "Объект изменился. Повторите анализ.",
            "The item changed. Scan again."
        )
        .into());
    }
    Ok(())
}

// The component checks and canonicalization in inspect can take time.
// Reopen without following the last link and pin the inode through the
// native Trash call. Both native APIs still perform the move by path.
fn move_checked(
    path: &Path,
    expected: &fs::Metadata,
    move_item: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    let access = libc::O_PATH;
    #[cfg(target_os = "macos")]
    let access = libc::O_EVTONLY;
    let source = fs::OpenOptions::new()
        .read(true)
        .custom_flags(access | libc::O_NOFOLLOW)
        .open(path)
        .map_err(|e| e.to_string())?;
    let current = source.metadata().map_err(|e| e.to_string())?;
    check_source(&current, expected)?;
    move_item(path)
}

/// Compare each object against the metadata from the confirmation dialog.
/// A batch can partially succeed.
pub fn recycle(
    paths: &[(PathBuf, fs::Metadata)],
    hwnd: isize,
    done: &AtomicU64,
) -> Result<(), String> {
    let results = recycle_batch(paths, hwnd, done)?;
    let mut errors = paths
        .iter()
        .zip(results)
        .filter_map(|((path, _), result)| result.err().map(|reason| (path, reason)));
    let Some((path, reason)) = errors.next() else {
        return Ok(());
    };
    let skipped = 1 + errors.count();
    let name = path
        .file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy();
    Err(tr_format!(
        "В Корзину перемещено {} из {}. Пропущено {skipped}. {name} — {reason}",
        "Moved {} of {} to the Trash. Skipped {skipped}. {name} — {reason}",
        paths.len() - skipped,
        paths.len()
    ))
}

/// Return one outcome per attempted path, including any skipped objects.
pub(crate) fn recycle_batch(
    paths: &[(PathBuf, fs::Metadata)],
    _hwnd: isize,
    done: &AtomicU64,
) -> Result<Vec<Result<(), String>>, String> {
    if paths.is_empty() {
        return Err(tr!("Выберите хотя бы один объект.", "Select at least one item.").into());
    }
    let mut results = Vec::with_capacity(paths.len());
    for (source, expected) in paths {
        // A mount can appear inside a later selection during a long batch.
        let result = inspect(source, &volumes::mount_points()).and_then(|(path, current)| {
            check_source(&current, expected)?;
            move_checked(path, expected, move_to_trash)
        });
        results.push(result);
        done.fetch_add(1, Ordering::Relaxed);
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn final_check_accepts_long_names_and_rejects_replacements_and_links() {
        let dir =
            crate::test_temp_dir().join(format!("space-cleaner-bin-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let name = dir.join(format!("{}.tmp", "🔍".repeat(62)));
        let saved = dir.join("saved.tmp");
        fs::write(&name, b"original").unwrap();
        let expected = fs::symlink_metadata(&name).unwrap();
        move_checked(&name, &expected, |actual| {
            assert_eq!(actual, name);
            Ok(())
        })
        .unwrap();
        fs::rename(&name, &saved).unwrap();
        fs::write(&name, b"replaced").unwrap();
        assert!(move_checked(&name, &expected, |_| unreachable!()).is_err());
        fs::remove_file(&name).unwrap();
        std::os::unix::fs::symlink(&saved, &name).unwrap();
        assert!(move_checked(&name, &expected, |_| unreachable!()).is_err());
        fs::remove_file(&name).unwrap();
        assert_eq!(fs::read(&saved).unwrap(), b"original");
        fs::remove_file(&saved).unwrap();
        fs::remove_dir(&dir).unwrap();
    }

    #[test]
    fn refuses_ambiguous_names_and_sensitive_locations() {
        for path in [
            "/",
            "relative",
            "/home",
            "/Users/test",
            "/Users/test//name",
            "/tmp/../etc/test",
            "/tmp/./other",
            "/tmp/bad\nname",
            "/tmp/\u{fffd}",
            "/tmp/a\u{202e}exe",
            "/usr/local/bin/app",
            "/etc/config",
            "/proc/self/fd/1",
            "/System/Library/data",
            "/Volumes/Backup",
            "/Volumes/USB/.Trashes/501/a",
            "/home/test/.Trash/a",
            "/home/test/.local/share/Trash/files/a",
            "/mnt/data/.Trash-1000/files/a",
            "/home/test/.ssh/key",
        ] {
            assert!(blocked(path), "{path}");
        }
        assert!(!blocked("/home/test/Downloads/Файл 1.iso"));
        assert!(!blocked("/Users/test/Library/Caches/example/tmp.bin"));
    }

    #[test]
    fn selection_protects_custom_roots_and_exact_ancestors() {
        let rules = Protection {
            home: Some("/data/account".into()),
            trash: Some("/user/storage/trash".into()),
            executable: Some("/custom/apps/viewer".into()),
            #[cfg(target_os = "macos")]
            temp: Default::default(),
        };
        for path in [
            "/data/account",
            "/data/account/Downloads",
            "/data/account/.local/share/Trash",
            "/data/account/.local/share/Trash/metadata",
            "/data/account/Library/Keychains/user",
            "/user/storage",
            "/user/storage/Trash/files/a",
            "/custom/apps/viewer",
            "/custom/apps",
            "/run/media/user/device",
        ] {
            assert!(rules.blocked(path), "{path}");
        }
        for path in [
            "/data/account/Downloads/one",
            "/data/account/.local/share/Trash-x/files",
            "/user/storage/Trash-other/dir",
            "/custom/apps/viewer.tmp",
            "/run/media/user/device/file",
        ] {
            assert!(!rules.blocked(path), "{path}");
        }
    }

    #[test]
    fn protects_bind_mounts_and_ancestors_only() {
        let mounts = HashSet::from(["/".into(), "/home/test/data/mount".into()]);
        for path in ["/home/test/data", "/home/test/data/mount"] {
            assert!(at_or_above_mount(Path::new(path), &mounts));
        }
        for path in [
            "/home/test/data/mount/file",
            "/home/test/da",
            "/home/test/data/mount-2",
        ] {
            assert!(!at_or_above_mount(Path::new(path), &mounts));
        }
        assert!(inspect(Path::new("/home/test/data/mount"), &mounts).is_err());
        assert!(inspect(Path::new("/home/test/file"), &HashSet::new()).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn temp_exception_is_scoped_to_children_of_one_private_directory() {
        let root = Path::new("/private/var/folders/ab/example/T");
        assert!(under_temp(&root.join("my.tmp"), root));
        assert!(!under_temp(root, root));
        assert!(!under_temp(
            Path::new("/private/var/folders/ab/example/T2/my.tmp"),
            root
        ));
        assert!(!under_temp(
            Path::new("/private/var/folders/ab/another/T/my.tmp"),
            root
        ));
        assert!(!under_temp(
            Path::new("/private/var/db/cache"),
            Path::new("/private/var/db")
        ));
        assert_eq!(
            public_name("/System/Volumes/Data/private/var/folders/ab/example/T"),
            root.to_str().unwrap()
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn protects_physical_apfs_aliases() {
        assert!(blocked("/System/Volumes/Data/Users/test"));
        assert!(blocked("/System/Volumes/Data/Users/test/.Trash/item"));
        assert!(blocked("/System/Volumes/Data/Library/Preferences/test"));
        assert_eq!(
            public_name("/System/Volumes/Data/Users/test/Downloads/file"),
            "/Users/test/Downloads/file"
        );
    }
}
