//! A cleanup view is tied to one immutable scan and one category/query.
//! The WebView only receives pages. Folder IDs are selectors, never deletion targets.
#[cfg(test)]
mod tests;
use super::{number, string, Response, Service};
use crate::scan::{CleanupSelection, Index};
use serde_json::{json, Value};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc,
    },
};

const PAGE: usize = 120;
const REVIEW: usize = 40;

fn stale() -> &'static str {
    tr!(
        "Выбор устарел. Выберите файлы заново.",
        "Selection expired. Select the files again."
    )
}

#[derive(Default)]
pub(super) struct Workspace {
    token: u64,
    cancel: Arc<AtomicBool>,
    view: Option<View>,
}

impl Workspace {
    pub(super) fn clear(&mut self) {
        self.cancel.store(true, Relaxed);
        self.view = None;
    }
}

#[derive(Default)]
struct Branch {
    children: Vec<u32>,
    bytes: u64,
    files: usize,
    available: usize,
    chosen: usize,
}

struct View {
    generation: u64,
    mode: String,
    matches: CleanupSelection,
    branches: HashMap<u32, Branch>,
    selected: HashSet<u32>,
    bytes: u64,
    revision: u64,
    reviewed: Option<Vec<u32>>,
}

impl View {
    fn new(
        index: &Index,
        generation: u64,
        mode: &str,
        query: &str,
        cancel: &AtomicBool,
    ) -> Result<Self, String> {
        let matches = index.cleanup_selection(query, mode, cancel)?;
        let mut branches = HashMap::from([(0, Branch::default())]);
        // Build only the ancestors of matching files. Walk each directory chain
        // once, including deep paths where recursion would risk overflowing.
        for (i, &file) in matches.ids.iter().enumerate() {
            if i.is_multiple_of(2048) && cancel.load(Relaxed) {
                return Err(stale().into());
            }
            let parent = index.parent_id(file).ok_or_else(stale)?;
            let mut id = parent;
            while !branches.contains_key(&id) {
                branches.insert(id, Branch::default());
                id = index.parent_id(id).ok_or_else(stale)?;
            }
            let branch = branches.get_mut(&parent).unwrap();
            branch.children.push(file);
            branch.bytes = branch
                .bytes
                .saturating_add(index.file_size(file).ok_or_else(stale)?);
            branch.files += 1;
            branch.available += usize::from(!matches.blocked.contains(&file));
        }
        let mut dirs: Vec<_> = branches.keys().copied().collect();
        // Index IDs always put parents before their descendants.
        dirs.sort_unstable();
        for &id in dirs.iter().skip(1).rev() {
            let child = &branches[&id];
            let (bytes, files, available) = (child.bytes, child.files, child.available);
            let parent = branches.get_mut(&index.parent_id(id).unwrap()).unwrap();
            parent.children.push(id);
            parent.bytes = parent.bytes.saturating_add(bytes);
            parent.files += files;
            parent.available += available;
        }
        for id in dirs {
            if cancel.load(Relaxed) {
                return Err(stale().into());
            }
            let mut children = std::mem::take(&mut branches.get_mut(&id).unwrap().children);
            children.sort_unstable_by_key(|&child| {
                let bytes = index
                    .file_size(child)
                    .unwrap_or_else(|| branches[&child].bytes);
                (Reverse(bytes), child)
            });
            branches.get_mut(&id).unwrap().children = children;
        }
        Ok(Self {
            generation,
            mode: mode.to_owned(),
            matches,
            branches,
            selected: HashSet::new(),
            bytes: 0,
            revision: 0,
            reviewed: None,
        })
    }

    fn summary(&self) -> Value {
        let root = &self.branches[&0];
        json!({"revision":self.revision,"count":self.selected.len(),"size":self.bytes,
               "total":self.matches.ids.len(),"bytes":self.matches.bytes,
               "available":root.available,"protected":self.matches.blocked.len()})
    }

    fn list(&self, index: &Index, args: &Value) -> Response {
        let ids = if args["parent"].is_null() {
            &self.matches.ids
        } else {
            &self
                .branches
                .get(&number(&args["parent"])?)
                .ok_or_else(stale)?
                .children
        };
        let offset = args["offset"].as_u64().unwrap_or_default() as usize;
        let mut page = index.cleanup_page(ids, offset, PAGE, &self.mode);
        for item in page["items"].as_array_mut().unwrap() {
            let id = number(&item["id"])?;
            let (available, chosen) = if let Some(dir) = self.branches.get(&id) {
                item["files"] = json!(dir.files);
                item["size"] = json!(dir.bytes);
                (dir.available, dir.chosen)
            } else {
                (
                    usize::from(!self.matches.blocked.contains(&id)),
                    usize::from(self.selected.contains(&id)),
                )
            };
            item["available"] = json!(available);
            item["chosen"] = json!(chosen);
            item["blocked"] = json!(available == 0);
        }
        page["summary"] = self.summary();
        Ok(page)
    }

    fn toggle_file(&mut self, index: &Index, id: u32, checked: bool) {
        let size = index.file_size(id).unwrap();
        if checked {
            if self.selected.insert(id) {
                self.bytes = self.bytes.saturating_add(size);
            }
        } else if self.selected.remove(&id) {
            self.bytes = self.bytes.saturating_sub(size);
        }
    }

    fn select(&mut self, index: &Index, args: &Value) -> Response {
        let id = number(&args["id"])?;
        let checked = args["checked"].as_bool().ok_or_else(stale)?;
        let before = self.selected.len();
        if self.branches.contains_key(&id) {
            let mut stack = vec![id];
            while let Some(dir) = stack.pop() {
                let branch = self.branches.get_mut(&dir).unwrap();
                branch.chosen = if checked { branch.available } else { 0 };
                let children = std::mem::take(&mut branch.children);
                for &child in &children {
                    if index.file_size(child).is_none() {
                        stack.push(child);
                    } else if !self.matches.blocked.contains(&child) {
                        self.toggle_file(index, child, checked);
                    }
                }
                self.branches.get_mut(&dir).unwrap().children = children;
            }
        } else {
            let size = index.file_size(id).ok_or_else(stale)?;
            if self.matches.blocked.contains(&id)
                || self
                    .matches
                    .ids
                    .binary_search_by_key(&(Reverse(size), id), |&n| {
                        (Reverse(index.file_size(n).unwrap()), n)
                    })
                    .is_err()
            {
                return Err(stale().into());
            }
            self.toggle_file(index, id, checked);
        }
        let mut parents = vec![];
        let mut parent = index.parent_id(id);
        while let Some(p) = parent {
            let dir = self.branches.get_mut(&p).unwrap();
            dir.chosen = if checked {
                dir.chosen + (self.selected.len() - before)
            } else {
                dir.chosen - (before - self.selected.len())
            };
            parents.push(json!({"id":p,"chosen":dir.chosen}));
            parent = index.parent_id(p);
        }
        self.revision += 1;
        self.reviewed = None;
        Ok(json!({"summary":self.summary(),"parents":parents}))
    }

    fn review(&mut self, index: &Index, args: &Value) -> Response {
        if self.selected.is_empty() {
            return Err(stale().into());
        }
        let ids = self.reviewed.get_or_insert_with(|| {
            self.matches
                .ids
                .iter()
                .filter(|id| self.selected.contains(id))
                .copied()
                .collect()
        });
        let offset = (args["offset"].as_u64().unwrap_or_default() as usize).min(ids.len() - 1)
            / REVIEW
            * REVIEW;
        let mut page = index.cleanup_page(ids, offset, REVIEW, &self.mode);
        page["largest"] = json!(index.file_size(ids[0]));
        page["offset"] = json!(offset);
        page["summary"] = self.summary();
        Ok(page)
    }
}

impl Service {
    pub(super) fn cleanup_view(&self, cmd: &str, args: &Value) -> Response {
        let token = args["token"]
            .as_u64()
            .filter(|&n| n > 0)
            .ok_or_else(stale)?;
        // Stopping a job must not wait for a disk operation or an index write.
        if matches!(cmd, "cleanupStop" | "cleanupClose") {
            let mut workspace = self.selection.lock().unwrap();
            if token == workspace.token {
                if cmd == "cleanupStop" {
                    // Stop can arrive before the worker takes the reviewed IDs.
                    workspace.cancel.store(true, Relaxed);
                } else {
                    workspace.clear();
                }
            }
            return Ok(Value::Null);
        }
        let state = self.state.read().unwrap();
        let index = self.index(&state, args)?;
        if cmd == "cleanupOpen" {
            let mode = string(&args["mode"])?;
            let query = string(&args["query"])?;
            let cancel = {
                let mut workspace = self.selection.lock().unwrap();
                // Requests run on independent threads. A slow previous search
                // must never replace a newer query or its selection.
                if token <= workspace.token {
                    return Err(stale().into());
                }
                workspace.clear();
                workspace.token = token;
                workspace.cancel = Arc::default();
                Arc::clone(&workspace.cancel)
            };
            let view = View::new(index, state.generation, mode, query, &cancel)?;
            let page = view.list(index, args)?;
            let mut workspace = self.selection.lock().unwrap();
            if workspace.token != token || cancel.load(Relaxed) {
                return Err(stale().into());
            }
            workspace.view = Some(view);
            return Ok(page);
        }
        let mut workspace = self.selection.lock().unwrap();
        if workspace.token != token {
            return Err(stale().into());
        }
        let view = workspace.view.as_mut().ok_or_else(stale)?;
        if view.generation != state.generation || args["revision"] != view.revision {
            return Err(stale().into());
        }
        match cmd {
            "cleanupPage" => view.list(index, args),
            "cleanupSelect" => view.select(index, args),
            "cleanupReview" => view.review(index, args),
            _ => Err(stale().into()),
        }
    }

    pub(super) fn commit_selection(&self, cmd: &str, args: &Value) -> Response {
        let (ids, cancel) = {
            let state = self.state.read().unwrap();
            self.index(&state, args)?;
            let mut workspace = self.selection.lock().unwrap();
            let view = workspace.view.as_ref().ok_or_else(stale)?;
            if args["confirmed"] != cmd
                || args.get("ids").is_some()
                || args["revision"] != view.revision
                || view.generation != state.generation
                || args["count"] != view.selected.len()
                || args["mode"] != view.mode
                || args["token"] != workspace.token
            {
                return Err(stale().into());
            }
            let ids = workspace
                .view
                .as_mut()
                .unwrap()
                .reviewed
                .take()
                .ok_or_else(stale)?;
            // Consume the reviewed snapshot once. Do not retain the tree while
            // removing its files or while compacting the full drive index.
            workspace.view = None;
            (ids, Arc::clone(&workspace.cancel))
        };
        self.remove_bulk(args, cmd == "deleteFiles", ids, &cancel)
    }
}
