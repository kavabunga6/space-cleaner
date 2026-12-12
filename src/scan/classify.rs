#[cfg(unix)]
pub(super) use super::unix::Policy;
use super::{Entry, Progress, Relaxed};
use serde_json::{json, Value};
#[cfg(windows)]
use std::env;
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_SYSTEM,
};

pub(super) const LARGE: u32 = 1;
pub(super) const OLD: u32 = 2;
pub(super) const TEMP: u32 = 4;
pub(super) const CACHE: u32 = 8;
pub(super) const CLEAN: u32 = TEMP | CACHE;
const DAY: u64 = 86_400;
const TYPES: [&str; 7] = [
    "video",
    "images",
    "audio",
    "documents",
    "archives",
    "apps",
    "other",
];
const TYPE_BIT: u32 = 1 << 8;

pub(super) fn type_flag(key: &str) -> Option<u32> {
    TYPES.iter().position(|&t| key == t).map(|i| TYPE_BIT << i)
}

fn file_type(name: &str, _attrs: u32) -> usize {
    #[cfg(unix)]
    let fallback = if _attrs & 0o111 != 0
        || name.rsplit_once(".so.").is_some_and(|(_, version)| {
            !version.is_empty() && version.bytes().all(|b| b == b'.' || b.is_ascii_digit())
        }) {
        5
    } else {
        6
    };
    #[cfg(windows)]
    let fallback = 6;
    let Some((_, ext)) = name.rsplit_once('.') else {
        return fallback;
    };
    if ext.len() > 12 || !ext.is_ascii() {
        return fallback;
    }
    let mut lower = [0; 12];
    lower[..ext.len()].copy_from_slice(ext.as_bytes());
    lower.make_ascii_lowercase();
    match &lower[..ext.len()] {
        b"mp4" | b"mkv" | b"avi" | b"mov" | b"webm" | b"flv" | b"wmv" | b"m4v" | b"mpg"
        | b"mpeg" | b"m2ts" | b"3gp" => 0,
        b"jpg" | b"jpeg" | b"png" | b"gif" | b"webp" | b"bmp" | b"svg" | b"heic" | b"heif"
        | b"avif" | b"psd" | b"dng" | b"tif" | b"tiff" | b"raw" | b"cr2" | b"nef" | b"ico" => 1,
        b"mp3" | b"aac" | b"flac" | b"ogg" | b"wav" | b"m4a" | b"opus" | b"wma" | b"aiff"
        | b"alac" | b"mid" => 2,
        b"doc" | b"docx" | b"pdf" | b"xls" | b"xlsx" | b"csv" | b"ppt" | b"pptx" | b"odt"
        | b"ods" | b"odp" | b"rtf" | b"txt" | b"epub" | b"md" | b"fb2" | b"pages" | b"numbers"
        | b"key" => 3,
        b"zip" | b"7z" | b"rar" | b"gz" | b"bz2" | b"xz" | b"tar" | b"tgz" | b"cab" | b"iso"
        | b"zst" | b"lz4" | b"tbz2" | b"txz" | b"lzma" => 4,
        b"exe" | b"dll" | b"msi" | b"sys" | b"msix" | b"appx" | b"msixbundle" | b"jar" | b"apk"
        | b"com" | b"ocx" | b"deb" | b"rpm" | b"pkg" | b"mpkg" | b"dmg" | b"appimage"
        | b"dylib" | b"so" | b"snap" | b"flatpak" | b"flatpakref" | b"ipa" | b"app" => 5,
        _ => fallback,
    }
}

#[cfg(windows)]
pub(super) struct Policy {
    now: u64,
    temp: String,
    local: Option<String>,
    protected: Vec<String>,
}

#[derive(Clone, Copy)]
pub(super) enum Folder {
    Protected,
    Temp,
    Cache,
    #[cfg(windows)]
    Ordinary,
}

#[cfg(windows)]
fn normalize(path: &str) -> String {
    path.strip_prefix(r"\\?\")
        .unwrap_or(path)
        .trim_end_matches('\\')
        .to_lowercase()
}

#[cfg(windows)]
fn below(path: &str, base: &str) -> bool {
    !base.is_empty()
        && path
            .strip_prefix(base)
            .is_some_and(|s| s.is_empty() || s.starts_with('\\'))
}

#[cfg(windows)]
impl Policy {
    pub(super) fn new(now: u64) -> Self {
        Self {
            now,
            temp: normalize(&env::temp_dir().to_string_lossy()),
            local: env::var("LOCALAPPDATA").ok().map(|p| normalize(&p)),
            protected: [
                "SystemRoot",
                "ProgramFiles",
                "ProgramFiles(x86)",
                "ProgramW6432",
                "ProgramData",
            ]
            .iter()
            .filter_map(|k| env::var(k).ok())
            .map(|p| normalize(&p))
            .collect(),
        }
    }

    pub(super) fn folder(&self, path: &str) -> Folder {
        let path = normalize(path);
        if self.protected.iter().any(|base| below(&path, base))
            || path.split('\\').nth(1).is_some_and(|p| {
                matches!(
                    p,
                    "windowsapps"
                        | "wpsystem"
                        | "boot"
                        | "efi"
                        | "config.msi"
                        | "$windows.~bt"
                        | "$winreagent"
                )
            })
            || path.contains(r"\appdata\local\microsoft\windows")
            || path.contains(r"\appdata\roaming\microsoft\windows")
            || path.split('\\').any(|p| {
                matches!(
                    p,
                    "$recycle.bin"
                        | "system volume information"
                        | "recovery"
                        | "windows"
                        | "windows.old"
                        | "program files"
                        | "program files (x86)"
                        | "programdata"
                )
            })
        {
            return Folder::Protected;
        }
        if below(&path, &self.temp) {
            return Folder::Temp;
        }
        if let Some(local) = self.local.as_deref() {
            if let Some(suffix) = path.strip_prefix(local) {
                if browser_cache(suffix) {
                    return Folder::Cache;
                }
            }
        }
        Folder::Ordinary
    }
}

#[cfg(windows)]
fn browser_cache(suffix: &str) -> bool {
    if let Some(firefox) = suffix.strip_prefix(r"\mozilla\firefox\profiles\") {
        return firefox
            .split_once('\\')
            .is_some_and(|(_, p)| below(p, r"cache2\entries"));
    }
    [
        r"\google\chrome\user data\",
        r"\microsoft\edge\user data\",
        r"\bravesoftware\brave-browser\user data\",
        r"\yandex\yandexbrowser\user data\",
    ]
    .iter()
    .any(|&browser| {
        suffix
            .strip_prefix(browser)
            .and_then(|p| p.split_once('\\'))
            .is_some_and(|(profile, sub)| {
                (profile == "default"
                    || profile
                        .strip_prefix("profile ")
                        .is_some_and(|v| v.parse::<u32>().is_ok()))
                    && [r"cache\cache_data", "code cache", "gpucache"]
                        .iter()
                        .any(|dir| below(sub, dir))
            })
    })
}

#[derive(Default, Copy, Clone)]
struct Tally {
    size: u64,
    count: u64,
}

impl Tally {
    fn add(&mut self, size: u64, count: u64) {
        self.size = self.size.saturating_add(size);
        self.count += count;
    }
}

#[derive(Default)]
pub(super) struct Summary {
    pub(super) skipped: u64,
    pub(super) dirs: u64,
    total: Tally,
    clean: Tally,
    old: Tally,
    large: Tally,
    types: [Tally; TYPES.len()],
    published: [u64; 4],
}

impl Summary {
    pub(super) fn bytes(&self) -> u64 {
        self.total.size
    }

    pub(super) fn record(
        &mut self,
        name: &str,
        e: &Entry,
        attrs: u32,
        folder: Folder,
        policy: &Policy,
    ) -> u32 {
        let category = file_type(name, attrs);
        let mut flags = TYPE_BIT << category;
        if e.size >= 100 * 1024 * 1024 {
            flags |= LARGE;
        }
        let age = policy.now.saturating_sub(e.modified as u64);
        if e.modified != 0 && age > 365 * DAY {
            flags |= OLD;
        }
        #[cfg(windows)]
        let eligible =
            attrs & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_READONLY) == 0;
        #[cfg(unix)]
        let eligible = attrs & 0o200 != 0
            && attrs & 0o111 == 0
            && !name.starts_with('.')
            && !matches!(name, "lock" | "lockfile")
            && !name.ends_with(".lock")
            && !name.ends_with(".pid");
        if e.modified != 0 && age > 7 * DAY && e.size > 0 && eligible {
            flags |= match folder {
                Folder::Temp => TEMP,
                Folder::Cache => CACHE,
                #[cfg(windows)]
                Folder::Ordinary
                    if name
                        .rsplit_once('.')
                        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("tmp")) =>
                {
                    TEMP
                }
                _ => 0,
            };
        }
        self.add_file(category, flags, e.size);
        flags
    }

    pub(super) fn include_indexed(&mut self, entry: &Entry) {
        let category = (entry.kind / TYPE_BIT).trailing_zeros() as usize;
        self.add_file(category, entry.kind, entry.size);
    }

    fn add_file(&mut self, category: usize, flags: u32, size: u64) {
        self.total.add(size, 1);
        self.types[category].add(size, 1);
        if flags & LARGE != 0 {
            self.large.add(size, 1);
        }
        if flags & OLD != 0 {
            self.old.add(size, 1);
        }
        if flags & CLEAN != 0 {
            self.clean.add(size, 1);
        }
    }

    pub(super) fn merge(&mut self, batch: &Self) {
        self.dirs += batch.dirs;
        self.skipped += batch.skipped;
        self.total.add(batch.total.size, batch.total.count);
        self.clean.add(batch.clean.size, batch.clean.count);
        self.old.add(batch.old.size, batch.old.count);
        self.large.add(batch.large.size, batch.large.count);
        for (total, added) in self.types.iter_mut().zip(batch.types) {
            total.add(added.size, added.count);
        }
    }

    pub(super) fn report(&mut self, progress: &Progress) {
        let current = [self.total.count, self.dirs, self.total.size, self.skipped];
        let counters = [
            &progress.files,
            &progress.dirs,
            &progress.bytes,
            &progress.skipped,
        ];
        for (i, counter) in counters.into_iter().enumerate() {
            if current[i] > self.published[i] {
                counter.fetch_add(current[i] - self.published[i], Relaxed);
            }
        }
        self.published = current;
    }

    pub(super) fn json(&self) -> Value {
        let types: Vec<_> = TYPES
            .iter()
            .zip(self.types)
            .map(|(key, tally)| json!({"key": key, "size": tally.size, "count": tally.count}))
            .collect();
        json!({
            "files": self.total.count, "bytes": self.total.size,
            "dirs": self.dirs, "skipped": self.skipped,
            "cleanBytes": self.clean.size, "cleanCount": self.clean.count,
            "oldBytes": self.old.size, "oldCount": self.old.count,
            "largeBytes": self.large.size, "largeCount": self.large.count,
            "types": types
        })
    }
}
