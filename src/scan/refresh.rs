use super::{too_large, Directory, Index, Path, Summary, FOLDER};

const REMOVED: u32 = u32::MAX;

impl Index {
    /// Resolve a saved breadcrumb without probing the filesystem. IDs can
    /// change after either operation below.
    pub fn find_directory(&self, path: &Path) -> Option<u32> {
        self.entries.first()?;
        let relative = path.strip_prefix(Path::new(self.name(0))).ok()?;
        let mut id = 0;
        for component in relative.iter() {
            let name = component.to_str()?;
            let parent = &self.entries[id as usize];
            let dir = &self.dirs[(parent.kind - FOLDER) as usize];
            id = (dir.first..dir.end).find(|&child| {
                self.entries[child as usize].kind >= FOLDER && self.name(child) == name
            })?;
        }
        Some(id)
    }

    pub fn replace_subtree(&mut self, id: u32, fresh: Index) -> Result<(), String> {
        let valid = self
            .entries
            .get(id as usize)
            .is_some_and(|e| e.kind >= FOLDER)
            && fresh.path(0) == self.path(id);
        if !valid {
            return Err(tr!(
                "Папка не соответствует результатам анализа.",
                "The folder no longer matches the scan results."
            )
            .into());
        }
        if id == 0 {
            *self = fresh;
            return Ok(());
        }
        if self.device != fresh.device {
            return Err(tr!(
                "Папка теперь находится на другом томе.",
                "The folder is now on a different volume."
            )
            .into());
        }
        self.compact(&[], Some((id, fresh)))
    }

    /// Only call after confirming the selected entries have disappeared.
    pub fn remove_subtrees(&mut self, ids: &[u32]) -> Result<(), String> {
        if ids.is_empty() {
            return Ok(());
        }
        if ids
            .iter()
            .any(|&id| id == 0 || id as usize >= self.entries.len())
        {
            return Err(tr!("Недопустимый объект анализа.", "Invalid scan item.").into());
        }
        self.compact(ids, None)
    }

    // Keep sibling groups contiguous, with every parent preceding its children.
    // Reuse the two largest allocations (nodes and UTF-8 bytes) instead of
    // cloning the full drive index. Only the replacement subtree was re-read.
    fn compact(
        &mut self,
        removed: &[u32],
        replacement: Option<(u32, Index)>,
    ) -> Result<(), String> {
        let target = replacement.as_ref().map_or(REMOVED, |(id, _)| *id);
        let mut remap = vec![0u32; self.entries.len()];
        for &id in removed {
            remap[id as usize] = REMOVED;
        }
        let mut kept = 1u32;
        let mut retained_bytes = self.names.len();
        for (i, entry) in self.entries.iter().enumerate().skip(1) {
            if remap[i] == REMOVED
                || entry.parent == target
                || remap[entry.parent as usize] == REMOVED
            {
                remap[i] = REMOVED;
                retained_bytes -= self.name(i as u32).len();
            } else {
                remap[i] = kept;
                kept += 1;
            }
        }
        // All fallible validation precedes mutation, including capacity limits.
        if let Some((_, fresh)) = &replacement {
            let incoming_bytes = fresh.names.len() - fresh.name(0).len();
            if retained_bytes + incoming_bytes > u32::MAX as usize
                || kept as usize + fresh.entries.len() > FOLDER as usize
            {
                return Err(too_large().into());
            }
        }

        let mut names = std::mem::take(&mut self.names).into_bytes();
        let mut cursor = 0;
        let mut summary = Summary::default();
        let mut dirs = Vec::with_capacity(self.dirs.len());
        for (i, &new_id) in remap.iter().enumerate() {
            if new_id == REMOVED {
                continue;
            }
            let mut entry = self.entries[i];
            let start = entry.name_start as usize;
            let end = self
                .entries
                .get(i + 1)
                .map_or(names.len(), |e| e.name_start as usize);
            if start != cursor {
                names.copy_within(start..end, cursor);
            }
            entry.name_start = cursor as u32;
            cursor += end - start;
            entry.parent = remap[entry.parent as usize];
            if entry.kind >= FOLDER {
                let mut skipped = self.dirs[(entry.kind - FOLDER) as usize].skipped;
                if i as u32 == target {
                    let fresh = &replacement.as_ref().unwrap().1;
                    skipped = fresh.dirs[0].skipped;
                    entry.modified = fresh.entries[0].modified;
                    entry.file_id = fresh.entries[0].file_id;
                } else {
                    summary.skipped += u64::from(skipped);
                }
                summary.dirs += u64::from(i != 0);
                entry.size = 0;
                entry.kind = FOLDER + dirs.len() as u32;
                dirs.push(Directory {
                    skipped,
                    ..Directory::default()
                });
            } else {
                summary.include_indexed(&entry);
            }
            self.entries[new_id as usize] = entry;
        }
        self.entries.truncate(kept as usize);
        names.truncate(cursor);
        if let Some((id, fresh)) = replacement {
            // The refreshed root already exists; append descendants only.
            let root_len = fresh.name(0).len();
            names.extend_from_slice(&fresh.names.as_bytes()[root_len..]);
            let dir_base = dirs.len() as u32 - 1;
            dirs.extend(fresh.dirs.into_iter().skip(1).map(|d| Directory {
                skipped: d.skipped,
                ..Directory::default()
            }));
            self.entries
                .extend(fresh.entries.into_iter().skip(1).map(|mut e| {
                    e.parent = if e.parent == 0 {
                        remap[id as usize]
                    } else {
                        e.parent + kept - 1
                    };
                    e.name_start = (cursor + e.name_start as usize - root_len) as u32;
                    if e.kind >= FOLDER {
                        e.kind += dir_base;
                        e.size = 0;
                    }
                    e
                }));
            summary.merge(&fresh.summary);
        }
        // All ranges above are entire names from valid UTF-8 strings.
        self.names = String::from_utf8(names).expect("invalid name range in index");
        self.dirs = dirs;
        self.summary = summary;
        self.aggregate(None)
    }
}
