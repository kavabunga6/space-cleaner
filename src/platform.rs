use serde_json::{json, Value};
use std::path::Path;
use windows::{
    core::{w, HSTRING},
    Win32::{Foundation::HWND, System::Com::*, UI::Shell::*},
};
use windows_sys::Win32::{Storage::FileSystem::*, UI::WindowsAndMessaging::*};

// Explorer need not have stored an explicit quota. Unknown is distinct
// from an unavailable bin; never infer a maximum from the disk capacity.
fn bin_limit(path: &[u16], total: u64) -> Option<u64> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let mut name = [0u16; 64];
    if unsafe {
        GetVolumeNameForVolumeMountPointW(path.as_ptr(), name.as_mut_ptr(), name.len() as u32)
    } == 0
    {
        return None;
    }
    let name = String::from_utf16(&name[..name.iter().position(|v| *v == 0)?]).ok()?;
    let guid = name.strip_prefix(r"\\?\Volume")?.trim_end_matches('\\');
    let key = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(format!(
            r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{guid}"
        ))
        .ok()?;
    if key.get_value::<u32, _>("NukeOnDelete").ok() == Some(1) {
        return Some(0);
    }
    let limit = u64::from(key.get_value::<u32, _>("MaxCapacity").ok()?) * 1024 * 1024;
    (limit > 0 && limit <= total).then_some(limit)
}

pub fn drives() -> Vec<Value> {
    let mask = unsafe { GetLogicalDrives() };
    let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    let mut result = vec![];
    for letter in b'A'..=b'Z' {
        if mask & (1 << (letter - b'A')) == 0 {
            continue;
        }
        let root = format!("{}:\\", letter as char);
        let path: Vec<u16> = root.encode_utf16().chain([0]).collect();
        let mut available = 0;
        let mut total = 0;
        let mut label = [0; 261];
        let mut fs = [0; 32];
        unsafe {
            // Fixed disks and removable media. Don't block startup on disconnected shares.
            if !matches!(GetDriveTypeW(path.as_ptr()), 2 | 3)
                || GetDiskFreeSpaceExW(
                    path.as_ptr(),
                    &mut available,
                    &mut total,
                    std::ptr::null_mut(),
                ) == 0
            {
                continue;
            }
            GetVolumeInformationW(
                path.as_ptr(),
                label.as_mut_ptr(),
                label.len() as u32,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs.as_mut_ptr(),
                fs.len() as u32,
            );
        }
        let decode = |buf: &[u16]| {
            String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(buf.len())])
        };
        result.push(
            json!({"path": root, "label": decode(&label), "fs":decode(&fs),
            "system":root[..2].eq_ignore_ascii_case(&system), "free":available, "total":total,
            "binLimit":bin_limit(&path,total)}),
        );
    }
    result
}

fn sta<T>(f: impl FnOnce() -> windows::core::Result<T>) -> Result<T, String> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok() }.map_err(|e| e.to_string())?;
    let result = f();
    unsafe { CoUninitialize() };
    result.map_err(|e| e.to_string())
}

pub fn pick(hwnd: isize) -> Result<Option<String>, String> {
    sta(|| unsafe {
        let picker: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        picker.SetOptions(
            FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_DONTADDTORECENT,
        )?;
        picker.SetTitle(tr!(
            w!("Выберите папку для анализа"),
            w!("Choose a folder to scan")
        ))?;
        if let Err(e) = picker.Show(Some(HWND(hwnd as _))) {
            if e.code().0 as u32 == 0x800704c7 {
                return Ok(None);
            }
            return Err(e);
        }
        let name = picker.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let text = name.to_string();
        CoTaskMemFree(Some(name.0.cast()));
        Ok(Some(text?))
    })
}

// Select the object in Explorer. Never execute a selected file.
pub fn reveal(path: &Path) -> Result<(), String> {
    sta(|| unsafe {
        let mut pidl = std::ptr::null_mut();
        SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut pidl, 0, None)?;
        let result = SHOpenFolderAndSelectItems(pidl, None, 0);
        CoTaskMemFree(Some(pidl.cast()));
        result
    })
}

pub fn apps_settings(hwnd: isize) -> Result<(), String> {
    let result = unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            hwnd as _,
            w!("open").0,
            w!("ms-settings:appsfeatures").0,
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize > 32 {
        Ok(())
    } else {
        Err(tr!(
            "Не удалось открыть параметры Windows.",
            "Could not open Windows Settings."
        )
        .into())
    }
}

pub fn alert(message: &str) {
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            HSTRING::from(message).as_ptr(),
            w!("Space Cleaner").0,
            MB_OK | MB_ICONERROR,
        );
    }
}
