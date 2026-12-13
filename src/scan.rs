//! Concurrent traversal. Win32 enumerates without a per-file open or stat.
//! Nodes store logical lengths. Hard links count once per name, compressed and
//! sparse files use their logical size. Skip links, reparse points and submounts.

mod classify;
mod refresh;
#[cfg(unix)]
mod unix;

use classify::{Policy, Summary, CACHE, CLEAN, LARGE, OLD, TEMP};
use memchr::memmem::Finder;
use serde_json::{json, Value};
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
#[cfg(windows)]
use std::os::windows::fs::MetadataExt;
use std::{
    collections::{HashMap, VecDeque},
    fs, io,
    path::{self, Path, PathBuf, MAIN_SEPARATOR},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Condvar, Mutex,
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};
#[cfg(windows)]
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW, FindNextFileW,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH,
        WIN32_FIND_DATAW,
    },
};

#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub dirs: AtomicU64,
    pub bytes: AtomicU64,
    pub skipped: AtomicU64,
    pub cancel: AtomicBool,
    top: Mutex<HashMap<u32, (String, u64)>>,
}

impl Progress {
    // Keep a live subtotal for each first-level directory, independent of
    // the final bottom-up aggregation. No index cloning in the polling path.
    fn record(&self, id: u32, name: &str, bytes: u64) {
        if bytes == 0 {
            return;
        }
        let mut top = self.top.lock().unwrap();
        let (_, size) = top.entry(id).or_insert_with(|| (name.to_owned(), 0));
        *size = size.saturating_add(bytes);
    }

    pub fn preview(&self) -> Value {
        let top = self.top.lock().unwrap();
        // ID zero represents loose files at the root. Resolve its label at
        // poll time so switching languages never rewrites directory names.
        let mut values: Vec<_> = top
            .iter()
            .map(|(&id, (name, bytes))| {
                let label = if id == 0 {
                    tr!("Файлы в корне", "Files in the root")
                } else {
                    name.as_str()
                };
                (label, *bytes)
            })
            .collect();
        if values.len() > 5 {
            values.select_nth_unstable_by_key(5, |v| std::cmp::Reverse(v.1));
            values.truncate(5);
        }
        values.sort_unstable_by_key(|v| std::cmp::Reverse(v.1));
        json!(values)
    }
}

// 32 bytes per entry plus the name. The high bit distinguishes a directory
// table index from a file's analysis flags. Siblings occupy a contiguous range.
const FOLDER: u32 = 1 << 31;

#[derive(Clone, Copy, Default)]
struct Entry {
    size: u64,
    signature: u64,
    name_start: u32,
    parent: u32,
    modified: u32,
    kind: u32,
}

#[derive(Default)]
struct Directory {
    first: u32,
    end: u32,
    files: u32,
    // Keep direct skips separate for a partial refresh. Nested skips are
    // accumulated alongside file counts for constant-time selection queries.
    skipped: u32,
    nested_skipped: u64,
}

#[derive(Default)]
pub struct Index {
    entries: Vec<Entry>,
    names: String,
    dirs: Vec<Directory>,
    summary: Summary,
    #[cfg(unix)]
    device: u64,
}

impl Index {
    fn name(&self, id: u32) -> &str {
        let i = id as usize;
        let end = self
            .entries
            .get(i + 1)
            .map_or(self.names.len(), |e| e.name_start as usize);
        &self.names[self.entries[i].name_start as usize..end]
    }

    fn ancestors(&self, mut id: u32) -> Vec<u32> {
        let mut ids = vec![id];
        while id != 0 {
            id = self.entries[id as usize].parent;
            ids.push(id);
        }
        ids.reverse();
        ids
    }

    fn full_path(&self, id: u32) -> String {
        let mut result = String::with_capacity(128);
        for component in self.ancestors(id) {
            if !result.is_empty() && !result.ends_with(MAIN_SEPARATOR) {
                result.push(MAIN_SEPARATOR);
            }
            result.push_str(self.name(component));
        }
        result
    }

    pub fn path(&self, id: u32) -> Option<PathBuf> {
        self.entries
            .get(id as usize)
            .map(|_| self.full_path(id).into())
    }

    pub fn stats(&self) -> Value {
        self.summary.json()
    }

    /// Indexed logical bytes, regular files and all skipped items in a selection.
    pub fn selection_info(&self, id: u32) -> Option<(u64, u64, u64)> {
        let entry = self.entries.get(id as usize)?;
        if entry.kind < FOLDER {
            return Some((entry.size, 1, 0));
        }
        let dir = &self.dirs[(entry.kind - FOLDER) as usize];
        Some((
            entry.size,
            u64::from(dir.files),
            u64::from(dir.skipped) + dir.nested_skipped,
        ))
    }

    /// Snapshot of indexed paths below a folder, including empty directories.
    /// Walk each child range once, keeping a single path buffer and a stack of
    /// offsets so deep trees need neither recursion nor repeated ancestor walks.
    pub fn descendants(&self, base: u32) -> HashMap<PathBuf, u32> {
        let Some(entry) = self.entries.get(base as usize).filter(|e| e.kind >= FOLDER) else {
            return HashMap::new();
        };
        let dir = &self.dirs[(entry.kind - FOLDER) as usize];
        let mut result = HashMap::with_capacity(dir.files as usize);
        let mut path = self.full_path(base);
        let mut stack = vec![(dir.first..dir.end, path.len())];
        while let Some((children, prefix_len)) = stack.last_mut() {
            let Some(id) = children.next() else {
                stack.pop();
                continue;
            };
            path.truncate(*prefix_len);
            if !path.ends_with(MAIN_SEPARATOR) {
                path.push(MAIN_SEPARATOR);
            }
            path.push_str(self.name(id));
            result.insert(PathBuf::from(&path), id);
            let child = &self.entries[id as usize];
            if child.kind >= FOLDER {
                let dir = &self.dirs[(child.kind - FOLDER) as usize];
                stack.push((dir.first..dir.end, path.len()));
            }
        }
        result
    }

    pub fn matches_file(&self, id: u32, metadata: &fs::Metadata) -> bool {
        let Some(entry) = self.entries.get(id as usize) else {
            return false;
        };
        #[cfg(windows)]
        if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return false;
        }
        #[cfg(unix)]
        if metadata.dev() != self.device || metadata.is_symlink() {
            return false;
        }
        if entry.kind >= FOLDER {
            return metadata.is_dir();
        }
        metadata.is_file()
            && entry.size == metadata.len()
            && modified_seconds(metadata) == entry.modified
    }

    pub fn branches(&self, parent: u32, limit: usize) -> Vec<(u32, String, u64, bool)> {
        let Some(entry) = self
            .entries
            .get(parent as usize)
            .filter(|e| e.kind >= FOLDER)
        else {
            return Vec::new();
        };
        let dir = &self.dirs[(entry.kind - FOLDER) as usize];
        let ids = self.ordered((dir.first..dir.end).collect(), 0, limit);
        ids.into_iter()
            .map(|id| {
                let e = &self.entries[id as usize];
                (id, self.name(id).to_owned(), e.size, e.kind >= FOLDER)
            })
            .collect()
    }

    pub fn list(&self, parent: u32, offset: usize, limit: usize) -> Value {
        let Some(entry) = self
            .entries
            .get(parent as usize)
            .filter(|e| e.kind >= FOLDER)
        else {
            return json!({"total": 0, "items": [], "ancestors": []});
        };
        let dir = &self.dirs[(entry.kind - FOLDER) as usize];
        let mut result = self.page((dir.first..dir.end).collect(), offset, limit, 0);
        let ancestors: Vec<_> = self.ancestors(parent).into_iter().map(|id| {
            json!({"id": id, "name": self.name(id), "size": self.entries[id as usize].size})
        }).collect();
        result["ancestors"] = Value::Array(ancestors);
        result
    }

    pub fn search(&self, query: &str, mode: &str, offset: usize, limit: usize) -> Value {
        let required = match mode {
            "clean" => CLEAN,
            "large" => LARGE,
            "old" => OLD,
            "all" => 0,
            other => match classify::type_flag(other) {
                Some(flag) => flag,
                None => return json!({"total": 0, "items": []}),
            },
        };
        #[cfg(windows)]
        let query = query.replace('/', "\\");
        let query = query.trim().to_lowercase();
        let (prefix, leaf) = query.split_at(query.rfind(MAIN_SEPARATOR).map_or(0, |i| i + 1));
        let finder = Finder::new(leaf.as_bytes());
        let mask = signature(leaf);
        let mut matches = Vec::new();
        let mut folded = String::new();
        // Full path queries only need to examine each directory prefix once,
        // even in large flat folders. Plain queries only touch file names.
        let mut previous_parent = u32::MAX;
        let mut parent_matches = false;
        let mut prefix_matches = false;
        for (i, entry) in self.entries.iter().enumerate().skip(1) {
            if required != 0 && (entry.kind >= FOLDER || entry.kind & required == 0) {
                continue;
            }
            if !prefix.is_empty() && entry.parent != previous_parent {
                previous_parent = entry.parent;
                let mut parent = self.full_path(entry.parent).to_lowercase();
                if !parent.ends_with(MAIN_SEPARATOR) {
                    parent.push(MAIN_SEPARATOR);
                }
                parent_matches = parent.contains(&query);
                prefix_matches = parent.ends_with(prefix);
            }
            if !query.is_empty() && !parent_matches {
                if (!prefix.is_empty() && !prefix_matches) || entry.signature & mask != mask {
                    continue;
                }
                let name = self.name(i as u32);
                if name.is_ascii() {
                    folded.clear();
                    folded.push_str(name);
                    folded.make_ascii_lowercase();
                } else {
                    folded = name.to_lowercase();
                }
                let matched = if prefix.is_empty() {
                    finder.find(folded.as_bytes()).is_some()
                } else {
                    folded.starts_with(leaf)
                };
                if !matched {
                    continue;
                }
            }
            matches.push(i as u32);
        }
        self.page(matches, offset, limit, required)
    }

    fn ordered(&self, mut ids: Vec<u32>, offset: usize, limit: usize) -> Vec<u32> {
        let total = ids.len();
        let start = offset.min(total);
        let end = start.saturating_add(limit).min(total);
        let order = |&a: &u32, &b: &u32| {
            self.entries[b as usize]
                .size
                .cmp(&self.entries[a as usize].size)
                .then_with(|| a.cmp(&b))
        };
        // Linear partition, then only sort the visible page.
        if end < total {
            ids.select_nth_unstable_by(end, order);
        }
        if start > 0 && start < end {
            ids[..end].select_nth_unstable_by(start, order);
        }
        ids.truncate(end);
        ids.drain(..start);
        ids.sort_unstable_by(order);
        ids
    }

    fn page(&self, ids: Vec<u32>, offset: usize, limit: usize, mode: u32) -> Value {
        let total = ids.len();
        let items: Vec<_> = self
            .ordered(ids, offset, limit)
            .into_iter()
            .map(|id| {
                let e = &self.entries[id as usize];
                let dir = e.kind >= FOLDER;
                let files = if dir {
                    self.dirs[(e.kind - FOLDER) as usize].files
                } else {
                    1
                };
                let mut item = json!({
                    "id": id, "name": self.name(id), "size": e.size, "dir": dir, "files": files,
                    "modified": e.modified, "path": self.full_path(id),
                });
                let reason = match mode {
                    LARGE => "large",
                    OLD => "old",
                    CLEAN if e.kind & CACHE != 0 => "cache",
                    CLEAN if e.kind & TEMP != 0 => "temp",
                    _ => return item,
                };
                item["reason"] = Value::from(reason);
                item
            })
            .collect();
        json!({"total": total, "items": items})
    }

    fn aggregate(&mut self, progress: Option<&Progress>) -> Result<(), String> {
        // Parent IDs always precede their children, independent of worker order.
        for i in (1..self.entries.len()).rev() {
            if i % 16384 == 0 && progress.is_some_and(|p| p.cancel.load(Relaxed)) {
                return Err(cancelled().into());
            }
            let e = self.entries[i];
            let (files, skipped) = if e.kind >= FOLDER {
                let child = &self.dirs[(e.kind - FOLDER) as usize];
                (child.files, u64::from(child.skipped) + child.nested_skipped)
            } else {
                (1, 0)
            };
            let parent = &mut self.entries[e.parent as usize];
            parent.size = parent.size.saturating_add(e.size);
            let dir = &mut self.dirs[(parent.kind - FOLDER) as usize];
            dir.first = i as u32;
            dir.end = dir.end.max(i as u32 + 1);
            dir.files += files;
            dir.nested_skipped += skipped;
        }
        Ok(())
    }
}

// A cheap negative filter for name searches. Collisions only cause an extra
// substring comparison, never a false result.
fn signature(name: &str) -> u64 {
    if name.is_ascii() {
        name.bytes()
            .fold(0, |bits, c| bits | (1 << (c.to_ascii_lowercase() & 63)))
    } else {
        name.to_lowercase()
            .bytes()
            .fold(0, |bits, c| bits | (1 << (c & 63)))
    }
}

fn cancelled() -> &'static str {
    tr!("Сканирование отменено", "Scan canceled")
}
fn too_large() -> &'static str {
    tr!(
        "Индекс слишком велик. Выберите папку меньшего размера.",
        "The index is too large. Select a smaller folder."
    )
}

#[derive(Default)]
struct State {
    index: Index,
    pending: VecDeque<u32>,
    active: usize,
    error: Option<String>,
}

impl State {
    fn commit(&mut self, id: u32, batch: &mut Batch) -> Result<(), String> {
        let index = &mut self.index;
        if index.names.len() + batch.names.len() > u32::MAX as usize
            || index.entries.len() + batch.entries.len() >= FOLDER as usize
        {
            return Err(too_large().into());
        }
        let first = index.entries.len() as u32;
        let dir = &mut index.dirs[(index.entries[id as usize].kind - FOLDER) as usize];
        dir.skipped = batch.summary.skipped.min(u32::MAX as u64) as u32;
        for (i, entry) in batch.entries.iter_mut().enumerate() {
            entry.parent = id;
            entry.name_start += index.names.len() as u32;
            if entry.kind == FOLDER {
                self.pending.push_back(first + i as u32);
                entry.kind += index.dirs.len() as u32;
                index.dirs.push(Directory::default());
            }
        }
        index.entries.append(&mut batch.entries);
        index.names.push_str(&batch.names);
        batch.names.clear();
        index.summary.merge(&batch.summary);
        batch.summary = Summary::default();
        Ok(())
    }
}

pub fn scan(root: &Path, progress: &Progress) -> Result<Index, String> {
    if progress.cancel.load(Relaxed) {
        return Err(cancelled().into());
    }
    let root = path::absolute(root).map_err(|e| e.to_string())?;
    // Drop trailing separators before lstat so "link/" cannot follow a link.
    #[cfg(unix)]
    let root: PathBuf = root.components().collect();
    let meta = fs::symlink_metadata(&root).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(tr!(
            "Выберите обычную папку или диск без перенаправления.",
            "Choose a folder or drive that is not redirected."
        )
        .into());
    }
    #[cfg(unix)]
    let root = unix::root_path(&root, &meta)?;
    let names = root
        .to_str()
        .ok_or(tr!("Недопустимый путь.", "Invalid path."))?;
    #[cfg(windows)]
    let names = names.replace('/', "\\");
    let mut state = State::default();
    state.index.names = names.to_owned();
    #[cfg(unix)]
    {
        state.index.device = meta.dev();
    }
    state.index.entries.push(Entry {
        kind: FOLDER,
        modified: modified_seconds(&meta),
        ..Entry::default()
    });
    state.index.dirs.push(Directory::default());
    state.pending.push_back(0);
    let shared = Mutex::new(state);
    let wake = Condvar::new();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    #[cfg(windows)]
    let policy = Policy::new(now);
    #[cfg(unix)]
    let policy = Policy::new(now, meta.dev());
    let workers = thread::available_parallelism()
        .map_or(6, usize::from)
        .clamp(2, 12);
    let language = crate::i18n::Language::current();
    thread::scope(|scope| {
        let (shared_ref, wake_ref, policy_ref) = (&shared, &wake, &policy);
        for i in 1..workers {
            let breadth_first = i % 4 == 0;
            scope.spawn(move || {
                language.with(|| worker(shared_ref, wake_ref, progress, policy_ref, breadth_first))
            });
        }
        worker(&shared, &wake, progress, &policy, true);
    });
    let mut state = shared.into_inner().unwrap();
    if progress.cancel.load(Relaxed) {
        return Err(cancelled().into());
    }
    if let Some(error) = state.error {
        return Err(error);
    }
    state.index.aggregate(Some(progress))?;
    Ok(state.index)
}

fn worker(
    shared: &Mutex<State>,
    wake: &Condvar,
    progress: &Progress,
    policy: &Policy,
    breadth_first: bool,
) {
    let mut batch = Batch::default();
    let mut state = shared.lock().unwrap();
    loop {
        if state.error.is_some() || progress.cancel.load(Relaxed) {
            wake.notify_all();
            return;
        }
        // Mix breadth-first discovery for early previews with depth-first
        // traversal for locality and a smaller queue of unfinished work.
        let next = if breadth_first {
            state.pending.pop_front()
        } else {
            state.pending.pop_back()
        };
        let Some(id) = next else {
            if state.active == 0 {
                wake.notify_all();
                return;
            }
            state = wake.wait(state).unwrap();
            continue;
        };
        let path = state.index.full_path(id);
        state.active += 1;
        drop(state);
        // All filesystem I/O, name decoding and analysis are outside the lock.
        batch.prepare();
        let result = batch.read(&path, policy, progress);
        if result.is_err() {
            batch.summary.skipped += 1;
        }
        batch.summary.report(progress);
        state = shared.lock().unwrap();
        state.active -= 1;
        if id != 0 && batch.summary.bytes() != 0 {
            let mut first = id;
            while state.index.entries[first as usize].parent != 0 {
                first = state.index.entries[first as usize].parent;
            }
            progress.record(first, state.index.name(first), batch.summary.bytes());
        } else if id == 0 {
            progress.record(0, "", batch.summary.bytes());
        }
        if let (0, Err(e)) = (id, result) {
            state.error = Some(tr_format!(
                "Не удалось прочитать {path} — {e}",
                "Could not read {path} — {e}"
            ));
            continue;
        }
        let added = batch.summary.dirs;
        if let Err(e) = state.commit(id, &mut batch) {
            state.error = Some(e);
        } else if added > 1 {
            wake.notify_all();
        } else if added == 1 {
            wake.notify_one();
        }
    }
}

#[cfg(windows)]
struct FindHandle(HANDLE);

#[cfg(windows)]
impl Drop for FindHandle {
    fn drop(&mut self) {
        // SAFETY: this wrapper is created once for each successful FindFirst.
        unsafe {
            FindClose(self.0);
        }
    }
}

#[derive(Default)]
struct Batch {
    entries: Vec<Entry>,
    names: String,
    summary: Summary,
    #[cfg(windows)]
    pattern: Vec<u16>,
}

impl Batch {
    fn prepare(&mut self) {
        // Avoid retaining a large per-worker buffer after a very wide directory.
        if self.entries.capacity() > 32768 || self.names.capacity() > 2 * 1024 * 1024 {
            self.entries = Vec::new();
            self.names = String::new();
        }
    }

    #[cfg(windows)]
    fn read(&mut self, path: &str, policy: &Policy, progress: &Progress) -> io::Result<()> {
        self.pattern.clear();
        let (prefix, path_part) = if path.starts_with(r"\\?\") {
            ("", path)
        } else if let Some(unc) = path.strip_prefix(r"\\") {
            (r"\\?\UNC\", unc)
        } else {
            (r"\\?\", path)
        };
        self.pattern
            .extend(prefix.encode_utf16().chain(path_part.encode_utf16()));
        if !path.ends_with('\\') {
            self.pattern.push(b'\\' as u16);
        }
        self.pattern.extend([b'*' as u16, 0]);
        let mut data = WIN32_FIND_DATAW::default();
        // SAFETY: pattern is NUL-terminated, and the output buffer is a live
        // WIN32_FIND_DATAW as required for FindExInfoBasic.
        let handle = unsafe {
            FindFirstFileExW(
                self.pattern.as_ptr(),
                FindExInfoBasic,
                (&mut data as *mut WIN32_FIND_DATAW).cast(),
                FindExSearchNameMatch,
                std::ptr::null(),
                FIND_FIRST_EX_LARGE_FETCH,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_FILE_NOT_FOUND as i32) {
                Ok(())
            } else {
                Err(error)
            };
        }
        let handle = FindHandle(handle);
        let folder = policy.folder(path);
        while !progress.cancel.load(Relaxed) {
            let attrs = data.dwFileAttributes;
            let name =
                &data.cFileName[..data.cFileName.iter().position(|&c| c == 0).unwrap_or(260)];
            if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                self.summary.skipped += 1;
            } else if name != [46] && name != [46, 46] {
                let start = self.names.len();
                // Skip unrepresentable or ambiguous Windows paths. Lossy
                // replacement could otherwise address a different real file.
                if !append_name(&mut self.names, name) {
                    self.names.truncate(start);
                    self.summary.skipped += 1;
                } else {
                    let name = &self.names[start..];
                    let time = data.ftLastWriteTime;
                    let ticks = (time.dwHighDateTime as u64) << 32 | time.dwLowDateTime as u64;
                    let modified = seconds(ticks);
                    let mut e = Entry {
                        name_start: start as u32,
                        signature: signature(name),
                        modified,
                        ..Entry::default()
                    };
                    if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
                        e.kind = FOLDER;
                        self.summary.dirs += 1;
                    } else {
                        e.size = (data.nFileSizeHigh as u64) << 32 | data.nFileSizeLow as u64;
                        e.kind = self.summary.record(name, &e, attrs, folder, policy);
                    }
                    self.entries.push(e);
                    if self.entries.len().is_multiple_of(4096) {
                        self.summary.report(progress);
                    }
                }
            }
            // SAFETY: handle and output buffer are live for this enumeration.
            if unsafe { FindNextFileW(handle.0, &mut data) } == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_NO_MORE_FILES as i32) {
                    return Err(error);
                }
                break;
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn modified_seconds(metadata: &fs::Metadata) -> u32 {
    seconds(metadata.last_write_time())
}

#[cfg(unix)]
fn modified_seconds(metadata: &fs::Metadata) -> u32 {
    metadata.mtime().clamp(0, i64::from(u32::MAX)) as u32
}

#[cfg(windows)]
fn seconds(ticks: u64) -> u32 {
    (ticks / 10_000_000)
        .saturating_sub(11_644_473_600)
        .min(u32::MAX as u64) as u32
}

#[cfg(windows)]
fn append_name(out: &mut String, wide: &[u16]) -> bool {
    if wide.is_empty() || matches!(wide.last(), Some(32 | 46)) {
        return false;
    }
    for ch in char::decode_utf16(wide.iter().copied()) {
        let Ok(ch) = ch else { return false };
        out.push(ch);
    }
    true
}

#[cfg(test)]
mod tests;
