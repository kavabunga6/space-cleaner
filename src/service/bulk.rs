//! Execute the exact file IDs from a confirmed cleanup selection. Folder rows
//! are filters only: this path cannot schedule deletion of a directory.
use super::{number, Response, Service};
use crate::{permanent, recycle, scan};
use serde_json::{json, Value};
use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Instant,
};

const DELETE_BATCH: usize = 64;
const TRASH_BATCH: usize = 8;

#[derive(Default)]
struct Report {
    removed: usize,
    errors: Vec<String>,
    absent: Vec<u32>,
}

impl Report {
    fn issue(&mut self, message: impl FnOnce() -> String) {
        if self.errors.len() < 3 {
            self.errors.push(message());
        }
    }

    fn verify(&mut self, id: u32, path: &Path, result: Result<(), String>) {
        // Disappearance alone is not proof of success. Another process can
        // remove an item between the scan, preflight and native operation.
        let successful = result.is_ok();
        if let Err(e) = result {
            self.issue(|| format!("{} — {e}", path.display()));
        }
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.absent.push(id);
                self.removed += usize::from(successful);
            }
            Err(e) if successful => self.issue(|| {
                tr_format!(
                    "Не удалось проверить результат для «{}» — {e}",
                    "Could not verify the result for “{}” — {e}",
                    path.display()
                )
            }),
            Ok(_) if successful => self.issue(|| {
                tr_format!(
                    "Путь всё ещё существует. Обновите папку — {}",
                    "The path still exists. Refresh the folder — {}",
                    path.display()
                )
            }),
            _ => {}
        }
    }
}

#[derive(Default)]
struct Batch {
    ids: Vec<u32>,
    files: Vec<(PathBuf, fs::Metadata)>,
    #[cfg(windows)]
    identities: Vec<scan::windows::Identity>,
}

impl Batch {
    fn collect(
        index: &scan::Index,
        ids: &[u32],
        protection: &recycle::Protection,
        report: &mut Report,
    ) -> Self {
        let mut batch = Self::default();
        for &id in ids {
            let path = index.path(id).expect("preflight verified every file ID");
            // In particular, never open an ambiguous Win32 device name.
            if path.to_str().is_none_or(|name| protection.blocked(name)) {
                report.issue(|| {
                    tr_format!(
                        "Объект защищён от очистки — {}",
                        "This item is protected from cleanup — {}",
                        path.display()
                    )
                });
                continue;
            }
            let meta = match fs::symlink_metadata(&path) {
                Ok(m) if m.is_file() && index.matches_file(id, &m) => m,
                Ok(_) => {
                    report.issue(|| {
                        tr_format!("Объект изменился — {}", "Item changed — {}", path.display())
                    });
                    continue;
                }
                Err(e) => {
                    if e.kind() == io::ErrorKind::NotFound {
                        report.absent.push(id);
                    }
                    report.issue(|| format!("{} — {e}", path.display()));
                    continue;
                }
            };
            batch.ids.push(id);
            batch.files.push((path, meta));
            #[cfg(windows)]
            batch.identities.push(index.identity(id));
        }
        batch
    }

    fn run(self, service: &Service, permanent: bool, report: &mut Report) {
        if self.files.is_empty() {
            return;
        }
        if permanent {
            for (i, (path, meta)) in self.files.iter().enumerate() {
                let result = permanent::prepare(
                    path,
                    meta,
                    meta.len(),
                    1,
                    |_, _| false,
                    #[cfg(windows)]
                    |p| (p == path).then_some(self.identities[i]),
                )
                .and_then(|plan| permanent::delete(&[plan], &service.done));
                report.verify(self.ids[i], path, result);
            }
            return;
        }

        // Reuse a single Shell apartment for this batch and preserve individual
        // outcomes. There is deliberately no permanent fallback for Trash.
        match recycle::recycle_batch(
            &self.files,
            service.hwnd,
            &service.done,
            #[cfg(windows)]
            &self.identities,
        ) {
            Ok(results) => {
                for ((id, (path, _)), result) in self.ids.into_iter().zip(self.files).zip(results) {
                    report.verify(id, &path, result);
                }
            }
            Err(e) => report.issue(|| e),
        }
    }
}

impl Service {
    /// Caller holds the operation guard and has consumed the reviewed selection.
    pub(super) fn remove_bulk(
        &self,
        args: &Value,
        permanent: bool,
        ids: Vec<u32>,
        cancel: &AtomicBool,
    ) -> Response {
        self.run_bulk(args, permanent, ids, || cancel.load(Relaxed))
    }

    fn run_bulk(
        &self,
        args: &Value,
        permanent: bool,
        mut ids: Vec<u32>,
        stopped: impl Fn() -> bool,
    ) -> Response {
        self.done.store(0, Relaxed);
        if ids.is_empty() {
            return Err(tr!("Нет выбранных объектов.", "No items selected.").into());
        }
        let current = {
            let state = self.state.read().unwrap();
            let index = self.index(&state, args)?;
            // The snapshot is in descending size order with ID as tie-breaker.
            // Check uniqueness and type without a second full-sized hash table.
            let mut last = None;
            for &id in &ids {
                let size = index
                    .file_size(id)
                    .ok_or(tr!("Выберите только файлы.", "Select files only."))?;
                let key = (Reverse(size), id);
                if last.is_some_and(|prev| prev >= key) {
                    return Err(tr!(
                        "Выбор изменился. Выберите файлы заново.",
                        "The selection changed. Select the files again."
                    )
                    .into());
                }
                last = Some(key);
            }
            index
                .path(number(&args["current"])?)
                .ok_or(tr!("Неизвестная папка.", "Unknown folder."))?
        };
        let mut report = Report::default();
        let mut processed = 0;
        let mut absent = 0;
        let protection = recycle::Protection::new();
        let batch_size = if permanent { DELETE_BATCH } else { TRASH_BATCH };
        while processed < ids.len() && !stopped() {
            let end = (processed + batch_size).min(ids.len());
            let batch = {
                let state = self.state.read().unwrap();
                Batch::collect(
                    self.index(&state, args)?,
                    &ids[processed..end],
                    &protection,
                    &mut report,
                )
            };
            batch.run(self, permanent, &mut report);
            processed = end;
            // Reuse the consumed prefix of the queue for confirmed absences.
            // No second allocation proportional to the selection is needed.
            let next = absent + report.absent.len();
            debug_assert!(next <= processed);
            ids[absent..next].copy_from_slice(&report.absent);
            absent = next;
            report.absent.clear();
            // Count also preflight failures that never reached the native API.
            self.done.store(processed as u64, Relaxed);
        }

        // Compact once even after cancellation. Compacting inside the loop
        // would invalidate IDs that are still awaiting their turn.
        let start = Instant::now();
        let mut state = self.state.write().unwrap();
        self.index(&state, args)?;
        state
            .index
            .as_mut()
            .unwrap()
            .remove_subtrees(&ids[..absent])?;
        let mut result = state.publish(&current, start);
        result["remaining"] = json!(ids.len() - absent);
        result["processed"] = json!(processed);
        result["removed"] = json!(report.removed);
        result["skipped"] = json!(processed - report.removed);
        result["cancelled"] = json!(processed < ids.len());
        result["error"] = json!(report.errors.join("\n"));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let dir = crate::test_temp_dir().join(format!(
                "space-cleaner-bulk-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn scan(&self) -> (Service, Value, Vec<u32>) {
            let service = Service::new(0, &self.0);
            service.state.write().unwrap().picked = Some(self.0.to_str().unwrap().into());
            let first = service.request("scan", &json!({"path": self.0})).unwrap();
            let state = service.state.read().unwrap();
            let index = state.index.as_ref().unwrap();
            let current = index.find_directory(&self.0.join("nested")).unwrap_or(0);
            let matches = index.search(".tmp", "all", 0, usize::MAX);
            let ids = matches["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|row| number(&row["id"]).unwrap())
                .collect();
            drop(state);
            (
                service,
                json!({"generation":first["generation"],"current":current}),
                ids,
            )
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn more_than_500_files_in_one_commit_keeps_folders_and_unselected_names() {
        let root = Fixture::new();
        let nested = root.0.join("nested");
        fs::create_dir(&nested).unwrap();
        let keep = nested.join("keep.txt");
        fs::write(&keep, b"keep").unwrap();
        for n in 0..513 {
            let parent = if n % 2 == 0 { &root.0 } else { &nested };
            fs::write(parent.join(format!("item-{n}.tmp")), [1; 3]).unwrap();
        }
        let (service, args, ids) = root.scan();
        assert_eq!(ids.len(), 513);
        let result = service
            .remove_bulk(&args, true, ids, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(result["error"], "");
        assert_eq!(result["processed"], 513);
        assert_eq!(result["removed"], 513);
        assert_eq!(result["skipped"], 0);
        assert_eq!(result["remaining"], 0);
        assert_eq!(result["cancelled"], false);
        assert_eq!(
            result["generation"],
            args["generation"].as_u64().unwrap() + 1
        );
        assert_eq!(result["stats"]["files"], 1);
        assert_eq!(result["stats"]["bytes"], 4);
        assert_eq!(service.done.load(Relaxed), 513);
        let current = number(&result["current"]).unwrap();
        assert_eq!(
            service
                .state
                .read()
                .unwrap()
                .index
                .as_ref()
                .unwrap()
                .path(current)
                .unwrap(),
            nested
        );
        assert_eq!(fs::read(keep).unwrap(), b"keep");
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&nested).unwrap().count(), 1);
    }

    #[test]
    fn cancellation_keeps_unstarted_batches_in_the_index() {
        let root = Fixture::new();
        for n in 0..DELETE_BATCH + 3 {
            fs::write(root.0.join(format!("{n}.tmp")), b"file").unwrap();
        }
        let (service, args, ids) = root.scan();
        let result = service
            .run_bulk(&args, true, ids.clone(), || service.done.load(Relaxed) > 0)
            .unwrap();
        assert_eq!(result["error"], "");
        assert_eq!(result["processed"], DELETE_BATCH);
        assert_eq!(result["removed"], DELETE_BATCH);
        assert_eq!(result["remaining"], 3);
        assert_eq!(result["skipped"], 0);
        assert_eq!(result["cancelled"], true);
        assert_eq!(result["stats"]["files"], 3);
        assert_eq!(result["stats"]["bytes"], 12);
        assert!(service
            .remove_bulk(&args, true, ids, &AtomicBool::new(false))
            .is_err());
        assert_eq!(fs::read_dir(&root.0).unwrap().count(), 3);
    }

    #[test]
    fn missing_and_replaced_files_are_skips_and_do_not_block_other_items() {
        let root = Fixture::new();
        let replaced = root.0.join("changed.tmp");
        let ok = root.0.join("ok.tmp");
        fs::write(&replaced, b"old").unwrap();
        let when = fs::metadata(&replaced).unwrap().modified().unwrap();
        fs::write(&ok, b"delete").unwrap();
        for n in 0..6 {
            fs::write(root.0.join(format!("{n}.tmp")), b"missing").unwrap();
        }
        let (service, args, ids) = root.scan();
        for n in 0..6 {
            fs::remove_file(root.0.join(format!("{n}.tmp"))).unwrap();
        }
        fs::rename(&replaced, root.0.join("old.txt")).unwrap();
        fs::write(&replaced, b"new").unwrap();
        fs::File::options()
            .write(true)
            .open(&replaced)
            .unwrap()
            .set_modified(when)
            .unwrap();
        let result = service
            .remove_bulk(&args, true, ids, &AtomicBool::new(false))
            .unwrap();
        assert_eq!(result["processed"], 8);
        assert_eq!(result["removed"], 1);
        assert_eq!(result["skipped"], 7);
        assert_eq!(result["remaining"], 1);
        assert_eq!(result["stats"]["files"], 1);
        assert_eq!(result["error"].as_str().unwrap().lines().count(), 3);
        assert_eq!(service.done.load(Relaxed), 8);
        assert_eq!(fs::read(replaced).unwrap(), b"new");
        assert!(!ok.exists());
    }

    #[test]
    fn reject_invalid_queues_and_cancel_before_any_native_operation() {
        let root = Fixture::new();
        let path = root.0.join("a.tmp");
        fs::write(&path, b"keep").unwrap();
        let (service, args, ids) = root.scan();
        for invalid in [
            vec![],
            vec![ids[0], 0],
            vec![ids[0], u32::MAX],
            vec![ids[0], ids[0]],
        ] {
            assert!(service
                .remove_bulk(&args, true, invalid, &AtomicBool::new(false))
                .is_err());
        }
        let result = service
            .remove_bulk(&args, false, ids, &AtomicBool::new(true))
            .unwrap();
        assert_eq!(result["processed"], 0);
        assert_eq!(result["remaining"], 1);
        assert_eq!(result["cancelled"], true);
        assert_eq!(fs::read(path).unwrap(), b"keep");
    }
}
