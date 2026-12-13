use super::{
    classify::Folder, fs, modified_seconds, signature, Batch, Entry, MetadataExt, Path, PathBuf,
    Progress, Relaxed, FOLDER,
};
use std::{
    collections::{HashMap, HashSet},
    env,
    ffi::OsString,
    io,
    sync::Mutex,
};

#[cfg(target_os = "linux")]
const AVOID: &[&str] = &["/dev", "/proc", "/sys", "/run"];
#[cfg(target_os = "macos")]
const AVOID: &[&str] = &[
    "/dev",
    "/System/Volumes",
    "/Volumes",
    "/net",
    "/home",
    "/Network",
];

pub(super) fn root_path(root: &Path, meta: &fs::Metadata) -> Result<PathBuf, String> {
    if !meta.is_dir() {
        return Err(tr!(
            "Выберите обычную папку или диск без перенаправления.",
            "Choose a folder or drive that is not redirected."
        )
        .into());
    }
    // Resolve parent aliases, e.g. /var -> /private/var on macOS, only after
    // rejecting a symbolic link as the selected directory itself.
    let path = root.canonicalize().map_err(|e| e.to_string())?;
    if ["/dev", "/proc", "/sys"]
        .iter()
        .any(|p| path.starts_with(p))
        || AVOID.iter().any(|p| path == Path::new(p))
    {
        return Err(tr!(
            "Системная виртуальная папка недоступна для анализа.",
            "This virtual system folder cannot be scanned."
        )
        .into());
    }
    Ok(path)
}

pub(super) struct Policy {
    pub(super) now: u64,
    device: u64,
    uid: u32,
    locations: Vec<(PathBuf, Folder)>,
    excluded: HashMap<PathBuf, HashSet<OsString>>,
    visited: Mutex<HashSet<u64>>,
}

impl Policy {
    pub(super) fn new(now: u64, device: u64) -> Self {
        // SAFETY: geteuid takes no arguments and cannot fail.
        let uid = unsafe { libc::geteuid() };
        let mut policy = Self {
            now,
            device,
            uid,
            locations: Vec::new(),
            excluded: HashMap::new(),
            visited: Mutex::default(),
        };
        // Linux bind mounts need not have a different device number. Exclude
        // their exact names before even requesting metadata (also avoids
        // triggering automounts). A selected mount itself remains scannable.
        for mount in crate::volumes::mount_points() {
            policy.exclude(Path::new(&mount));
        }
        for path in AVOID {
            policy.exclude(Path::new(path));
        }
        if let Some(home) = env::var_os("HOME").map(PathBuf::from).filter(|p| {
            p.is_absolute() && p.parent().is_some() && fs::metadata(p).is_ok_and(|m| m.uid() == uid)
        }) {
            #[cfg(target_os = "macos")]
            let cache = home.join("Library/Caches");
            #[cfg(target_os = "linux")]
            let cache = env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(".cache"));
            if cache != home
                && cache.starts_with(&home)
                && !cache
                    .components()
                    .any(|c| c == std::path::Component::ParentDir)
            {
                policy.location(cache, Folder::Cache);
            }
        }
        let temp = env::temp_dir();
        if temp.is_absolute()
            && matches!(
                temp.file_name().and_then(|n| n.to_str()),
                Some("tmp" | "Temp" | "temp" | "T")
            )
        {
            policy.location(temp, Folder::Temp);
        }
        for temp in ["/tmp", "/var/tmp"] {
            policy.location(PathBuf::from(temp), Folder::Temp);
        }
        policy
    }

    fn location(&mut self, path: PathBuf, kind: Folder) {
        // Never allow a symlinked cache location to classify its target
        // (potentially the user's entire home) as disposable.
        #[cfg(target_os = "macos")]
        let path = if path.starts_with("/var") || path.starts_with("/tmp") {
            Path::new("/private").join(path.strip_prefix("/").unwrap())
        } else {
            path
        };
        #[cfg(target_os = "macos")]
        if let Ok(relative) = path.strip_prefix("/") {
            self.locations
                .push((Path::new("/System/Volumes/Data").join(relative), kind));
        }
        self.locations.push((path, kind));
    }

    fn exclude(&mut self, path: &Path) {
        if let (Some(parent), Some(child)) = (path.parent(), path.file_name()) {
            self.excluded
                .entry(parent.to_owned())
                .or_default()
                .insert(child.to_owned());
        }
    }

    fn folder(&self, path: &Path, owner: u32) -> Folder {
        for (base, kind) in &self.locations {
            if let Ok(relative) = path.strip_prefix(base) {
                let shared_tmp = relative.as_os_str().is_empty() && matches!(kind, Folder::Temp);
                if (owner == self.uid || shared_tmp)
                    && !relative
                        .iter()
                        .any(|c| c.as_encoded_bytes().starts_with(b"."))
                {
                    return *kind;
                }
            }
        }
        Folder::Protected
    }
}

impl Batch {
    pub(super) fn read(
        &mut self,
        path: &str,
        policy: &Policy,
        progress: &Progress,
        expected: u64,
    ) -> io::Result<()> {
        let path = Path::new(path);
        // Check the directory again after it has left the work queue. The
        // inode guard also prevents loops if the mount table was unavailable.
        let dir = fs::symlink_metadata(path)?;
        if !dir.is_dir()
            || dir.dev() != policy.device
            || dir.ino() != expected
            || !policy.visited.lock().unwrap().insert(dir.ino())
        {
            return Err(io::Error::other(tr!(
                "Папка изменилась или уже просмотрена.",
                "The folder changed or has already been scanned."
            )));
        }
        let folder = policy.folder(path, dir.uid());
        let excluded = policy.excluded.get(path);
        for child in fs::read_dir(path)? {
            if progress.cancel.load(Relaxed) {
                break;
            }
            let Ok(child) = child else {
                self.summary.skipped += 1;
                continue;
            };
            let name = child.file_name();
            if excluded.is_some_and(|set| set.contains(&name)) {
                self.summary.skipped += 1;
                continue;
            }
            // DirEntry::metadata does not follow symlinks. Reject non-UTF-8
            // names instead of creating a lossy path for later file actions.
            let (Some(name), Ok(meta)) = (name.to_str(), child.metadata()) else {
                self.summary.skipped += 1;
                continue;
            };
            // Some filesystems (notably WSL1 lxfs) have already substituted
            // invalid bytes by the time readdir returns the name.
            if name.contains('\u{fffd}')
                || meta.dev() != policy.device
                || !(meta.is_dir() || meta.is_file())
            {
                self.summary.skipped += 1;
                continue;
            }
            let mut entry = Entry {
                name_start: self.names.len() as u32,
                signature: signature(name),
                modified: modified_seconds(&meta),
                subsecond: super::modified_subsecond(&meta),
                file_id: meta.ino(),
                ..Entry::default()
            };
            if meta.is_dir() {
                entry.kind = FOLDER;
                self.summary.dirs += 1;
            } else {
                entry.size = meta.len();
                let location = if meta.uid() == policy.uid && meta.nlink() == 1 {
                    folder
                } else {
                    Folder::Protected
                };
                entry.kind = self
                    .summary
                    .record(name, &entry, meta.mode(), location, policy);
            }
            self.names.push_str(name);
            self.entries.push(entry);
            if self.entries.len().is_multiple_of(4096) {
                self.summary.report(progress);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::classify::{Summary, CACHE, CLEAN};

    #[test]
    fn cache_candidates_stay_inside_owned_directories() {
        let mut policy = Policy::new(1_900_000_000, 1);
        policy.locations.clear();
        let home = Path::new("/Users/example");
        let cache = home.join("Library/Caches");
        policy.location(cache.clone(), Folder::Cache);
        let mut summary = Summary::default();
        let file = Entry {
            modified: 1_800_000_000,
            size: 12,
            ..Entry::default()
        };
        let mut candidate = |dir: &Path, owner, name, mode| {
            summary.record(name, &file, mode, policy.folder(dir, owner), &policy) & CLEAN
        };
        let uid = policy.uid;
        assert_eq!(candidate(&cache, uid, "data", 0o600), CACHE);
        assert_eq!(candidate(&cache, uid ^ 1, "data", 0o600), 0);
        assert_eq!(candidate(&cache, uid, "data", 0o400), 0);
        assert_eq!(candidate(&cache, uid, "data", 0o700), 0);
        assert_eq!(candidate(&cache, uid, "data.lock", 0o600), 0);
        assert_eq!(candidate(home, uid, "other.tmp", 0o600), 0);
        assert_eq!(
            candidate(&home.join("Library/Caches_copy"), uid, "data", 0o600),
            0
        );
        #[cfg(target_os = "macos")]
        assert_eq!(
            candidate(
                Path::new("/System/Volumes/Data/Users/example/Library/Caches"),
                uid,
                "data",
                0o600
            ),
            CACHE
        );
    }

    #[test]
    fn mount_exclusions_are_exact_parent_child_pairs() {
        let mut policy = Policy::new(0, 0);
        policy.exclude(Path::new("/mnt/sample/other volume"));
        let excluded = &policy.excluded[Path::new("/mnt/sample")];
        assert!(excluded.contains(std::ffi::OsStr::new("other volume")));
        assert!(!excluded.contains(std::ffi::OsStr::new("other volume 2")));
        assert!(policy.excluded[Path::new("/")].contains(std::ffi::OsStr::new("dev")));
    }
}
