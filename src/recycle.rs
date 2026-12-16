//! Windows Shell recycling, with a per-item veto on permanent deletion.
use crate::scan::windows::Identity;
use std::{
    env, fs,
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, OnceLock,
    },
};
use windows::{
    core::{implement, Ref, Result as WinResult, HRESULT, HSTRING, PCWSTR},
    Win32::{
        Foundation::{
            ERROR_FILENAME_EXCED_RANGE, ERROR_INVALID_NAME, ERROR_SHARING_VIOLATION, E_ABORT,
            E_ACCESSDENIED, E_INVALIDARG, HWND, MAX_PATH,
        },
        Storage::FileSystem::{GetDriveTypeW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM},
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
            },
            WindowsProgramming::DRIVE_FIXED,
        },
        UI::Shell::{
            FileOperation, IFileOperation, IFileOperationProgressSink,
            IFileOperationProgressSink_Impl, IShellItem, SHCreateItemFromParsingName,
            COPYENGINE_E_ACCESSDENIED_READONLY, COPYENGINE_E_ACCESS_DENIED_DEST,
            COPYENGINE_E_ACCESS_DENIED_SRC, COPYENGINE_E_CANCELLED, COPYENGINE_E_FILE_TOO_LARGE,
            COPYENGINE_E_NEWFILE_NAME_TOO_LONG, COPYENGINE_E_NEWFOLDER_NAME_TOO_LONG,
            COPYENGINE_E_PATH_NOT_FOUND_SRC, COPYENGINE_E_RECYCLE_BIN_NOT_FOUND,
            COPYENGINE_E_RECYCLE_FORCE_NUKE, COPYENGINE_E_RECYCLE_PATH_TOO_LONG,
            COPYENGINE_E_RECYCLE_SIZE_TOO_BIG, COPYENGINE_E_SHARING_VIOLATION_SRC,
            COPYENGINE_E_USER_CANCELLED, COPYENGINE_S_NOT_HANDLED, COPYENGINE_S_USER_IGNORED,
            FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FOF_NOERRORUI,
            FOF_NO_CONNECTED_ELEMENTS, FOF_SILENT, SIGDN_FILESYSPATH,
            TSF_DELETE_RECYCLE_IF_POSSIBLE,
        },
    },
};
use windows_sys::Win32::Storage::FileSystem::{
    GetLongPathNameW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

fn device_name(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end();
    // Avoid allocating an uppercase String for every component of every file.
    match stem.len() {
        3 => ["CON", "PRN", "AUX", "NUL"]
            .iter()
            .any(|name| stem.eq_ignore_ascii_case(name)),
        4 | 5 => stem.split_at_checked(3).is_some_and(|(prefix, n)| {
            (prefix.eq_ignore_ascii_case("COM") || prefix.eq_ignore_ascii_case("LPT"))
                && matches!(
                    n,
                    "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
        }),
        6 => stem.eq_ignore_ascii_case("CONIN$"),
        7 => stem.eq_ignore_ascii_case("CONOUT$"),
        _ => false,
    }
}

// Only absolute DOS paths from the index. Do not let the Shell normalize a name
// to a different object, resolve a device, open a UNC share or address an ADS.
// The replacement character can indicate a lossy UTF-16 conversion. Also
// exclude bidi overrides and isolates that may misrepresent a confirmation.
fn ordinary_path(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() > 3
        && b[0].is_ascii_alphabetic()
        && &b[1..3] == b":\\"
        && s[3..].split('\\').all(|part| {
            !part.is_empty()
                && !part.ends_with(['.', ' '])
                && !part.contains(['/', ':', '*', '?', '"', '<', '>', '|', '\u{fffd}'])
                && !part.chars().any(|c| {
                    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
                })
                && !device_name(part)
        })
}

/// A path-only snapshot shared by all files in one selection. Never cache
/// file attributes, drive types, volume IDs, canonical paths or handles here.
pub(crate) struct Protection {
    system: Vec<PathBuf>,
    shell: Vec<PathBuf>,
    profile: Option<PathBuf>,
}

impl Protection {
    pub(crate) fn new() -> Self {
        let location = |key| {
            env::var(key)
                .ok()
                .map(|value| PathBuf::from(value.to_lowercase()))
        };
        let mut system: Vec<_> = [
            "SystemRoot",
            "ProgramFiles",
            "ProgramFiles(x86)",
            "ProgramW6432",
            "ProgramData",
        ]
        .into_iter()
        .filter_map(location)
        .collect();
        system.sort_unstable();
        system.dedup();
        let profile = location("USERPROFILE");
        let mut shell: Vec<_> = ["APPDATA", "LOCALAPPDATA", "PUBLIC", "OneDrive"]
            .into_iter()
            .filter_map(location)
            .collect();
        if let Some(home) = &profile {
            shell.push(home.clone());
        }
        if let Ok(exe) = env::current_exe() {
            shell.push(PathBuf::from(exe.to_string_lossy().to_lowercase()));
        }
        Self {
            system,
            shell,
            profile,
        }
    }

    // Windows shell locations and the executable name are fixed at launch.
    fn process() -> &'static Self {
        static PROTECTION: OnceLock<Protection> = OnceLock::new();
        PROTECTION.get_or_init(Self::new)
    }

    pub(crate) fn blocked(&self, path: &str) -> bool {
        !ordinary_path(path) || self.protected(path)
    }

    fn protected(&self, s: &str) -> bool {
        let lower = s.to_lowercase();
        let path = Path::new(&lower);
        let mut parts = lower[3..].split('\\');
        match parts.next().unwrap_or_default() {
            "windows"
            | "windows.old"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "windowsapps"
            | "wpsystem"
            | "system volume information"
            | "$recycle.bin"
            | "recovery"
            | "boot"
            | "efi"
            | "config.msi"
            | "bootmgr"
            | "pagefile.sys"
            | "swapfile.sys"
            | "hiberfil.sys"
            | "$windows.~bt"
            | "$winreagent" => return true,
            "users" if parts.nth(1).is_none() => return true,
            _ => {}
        }

        // Include non-default locations. Protect the shell directories and their
        // ancestors while permitting individual files inside the directories.
        if self
            .system
            .iter()
            .any(|base| path.starts_with(base) || base.starts_with(path))
            || self.shell.iter().any(|base| base.starts_with(path))
        {
            return true;
        }
        if let Some(profile) = &self.profile {
            if let Ok(child) = path.strip_prefix(profile) {
                if matches!(
                    child.to_str(),
                    Some(
                        "desktop"
                            | "documents"
                            | "downloads"
                            | "pictures"
                            | "videos"
                            | "music"
                            | r"appdata\locallow"
                    )
                ) || child.starts_with(r"appdata\local\microsoft\windows")
                    || child.starts_with(r"appdata\roaming\microsoft\windows")
                {
                    return true;
                }
            }
        }
        let name = lower.rsplit('\\').next().unwrap_or_default();
        name.starts_with("ntuser.dat") || name.starts_with("usrclass.dat")
    }
}

// Validation against the live filesystem still runs for every action.
pub fn blocked(path: &str) -> bool {
    Protection::process().blocked(path)
}

pub fn validate(path: &Path) -> Result<(), String> {
    let s = path.to_str().filter(|s| ordinary_path(s)).ok_or(tr!(
        "Выберите файл или папку на локальном диске. Корни дисков и особые пути недоступны.",
        "Select a file or folder on a local drive. Drive roots and special paths are not supported."
    ))?;
    if Protection::process().protected(s) {
        return Err(tr_format!(
            "Объект защищён от очистки — {s}",
            "This item is protected from cleanup — {s}"
        ));
    }
    if unsafe { GetDriveTypeW(&HSTRING::from(&s[..3])) } != DRIVE_FIXED {
        return Err(tr!(
            "Для очистки нужен локальный несъёмный диск с корзиной.",
            "Cleanup requires a fixed local drive with a Recycle Bin."
        )
        .into());
    }

    let inaccessible = |e| {
        tr_format!(
            "Не удалось проверить «{s}». {e}",
            "Could not check “{s}”. {e}"
        )
    };
    let mut prefix = PathBuf::from(&s[..3]);
    for part in s[3..].split('\\') {
        prefix.push(part);
        let attr = fs::symlink_metadata(&prefix)
            .map_err(inaccessible)?
            .file_attributes();
        if attr & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err(tr_format!(
                "Путь проходит через ссылку или точку подключения — {}",
                "The path passes through a link or mount point — {}",
                prefix.display()
            ));
        }
        if prefix == path && attr & FILE_ATTRIBUTE_SYSTEM.0 != 0 {
            return Err(tr_format!(
                "Системный объект защищён от очистки — {s}",
                "This system item is protected from cleanup — {s}"
            ));
        }
    }
    // Reject short names (PROGRA~1), substituted drives and other aliases
    // that could otherwise bypass the directory protections above.
    let actual = fs::canonicalize(path).map_err(inaccessible)?;
    let real = actual.to_string_lossy();
    if !real
        .strip_prefix(r"\\?\")
        .unwrap_or(&real)
        .eq_ignore_ascii_case(s)
    {
        return Err(tr_format!(
            "Адрес объекта изменился. Повторите сканирование — {s}",
            "The item location changed. Scan again — {s}"
        ));
    }
    Ok(())
}

#[derive(Default)]
struct Outcome {
    failure: OnceLock<String>,
    approved: AtomicBool,
    destination: AtomicBool,
}

fn long_path_error() -> &'static str {
    tr!(
        "Проводник не может переместить объект в Корзину с таким длинным путём. Сократите имя или путь и обновите папку.",
        "File Explorer cannot recycle an item with a path this long. Shorten the name or path and refresh the folder."
    )
}

fn shell_reason(code: HRESULT) -> String {
    let message = match code {
        COPYENGINE_E_RECYCLE_SIZE_TOO_BIG | COPYENGINE_E_FILE_TOO_LARGE => {
            tr!(
                "Размер объекта превышает лимит Корзины.",
                "The item exceeds the Recycle Bin size limit."
            )
        }
        COPYENGINE_E_RECYCLE_FORCE_NUKE | COPYENGINE_E_RECYCLE_BIN_NOT_FOUND => {
            tr!(
                "Корзина недоступна на этом диске.",
                "The Recycle Bin is unavailable on this drive."
            )
        }
        COPYENGINE_E_RECYCLE_PATH_TOO_LONG
        | COPYENGINE_E_NEWFILE_NAME_TOO_LONG
        | COPYENGINE_E_NEWFOLDER_NAME_TOO_LONG => long_path_error(),
        e if e == HRESULT::from_win32(ERROR_FILENAME_EXCED_RANGE.0) => long_path_error(),
        COPYENGINE_E_SHARING_VIOLATION_SRC => tr!(
            "Файл занят. Закройте использующее его приложение.",
            "This file is in use. Close the app using it."
        ),
        COPYENGINE_E_ACCESS_DENIED_SRC
        | COPYENGINE_E_ACCESS_DENIED_DEST
        | COPYENGINE_E_ACCESSDENIED_READONLY
        | E_ACCESSDENIED => tr!(
            "Нет прав для перемещения.",
            "You do not have permission to move this item."
        ),
        COPYENGINE_E_PATH_NOT_FOUND_SRC => {
            tr!("Объект больше не существует.", "The item no longer exists.")
        }
        COPYENGINE_E_CANCELLED | COPYENGINE_E_USER_CANCELLED | E_ABORT => {
            tr!("Перемещение отменено.", "Move canceled.")
        }
        COPYENGINE_S_USER_IGNORED | COPYENGINE_S_NOT_HANDLED => {
            tr!("Windows пропустила объект.", "Windows skipped this item.")
        }
        _ => return format!("{} ({code:?})", code.message().trim()),
    };
    message.into()
}

impl Outcome {
    fn finish(
        &self,
        operation: WinResult<()>,
        aborted: WinResult<bool>,
        source: impl FnOnce() -> std::io::Result<fs::Metadata>,
    ) -> Result<(), String> {
        if let Some(reason) = self.failure.get() {
            return Err(reason.clone());
        }
        operation.map_err(|e| shell_reason(e.code()))?;
        if aborted.map_err(|e| shell_reason(e.code()))? || !self.approved.load(Ordering::Acquire) {
            return Err(tr!(
                "Windows прервала перемещение.",
                "Windows interrupted the move."
            )
            .into());
        }
        if self.destination.load(Ordering::Acquire) {
            return Ok(());
        }
        // The Shell can return S_OK without a destination IShellItem. Only
        // accept that result when the approved source really disappeared.
        match source() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(tr_format!(
                "Не удалось проверить результат. {e}",
                "Could not verify the result. {e}"
            )),
            Ok(_) => Err(tr!(
                "Объект остался на месте. Возможно, он используется.",
                "The item is still in place. It may be in use."
            )
            .into()),
        }
    }
}

#[implement(IFileOperationProgressSink)]
struct RecycleOnly {
    language: crate::i18n::Language,
    expected: PathBuf,
    confirmed: fs::Metadata,
    file_id: Identity,
    outcome: Arc<Outcome>,
}

type Item<'a> = Ref<'a, IShellItem>;

fn matches_path(candidate: &str, expected: &Path) -> bool {
    let Some(expected) = expected.to_str() else {
        return false;
    };
    let candidate = candidate.strip_prefix(r"\\?\").unwrap_or(candidate);
    if !ordinary_path(candidate)
        || !ordinary_path(expected)
        || !candidate[..1].eq_ignore_ascii_case(&expected[..1])
    {
        return false;
    }
    // Keep component case significant even on Windows. Directories with
    // case-sensitive lookup can contain different files named Foo and foo.
    let same = |name: &str| {
        name.get(..1)
            .is_some_and(|drive| drive.eq_ignore_ascii_case(&expected[..1]))
            && name.get(1..) == Some(&expected[1..])
    };
    if same(candidate) {
        return true;
    }
    // For long paths SIGDN_FILESYSPATH can return an 8.3 alias even when
    // IShellItem holds the full name. Expand only this Shell-provided name.
    // GetLongPathNameW preserves path components rather than resolving links.
    let input = HSTRING::from(format!(r"\\?\{candidate}"));
    let mut buffer = vec![0u16; expected.encode_utf16().count() + r"\\?\".len() + 1];
    // SAFETY: HSTRING provides a terminated string. The API receives the
    // output capacity in UTF-16 units, including space for the terminator.
    let n = unsafe { GetLongPathNameW(input.as_ptr(), buffer.as_mut_ptr(), buffer.len() as u32) }
        as usize;
    if n == 0 || n >= buffer.len() {
        return false;
    }
    String::from_utf16(&buffer[..n])
        .is_ok_and(|expanded| expanded.strip_prefix(r"\\?\").is_some_and(same))
}

fn shell_path_matches(item: &IShellItem, expected: &Path) -> bool {
    // GetDisplayName allocates with the COM task allocator.
    unsafe {
        let Ok(ptr) = item.GetDisplayName(SIGDN_FILESYSPATH) else {
            return false;
        };
        if ptr.is_null() {
            return false;
        }
        let s = ptr.to_string();
        CoTaskMemFree(Some(ptr.0.cast()));
        s.is_ok_and(|s| matches_path(&s, expected))
    }
}

fn unexpected_path(path: &Path) -> String {
    if path.as_os_str().encode_wide().count() >= MAX_PATH as usize {
        tr!(
            "Проводник не подтвердил полный путь. Обновите папку или сократите путь.",
            "File Explorer could not confirm the full path. Refresh the folder or shorten the path."
        )
        .into()
    } else {
        tr!(
            "Проводник вернул другой путь. Повторите сканирование.",
            "File Explorer returned a different path. Scan again."
        )
        .into()
    }
}

impl IFileOperationProgressSink_Impl for RecycleOnly_Impl {
    fn PreDeleteItem(&self, flags: u32, item: Item<'_>) -> WinResult<()> {
        // FOFX_RECYCLEONDELETE alone is not a guarantee. A per-volume size
        // limit or a disabled bin can make the Shell plan a direct delete.
        let failure = self.language.with(|| {
            if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0 {
                let reason = tr!(
                    "Корзина недоступна или объект превышает её лимит. Безвозвратное удаление не выполнялось.",
                    "The Recycle Bin is unavailable or the item exceeds its size limit. Nothing was permanently deleted."
                );
                Some(reason.to_owned())
            } else if !item
                .as_ref()
                .is_some_and(|i| shell_path_matches(i, &self.expected))
            {
                Some(unexpected_path(&self.expected))
            } else {
                open_confirmed(&self.expected, &self.confirmed, self.file_id).err()
            }
        });
        if let Some(reason) = failure {
            let _ = self.outcome.failure.set(reason);
            return Err(E_ABORT.into());
        }
        self.outcome.approved.store(true, Ordering::Release);
        Ok(())
    }

    fn PostDeleteItem(&self, _: u32, _: Item<'_>, status: HRESULT, new: Item<'_>) -> WinResult<()> {
        if status.is_err() || matches!(status, COPYENGINE_S_USER_IGNORED | COPYENGINE_S_NOT_HANDLED)
        {
            let _ = self
                .outcome
                .failure
                .set(self.language.with(|| shell_reason(status)));
        } else if !new.is_null() {
            self.outcome.destination.store(true, Ordering::Release);
        }
        Ok(())
    }

    fn StartOperations(&self) -> WinResult<()> {
        Ok(())
    }
    fn FinishOperations(&self, _: HRESULT) -> WinResult<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> WinResult<()> {
        Ok(())
    }
    fn UpdateProgress(&self, _: u32, _: u32) -> WinResult<()> {
        Ok(())
    }
    fn PreRenameItem(&self, _: u32, _: Item<'_>, _: &PCWSTR) -> WinResult<()> {
        Err(E_ABORT.into())
    }
    fn PreNewItem(&self, _: u32, _: Item<'_>, _: &PCWSTR) -> WinResult<()> {
        Err(E_ABORT.into())
    }
    fn PreCopyItem(&self, _: u32, _: Item<'_>, _: Item<'_>, _: &PCWSTR) -> WinResult<()> {
        Err(E_ABORT.into())
    }
    fn PreMoveItem(&self, _: u32, _: Item<'_>, _: Item<'_>, _: &PCWSTR) -> WinResult<()> {
        Err(E_ABORT.into())
    }
    fn PostRenameItem(
        &self,
        _: u32,
        _: Item<'_>,
        _: &PCWSTR,
        _: HRESULT,
        _: Item<'_>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        _: u32,
        _: Item<'_>,
        _: &PCWSTR,
        _: &PCWSTR,
        _: u32,
        _: HRESULT,
        _: Item<'_>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        _: u32,
        _: Item<'_>,
        _: Item<'_>,
        _: &PCWSTR,
        _: HRESULT,
        _: Item<'_>,
    ) -> WinResult<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        _: u32,
        _: Item<'_>,
        _: Item<'_>,
        _: &PCWSTR,
        _: HRESULT,
        _: Item<'_>,
    ) -> WinResult<()> {
        Ok(())
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn item_changed() -> String {
    tr!(
        "Объект изменился. Повторите анализ.",
        "The item changed. Scan again."
    )
    .into()
}

fn open_item(path: &Path, sharing: u32) -> Result<fs::File, String> {
    fs::OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(sharing)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|error| match error.raw_os_error().map(|n| n as u32) {
            Some(code) if code == ERROR_SHARING_VIOLATION.0 => {
                shell_reason(COPYENGINE_E_SHARING_VIOLATION_SRC)
            }
            Some(code) if code == ERROR_FILENAME_EXCED_RANGE.0 => long_path_error().into(),
            _ => error.to_string(),
        })
}

fn open_confirmed(
    path: &Path,
    confirmed: &fs::Metadata,
    expected: Identity,
) -> Result<fs::File, String> {
    validate(path)?;
    // Permit the Shell to rename the source. Keep a handle alive through
    // PerformOperations so its file ID cannot be reused by a replacement.
    let file = open_item(path, FILE_SHARE_READ | FILE_SHARE_DELETE)?;
    let current = file.metadata().map_err(|error| error.to_string())?;
    if current.file_attributes() & (FILE_ATTRIBUTE_REPARSE_POINT.0 | FILE_ATTRIBUTE_SYSTEM.0) != 0
        || !crate::service::same_file(&current, confirmed)
    {
        return Err(item_changed());
    }
    let id = crate::scan::windows::identity(&file).map_err(|e| e.to_string())?;
    if id != expected {
        return Err(item_changed());
    }
    Ok(file)
}

// PreDeleteItem vetoes cancel the whole pending Shell queue. Isolating
// each item avoids replaying any potentially completed operation.
fn recycle_one(
    path: &Path,
    confirmed: &fs::Metadata,
    identity: Identity,
    hwnd: isize,
) -> Result<(), String> {
    let _source = open_confirmed(path, confirmed, identity)?;
    // Keep the source directory in place while the Shell resolves names.
    let parent = path.parent().ok_or_else(item_changed)?;
    let _parent = open_item(parent, FILE_SHARE_READ | FILE_SHARE_WRITE)?;
    let shell_error = |e: windows::core::Error| shell_reason(e.code());
    let outcome = Arc::new(Outcome::default());
    unsafe {
        let op: IFileOperation =
            CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER).map_err(shell_error)?;
        if hwnd != 0 {
            op.SetOwnerWindow(HWND(hwnd as _)).map_err(shell_error)?;
        }
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE
                | FOFX_ADDUNDORECORD
                | FOF_NO_CONNECTED_ELEMENTS
                | FOF_SILENT
                | FOF_NOERRORUI
                | FOFX_EARLYFAILURE,
        )
        .map_err(shell_error)?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)
            .map_err(|e| {
                if path.as_os_str().encode_wide().count() >= MAX_PATH as usize
                    && (e.code() == E_INVALIDARG
                        || e.code() == HRESULT::from_win32(ERROR_INVALID_NAME.0))
                {
                    long_path_error().to_owned()
                } else {
                    shell_error(e)
                }
            })?;
        if !shell_path_matches(&item, path) {
            return Err(unexpected_path(path));
        }
        let guard: IFileOperationProgressSink = RecycleOnly {
            language: crate::i18n::Language::current(),
            expected: path.to_owned(),
            confirmed: confirmed.clone(),
            file_id: identity,
            outcome: outcome.clone(),
        }
        .into();
        op.DeleteItem(&item, &guard).map_err(shell_error)?;
        let result = op.PerformOperations();
        let aborted = op.GetAnyOperationsAborted().map(|value| value.as_bool());
        outcome.finish(result, aborted, || fs::symlink_metadata(path))
    }
}

fn recycle_each(
    paths: &[(PathBuf, fs::Metadata)],
    done: &AtomicU64,
    expected_ids: &[Identity],
    mut operation: impl FnMut(&Path, &fs::Metadata, Identity) -> Result<(), String>,
) -> Result<Vec<Result<(), String>>, String> {
    if paths.len() != expected_ids.len() {
        return Err(item_changed());
    }
    let mut results = Vec::with_capacity(paths.len());
    for ((path, confirmed), &id) in paths.iter().zip(expected_ids) {
        results.push(operation(path, confirmed, id));
        done.fetch_add(1, Ordering::Relaxed);
    }
    Ok(results)
}

/// Call from an STA or a fresh worker thread, after explicit user confirmation.
/// A batch is not atomic. Refresh the index even if Windows reports an error.
pub fn recycle(
    paths: &[(PathBuf, fs::Metadata)],
    hwnd: isize,
    done: &AtomicU64,
    expected_ids: &[Identity],
) -> Result<(), String> {
    let results = recycle_batch(paths, hwnd, done, expected_ids)?;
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
        "Moved {} of {} to the Recycle Bin. Skipped {skipped}. {name} — {reason}",
        paths.len() - skipped,
        paths.len()
    ))
}

/// Preserve the order of every attempted item. Only setup errors may abort
/// the batch before the first Shell operation is scheduled.
pub(crate) fn recycle_batch(
    paths: &[(PathBuf, fs::Metadata)],
    hwnd: isize,
    done: &AtomicU64,
    expected_ids: &[Identity],
) -> Result<Vec<Result<(), String>>, String> {
    if paths.is_empty() {
        return Err(tr!("Выберите хотя бы один объект.", "Select at least one item.").into());
    }
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|e| {
            tr_format!(
                "Не удалось подключиться к Корзине. {e}",
                "Could not connect to the Recycle Bin. {e}"
            )
        })?;
    let _apartment = Apartment;
    recycle_each(paths, done, expected_ids, |path, confirmed, id| {
        recycle_one(path, confirmed, id, hwnd)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let root = crate::test_temp_dir().join(format!(
                "space-cleaner-bin-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn long_unicode_names_keep_their_full_identity_with_short_shell_aliases() {
        use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
        let fixture = Fixture::new();
        let file = fixture.0.join(format!("{}.tmp", "🔍".repeat(125)));
        fs::write(&file, b"example").unwrap();
        let full = fs::canonicalize(&file).unwrap();
        let alias = HSTRING::from(full.as_os_str());
        let mut buf = vec![0u16; alias.len() + 1];
        // GetShortPathName can return the unchanged long name if 8.3 file
        // creation is disabled. Neither form should be rejected as a mismatch.
        let n = unsafe { GetShortPathNameW(alias.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) }
            as usize;
        assert!(n > 0 && n < buf.len());
        let name = String::from_utf16(&buf[..n]).unwrap();
        assert!(matches_path(&name, &file));
        assert!(!matches_path(&name, &file.with_extension("other")));
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let _apartment = Apartment;
            if name.encode_utf16().count() < MAX_PATH as usize {
                let item: IShellItem =
                    SHCreateItemFromParsingName(&HSTRING::from(file.as_os_str()), None).unwrap();
                let source = fs::File::open(&file).unwrap();
                let sink: IFileOperationProgressSink = RecycleOnly {
                    language: crate::i18n::Language::current(),
                    expected: file.clone(),
                    confirmed: source.metadata().unwrap(),
                    file_id: crate::scan::windows::identity(&source).unwrap(),
                    outcome: Arc::default(),
                }
                .into();
                // Invoke only the preflight callback. No move is scheduled.
                sink.PreDeleteItem(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32, &item)
                    .unwrap();
            }
        }
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn rejects_replacement_after_shell_item_creation_even_with_matching_timestamps() {
        use std::os::windows::fs::FileTimesExt;
        let fixture = Fixture::new();
        let file = fixture.0.join("file.tmp");
        let backup = fixture.0.join("saved.tmp");
        fs::write(&file, b"original").unwrap();
        let confirmed = fs::symlink_metadata(&file).unwrap();
        let identity = crate::scan::windows::identity(&fs::File::open(&file).unwrap()).unwrap();
        let parent = open_item(&fixture.0, FILE_SHARE_READ | FILE_SHARE_WRITE).unwrap();
        let held = open_confirmed(&file, &confirmed, identity).unwrap();
        assert!(fs::rename(&fixture.0, fixture.0.with_extension("moved")).is_err());
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let _apartment = Apartment;
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(file.as_os_str()), None).unwrap();
            let outcome = Arc::new(Outcome::default());
            let sink: IFileOperationProgressSink = RecycleOnly {
                language: crate::i18n::Language::current(),
                expected: file.clone(),
                confirmed: confirmed.clone(),
                file_id: identity,
                outcome: outcome.clone(),
            }
            .into();
            fs::rename(&file, &backup).unwrap();
            fs::write(&file, b"replaced").unwrap();
            fs::OpenOptions::new()
                .write(true)
                .open(&file)
                .unwrap()
                .set_times(
                    fs::FileTimes::new()
                        .set_created(confirmed.created().unwrap())
                        .set_modified(confirmed.modified().unwrap()),
                )
                .unwrap();
            assert!(crate::service::same_file(
                &fs::metadata(&file).unwrap(),
                &confirmed
            ));
            let error = sink
                .PreDeleteItem(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32, &item)
                .unwrap_err();
            assert_eq!(error.code(), E_ABORT);
            assert_eq!(outcome.failure.get(), Some(&item_changed()));
        }
        drop(held);
        drop(parent);
        assert_eq!(fs::read(&file).unwrap(), b"replaced");
        fs::remove_file(&file).unwrap();
        fs::remove_file(&backup).unwrap();
    }

    #[test]
    fn rejects_roots_and_ambiguous_names() {
        for s in [
            r"C:\",
            r".\one",
            r"\\server\share\x",
            r"\\?\D:\dir",
            r"C:relative",
            r"D:\temp\..\Windows",
            r"D:\file:stream",
            r"D:\dir.\name",
            "D:\\name\0more",
            r"D:\folder\*",
            r"D:\folder\name ",
            r"D:\tmp\CON.txt",
            r"D:\nul",
            r"D:\tmp\ConIn$.log",
            r"D:\tmp\CONOUT$",
            r"D:\Lpt².exe",
            r"D:\COM1\item",
            "D:\\bad\u{fffd}name",
            "D:\\file\u{202e}exe",
        ] {
            assert!(!ordinary_path(s), "{s}");
        }
        assert!(ordinary_path(r"D:\Фото\2026.12\Снимок.png"));
        assert!(ordinary_path(r"D:\Фото\COM10.jpg"));
    }

    #[test]
    fn selection_protects_custom_roots_and_exact_ancestors() {
        let rules = Protection {
            system: vec![r"x:\os\system".into()],
            shell: vec![r"x:\data\home".into(), r"x:\app\viewer.exe".into()],
            profile: Some(r"x:\data\home".into()),
        };
        for path in [
            r"X:\os",
            r"X:\os\system\cache\file.tmp",
            r"X:\data\home",
            r"X:\data\home\Downloads",
            r"X:\data\home\AppData\Local\Microsoft\Windows\settings.tmp",
            r"X:\APP",
            r"X:\App\Viewer.exe",
            r"X:\Data\NUL.txt",
        ] {
            assert!(rules.blocked(path), "{path}");
        }
        for path in [
            r"X:\os\System_other\tmp.bin",
            r"X:\data\home\Downloads\file.bin",
            r"X:\App\viewer.exe.tmp",
        ] {
            assert!(!rules.blocked(path), "{path}");
        }
    }

    #[test]
    fn protects_system_and_profiles_but_allows_user_data() {
        for s in [
            r"C:\WiNdOwS\System32\x",
            r"C:\Program Files\a",
            r"D:\$Recycle.Bin\x",
            r"D:\System Volume Information",
            r"C:\Users",
            r"C:\Users\name",
            r"C:\pagefile.sys",
        ] {
            assert!(blocked(s), "{s}");
        }
        assert!(!blocked(r"D:\Users\example\Downloads\file.iso"));
        assert!(!blocked(r"D:\Windows_backup\file.tmp"));
    }

    #[test]
    fn vetoes_permanent_deletion_without_touching_files() {
        let outcome = Arc::new(Outcome::default());
        let sink: IFileOperationProgressSink = RecycleOnly {
            language: crate::i18n::Language::current(),
            expected: PathBuf::from(r"D:\file.iso"),
            file_id: (0, [0; 16]),
            confirmed: fs::symlink_metadata(env::current_exe().unwrap()).unwrap(),
            outcome: outcome.clone(),
        }
        .into();
        let error = unsafe { sink.PreDeleteItem(0, None) }.unwrap_err();
        assert_eq!(error.code(), E_ABORT);
        assert!(outcome.failure.get().unwrap().contains("Безвозвратное"));
        assert!(!outcome.approved.load(Ordering::Acquire));
    }

    #[test]
    fn missing_destination_is_valid_only_after_a_successful_recycle() {
        let outcome = Arc::new(Outcome::default());
        let sink: IFileOperationProgressSink = RecycleOnly {
            language: crate::i18n::Language::current(),
            expected: PathBuf::from(r"D:\file.iso"),
            file_id: (0, [0; 16]),
            confirmed: fs::symlink_metadata(env::current_exe().unwrap()).unwrap(),
            outcome: outcome.clone(),
        }
        .into();
        let absent = || Err(std::io::ErrorKind::NotFound.into());
        unsafe {
            sink.PostDeleteItem(0, None, HRESULT(0), None).unwrap();
        }
        assert!(outcome.finish(Ok(()), Ok(false), absent).is_err());
        outcome.approved.store(true, Ordering::Release);
        assert!(outcome.finish(Ok(()), Ok(false), absent).is_ok());
        assert!(outcome.finish(Ok(()), Ok(true), absent).is_err());
        assert!(outcome
            .finish(Ok(()), Ok(false), || fs::symlink_metadata(
                env::current_exe()?
            ))
            .is_err());
        assert!(outcome
            .finish(Ok(()), Ok(false), || Err(
                std::io::ErrorKind::PermissionDenied.into()
            ))
            .is_err());
    }

    #[test]
    fn locked_files_report_the_shell_error_without_aborting_the_callback() {
        let outcome = Arc::new(Outcome::default());
        let sink: IFileOperationProgressSink = RecycleOnly {
            language: crate::i18n::Language::current(),
            expected: PathBuf::from(r"D:\file.iso"),
            file_id: (0, [0; 16]),
            confirmed: fs::symlink_metadata(env::current_exe().unwrap()).unwrap(),
            outcome: outcome.clone(),
        }
        .into();
        unsafe {
            sink.PostDeleteItem(0, None, COPYENGINE_E_SHARING_VIOLATION_SRC, None)
                .unwrap();
        }
        let error = outcome
            .finish(Ok(()), Ok(true), || unreachable!())
            .unwrap_err();
        assert!(error.contains("занят"));
        assert!(shell_reason(COPYENGINE_E_RECYCLE_SIZE_TOO_BIG).contains("лимит"));
    }

    #[test]
    fn batch_continues_after_skips_and_counts_every_attempt_once() {
        let paths = ["missing.tmp", "ok.tmp", "locked.tmp", "last.tmp"].map(PathBuf::from);
        let stamp = fs::symlink_metadata(env::current_exe().unwrap()).unwrap();
        let confirmed = paths.clone().map(|path| (path, stamp.clone()));
        let progress = AtomicU64::new(7);
        let mut attempted = Vec::new();
        let ids = [(1, [1; 16]), (1, [2; 16]), (1, [3; 16]), (1, [4; 16])];
        assert!(recycle_each(&confirmed, &progress, &ids[..3], |_, _, _| unreachable!()).is_err());
        let results = recycle_each(&confirmed, &progress, &ids, |path, original, id| {
            assert!(std::ptr::eq(original, &confirmed[attempted.len()].1));
            assert_eq!(id, ids[attempted.len()]);
            attempted.push(path.to_owned());
            if path == paths[0] || path == paths[2] {
                Err("Пропуск".into())
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(attempted, paths);
        assert_eq!(progress.load(Ordering::Relaxed), 11);
        assert_eq!(
            results,
            [Err("Пропуск".into()), Ok(()), Err("Пропуск".into()), Ok(())]
        );
    }

    #[test]
    fn verifies_shell_item_identity_without_scheduling_any_operation() {
        let exe = env::current_exe().unwrap();
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let _apartment = Apartment;
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(exe.as_os_str()), None).unwrap();
            assert!(shell_path_matches(&item, &exe));
            assert!(!shell_path_matches(&item, &exe.with_extension("other")));
            let outcome = Arc::new(Outcome::default());
            let sink: IFileOperationProgressSink = RecycleOnly {
                language: crate::i18n::Language::current(),
                confirmed: fs::symlink_metadata(&exe).unwrap(),
                file_id: (0, [0; 16]),
                expected: exe,
                outcome: outcome.clone(),
            }
            .into();
            let error = sink
                .PreDeleteItem(TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32, &item)
                .unwrap_err();
            assert_eq!(error.code(), E_ABORT);
            assert!(outcome.failure.get().unwrap().contains("защищён"));
        }
    }
}
