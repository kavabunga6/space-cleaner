//! Read names, timestamps and persistent file IDs in the same directory query.
//! Keep the fast path independent of the number of openable children.
use super::{
    append_name, classify::Folder, seconds, signature, Batch, Entry, Policy, Progress, Relaxed,
    FOLDER,
};
use std::{
    fs::{self, File, OpenOptions},
    io, mem,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::Path,
};
use windows_sys::Win32::{
    Foundation::{
        ERROR_CALL_NOT_IMPLEMENTED, ERROR_INVALID_FUNCTION, ERROR_INVALID_LEVEL,
        ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED, ERROR_NO_MORE_FILES,
    },
    Storage::FileSystem::{
        FileIdExtdDirectoryInfo, FileIdInfo, GetFileInformationByHandle,
        GetFileInformationByHandleEx, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
        FILE_ID_EXTD_DIR_INFO, FILE_ID_INFO, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES,
    },
};

pub(crate) type Identity = (u64, [u8; 16]);

pub(crate) fn identity(file: &File) -> io::Result<Identity> {
    let mut info = FILE_ID_INFO::default();
    let handle = file.as_raw_handle();
    // SAFETY: the file outlives both calls. The output buffers have the exact
    // layout and size requested by the Win32 information classes.
    unsafe {
        if GetFileInformationByHandleEx(
            handle,
            FileIdInfo,
            (&mut info as *mut FILE_ID_INFO).cast(),
            mem::size_of_val(&info) as u32,
        ) != 0
            && info.FileId.Identifier != [0; 16]
        {
            return Ok((info.VolumeSerialNumber, info.FileId.Identifier));
        }
        let mut legacy = BY_HANDLE_FILE_INFORMATION::default();
        if GetFileInformationByHandle(handle, &mut legacy) == 0 {
            return Err(io::Error::last_os_error());
        }
        let id = (u64::from(legacy.nFileIndexHigh) << 32) | u64::from(legacy.nFileIndexLow);
        if id == 0 {
            return Err(io::Error::from(io::ErrorKind::Unsupported));
        }
        Ok((
            legacy.dwVolumeSerialNumber as u64,
            u128::from(id).to_le_bytes(),
        ))
    }
}

pub(crate) fn open(path: &Path, access: u32) -> io::Result<File> {
    OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | access)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
}

pub(super) fn path_identity(path: &Path) -> io::Result<Identity> {
    identity(&open(path, 0)?)
}

fn unsupported(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::Unsupported
        || matches!(
            error.raw_os_error().map(|n| n as u32),
            Some(
                ERROR_INVALID_FUNCTION
                    | ERROR_NOT_SUPPORTED
                    | ERROR_INVALID_PARAMETER
                    | ERROR_CALL_NOT_IMPLEMENTED
                    | ERROR_INVALID_LEVEL
            )
        )
}

pub(super) fn root_identity(path: &Path) -> io::Result<Identity> {
    match path_identity(path) {
        Err(e) if unsupported(&e) => Ok((0, [0; 16])),
        result => result,
    }
}

impl Batch {
    pub(super) fn read(
        &mut self,
        path: &str,
        policy: &Policy,
        progress: &Progress,
        expected: Identity,
    ) -> io::Result<()> {
        let folder = policy.folder(path);
        let path = Path::new(path);
        let dir = open(path, FILE_LIST_DIRECTORY)?;
        let meta = dir.metadata()?;
        if !meta.is_dir()
            || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || (expected.1 != [0; 16] && identity(&dir)? != expected)
        {
            return Err(io::Error::other(tr!(
                "Папка изменилась. Обновите результаты.",
                "The folder changed. Refresh the results."
            )));
        }
        // A volume without stable IDs can still be analyzed. Propagate
        // read-only status down the entire unidentified branch.
        if expected.1 == [0; 16] {
            return self.read_legacy(path, folder, policy, progress, None);
        }
        // A reusable 64 KiB, DWORD-aligned buffer per worker.
        self.buffer.resize(8192, 0);
        let mut first = true;
        while !progress.cancel.load(Relaxed) {
            // SAFETY: the buffer stays allocated and uniquely borrowed for this call.
            let ok = unsafe {
                GetFileInformationByHandleEx(
                    dir.as_raw_handle(),
                    FileIdExtdDirectoryInfo,
                    self.buffer.as_mut_ptr().cast(),
                    mem::size_of_val(&*self.buffer) as u32,
                )
            };
            if ok == 0 {
                let err = io::Error::last_os_error();
                if err.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) {
                    break;
                }
                // Filesystems without extended directory IDs may still support
                // per-handle file indices. Never start over after a partial read.
                if first && unsupported(&err) {
                    return self.read_legacy(path, folder, policy, progress, Some(expected.0));
                }
                return Err(err);
            }
            first = false;
            let mut offset = 0;
            loop {
                let (data, name) = record(&self.buffer, offset)?;
                let attrs = data.FileAttributes;
                if name != [46] && name != [46, 46] {
                    let start = self.names.len();
                    if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0
                        || !append_name(&mut self.names, name)
                    {
                        self.names.truncate(start);
                        self.summary.skipped += 1;
                    } else {
                        let mut id = data.FileId.Identifier;
                        if id == [0; 16] {
                            let child = path.join(&self.names[start..]);
                            if let Ok((volume, actual)) = path_identity(&child) {
                                if volume == expected.0 {
                                    id = actual
                                }
                            }
                        }
                        self.add_windows(
                            start,
                            Entry {
                                file_id: id,
                                size: data.EndOfFile as u64,
                                modified: seconds(data.LastWriteTime as u64),
                                subsecond: (data.LastWriteTime as u64 % 10_000_000) as u32,
                                ..Entry::default()
                            },
                            attrs,
                            folder,
                            policy,
                            progress,
                        );
                    }
                }
                if data.NextEntryOffset == 0 {
                    break;
                }
                offset += data.NextEntryOffset as usize;
            }
        }
        Ok(())
    }

    fn read_legacy(
        &mut self,
        path: &Path,
        folder: Folder,
        policy: &Policy,
        progress: &Progress,
        device: Option<u64>,
    ) -> io::Result<()> {
        for child in fs::read_dir(path)? {
            if progress.cancel.load(Relaxed) {
                break;
            }
            let child = child?;
            let name = child.file_name();
            let Some(name) = name.to_str().filter(|n| !n.ends_with([' ', '.'])) else {
                self.summary.skipped += 1;
                continue;
            };
            let Ok(meta) = child.metadata() else {
                self.summary.skipped += 1;
                continue;
            };
            let attrs = meta.file_attributes();
            if attrs & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                self.summary.skipped += 1;
                continue;
            }
            let start = self.names.len();
            self.names.push_str(name);
            let id = device
                .and_then(|device| {
                    path_identity(&child.path())
                        .ok()
                        .filter(|(volume, _)| *volume == device)
                })
                .map(|(_, id)| id)
                .unwrap_or_default();
            self.add_windows(
                start,
                Entry {
                    file_id: id,
                    size: meta.len(),
                    modified: super::modified_seconds(&meta),
                    subsecond: super::modified_subsecond(&meta),
                    ..Entry::default()
                },
                attrs,
                folder,
                policy,
                progress,
            );
        }
        Ok(())
    }

    fn add_windows(
        &mut self,
        start: usize,
        mut entry: Entry,
        attrs: u32,
        folder: Folder,
        policy: &Policy,
        progress: &Progress,
    ) {
        let name = &self.names[start..];
        entry.name_start = start as u32;
        entry.signature = signature(name);
        if attrs & FILE_ATTRIBUTE_DIRECTORY != 0 {
            entry.kind = FOLDER;
            entry.size = 0;
            self.summary.dirs += 1;
        } else {
            entry.kind = self.summary.record(name, &entry, attrs, folder, policy);
        }
        self.entries.push(entry);
        if self.entries.len().is_multiple_of(4096) {
            self.summary.report(progress)
        }
    }
}

fn record(buffer: &[u64], offset: usize) -> io::Result<(FILE_ID_EXTD_DIR_INFO, &[u16])> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let remaining = mem::size_of_val(buffer)
        .checked_sub(offset)
        .ok_or_else(invalid)?;
    if remaining < mem::size_of::<FILE_ID_EXTD_DIR_INFO>() || !offset.is_multiple_of(8) {
        return Err(invalid());
    }
    // SAFETY: the initialized, aligned buffer contains at least one full POD
    // header. A variable-size name follows at FileName, not at sizeof(header).
    let ptr = unsafe { buffer.as_ptr().cast::<u8>().add(offset) };
    let data = unsafe { ptr.cast::<FILE_ID_EXTD_DIR_INFO>().read_unaligned() };
    let start = mem::offset_of!(FILE_ID_EXTD_DIR_INFO, FileName);
    let bytes = data.FileNameLength as usize;
    let next = data.NextEntryOffset as usize;
    if bytes == 0
        || !bytes.is_multiple_of(2)
        || bytes > remaining - start
        || (next != 0 && (next < start + bytes || next > remaining))
    {
        return Err(invalid());
    }
    // SAFETY: the checked name range fits in the same buffer, aligned to u16.
    let name = unsafe { std::slice::from_raw_parts(ptr.add(start).cast::<u16>(), bytes / 2) };
    Ok((data, name))
}
