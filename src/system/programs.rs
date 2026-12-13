use super::*;
use serde::Serialize;
use serde_json::Value;
use std::{collections::HashSet, os::windows::process::CommandExt, process::Command};
use windows_sys::Win32::{
    System::SystemInformation::GetSystemDirectoryW, UI::Shell::IsUserAnAdmin,
};

pub(super) const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

#[derive(Serialize, Hash)]
struct Program {
    id: String,
    name: String,
    publisher: String,
    version: String,
    size: u64,
    installed: String,
    method: &'static str,
    target: String,
    #[serde(skip)]
    args: String,
}

fn date(s: &str) -> String {
    if s.len() == 8
        && s.bytes().all(|b| b.is_ascii_digit())
        && ("01"..="12").contains(&&s[4..6])
        && ("01"..="31").contains(&&s[6..])
    {
        return format!("{}-{}-{}", &s[..4], &s[4..6], &s[6..]);
    }
    String::new()
}

// Only a product code issued for this exact MSI registration. Construct a new
// interactive command, never replay arbitrary msiexec switches or an MSI path.
fn msi(command: &str, key_name: &str) -> bool {
    if !is_guid(key_name) {
        return false;
    }
    let Some((exe, args)) = command.split_once([' ', '\t']) else {
        return false;
    };
    let exe = exe
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .unwrap_or(exe);
    if !matches!(exe.to_ascii_lowercase().as_str(), "msiexec" | "msiexec.exe") {
        return false;
    }
    let args = args.trim_start();
    args.get(..2)
        .is_some_and(|s| s.eq_ignore_ascii_case("/i") || s.eq_ignore_ascii_case("/x"))
        && args[2..].trim().eq_ignore_ascii_case(key_name)
}

fn exe(command: &str) -> Option<(&str, &str)> {
    let (binary, args) = split_exe(command)?;
    if !local_path(binary) || args.contains(['\0', '\n', '\r', '%']) {
        return None;
    }
    let name = Path::new(binary)
        .file_name()?
        .to_str()?
        .to_ascii_lowercase();
    // Unknown launchers, script interpreters and quiet handlers are left to
    // Windows. Do not fetch QuietUninstallString, or try to strip switches.
    let mut remove =
        name.contains("uninstall") || name.starts_with("unins") || name.starts_with("remove");
    for arg in args.split_ascii_whitespace() {
        let token = arg.trim_matches('"').to_ascii_lowercase();
        if !token.starts_with(['-', '/']) {
            continue;
        }
        let option = token
            .trim_start_matches(['-', '/'])
            .split(['=', ':'])
            .next()?;
        if matches!(
            option,
            "s" | "q"
                | "qn"
                | "quiet"
                | "passive"
                | "silent"
                | "verysilent"
                | "force"
                | "forcerestart"
                | "force-uninstall"
                | "suppressmsgboxes"
        ) {
            return None;
        }
        if matches!(option, "uninstall" | "remove" | "uninst" | "u")
            && ["setup", "install", "update", "maintenancetool"]
                .iter()
                .any(|s| name.contains(s))
        {
            remove = true;
        }
    }
    remove.then_some((binary, args))
}

fn inventory() -> Result<Vec<Program>, String> {
    // A user-writable registration must never inherit an elevated process.
    let elevated = unsafe { IsUserAnAdmin() != 0 };
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut readable = false;
    for (hive, root) in [("HKLM", HKEY_LOCAL_MACHINE), ("HKCU", HKEY_CURRENT_USER)] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let Ok(keys) = RegKey::predef(root).open_subkey_with_flags(UNINSTALL, KEY_READ | view)
            else {
                continue;
            };
            readable = true;
            for sub in keys.enum_keys().flatten() {
                let Ok(key) = keys.open_subkey_with_flags(&sub, KEY_READ | view) else {
                    continue;
                };
                let name = text(&key, "DisplayName");
                if name.is_empty()
                    || key.get_value::<u32, _>("SystemComponent").unwrap_or(0) == 1
                    || !text(&key, "ParentKeyName").is_empty()
                    || matches!(
                        text(&key, "ReleaseType").as_str(),
                        "Update" | "Hotfix" | "Security Update"
                    )
                {
                    continue;
                }
                let raw = text(&key, "UninstallString");
                let mut app = Program {
                    id: String::new(),
                    name,
                    publisher: text(&key, "Publisher"),
                    version: text(&key, "DisplayVersion"),
                    size: u64::from(key.get_value::<u32, _>("EstimatedSize").unwrap_or(0)) * 1024,
                    installed: date(&text(&key, "InstallDate")),
                    method: "settings",
                    target: String::new(),
                    args: String::new(),
                };
                if !elevated && key.get_value::<u32, _>("NoRemove").unwrap_or(0) == 0 {
                    if msi(&raw, &sub) {
                        app.method = "msi";
                        app.target = sub.clone();
                    } else if let Some(command) = expand(&raw) {
                        if let Some((binary, args)) = exe(&command) {
                            if on_fixed_drive(binary) && Path::new(binary).is_file() {
                                app.method = "exe";
                                app.target = binary.to_owned();
                                app.args = args.to_owned();
                            }
                        }
                    }
                }
                // In shared WOW64 branches the same registration can appear twice.
                if seen.insert(id_for((hive, &sub, &raw, &app))) {
                    app.id = id_for(("program", hive, view, &sub, &raw, &app));
                    result.push(app);
                }
            }
        }
    }
    if !readable {
        return Err(tr!(
            "Не удалось прочитать реестр установленных программ.",
            "Could not read the installed applications from the registry."
        )
        .into());
    }
    result.sort_by_cached_key(|app| app.name.to_lowercase());
    Ok(result)
}

pub fn programs() -> Result<Value, String> {
    let mut apps = inventory()?;
    // Only the presentation gets translated. Hash the original registration
    // and launch method so a language change never changes an action ID.
    for app in &mut apps {
        if app.method == "settings" {
            app.target = tr!("Параметры Windows", "Windows Settings").to_owned();
        }
    }
    serde_json::to_value(apps).map_err(|e| e.to_string())
}

fn settings() -> Result<String, String> {
    crate::platform::apps_settings(0)?;
    Ok(tr!(
        "Выберите программу в открывшемся списке Windows и нажмите «Удалить».",
        "Select the app in Windows Settings and click Uninstall."
    )
    .into())
}

pub fn uninstall(id: &str) -> Result<String, String> {
    let app = inventory()?
        .into_iter()
        .find(|p| p.id == id)
        .ok_or(stale_record())?;
    let mut command = match app.method {
        "msi" => {
            let mut buffer = [0u16; 512];
            // SAFETY: buffer length is supplied in UTF-16 code units.
            let len =
                unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
            if len == 0 || len >= buffer.len() {
                return settings();
            }
            let system = String::from_utf16(&buffer[..len]).map_err(|e| e.to_string())?;
            let mut cmd = Command::new(Path::new(&system).join("msiexec.exe"));
            cmd.current_dir(system)
                .args(["/x", &app.target, "/norestart"]);
            cmd
        }
        "exe" => {
            // A direct .exe invocation only, never cmd /c, PowerShell, or runas.
            let mut cmd = Command::new(&app.target);
            cmd.current_dir(Path::new(&app.target).parent().ok_or(stale_record())?);
            if !app.args.is_empty() {
                cmd.raw_arg(&app.args);
            }
            cmd
        }
        _ => return settings(),
    };
    match command.spawn() {
        // The launcher can exit before another process finishes uninstalling.
        // Only a new inventory can tell us whether the entry disappeared.
        Ok(_) => Ok(tr!(
            "Удаление запущено. Список обновится автоматически.",
            "Uninstall started. The list will refresh automatically."
        )
        .into()),
        Err(e) if e.raw_os_error() == Some(740) => settings(), // ERROR_ELEVATION_REQUIRED
        Err(e) => Err(tr_format!(
            "Не удалось запустить удаление. {e}",
            "Could not start the uninstaller. {e}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn msi_must_match_the_selected_product() {
        let code = "{12345678-ABCD-EF01-2345-678901234567}";
        for switch in ["/I", "/x ", "/X"] {
            assert!(msi(&format!("MsiExec.exe {switch}{code}"), code));
        }
        assert!(!msi(&format!("MsiExec.exe /X{code} /qn"), code));
        assert!(!msi(
            &format!("MsiExec.exe /I{code}"),
            "{12345678-ABCD-EF02-2345-678901234567}"
        ));
        assert!(!msi("MsiExec.exe /x malicious.msi", "malicious.msi"));
        assert!(!msi(&format!("MsiExec.exe 中{code}"), code));
    }

    #[test]
    fn installer_allowlist() {
        assert!(exe(r#""D:\My App\unins000.exe""#).is_some());
        assert!(exe(r"C:\Apps\setup.exe --uninstall").is_some());
        for command in [
            r"cmd.exe /c C:\Apps\uninstall.exe",
            r"C:\Windows\System32\cmd.exe /c uninstall",
            r"C:\Apps\setup.exe /install",
            r"C:\Apps\uninstall.exe /S",
            r"C:\Apps\unins000.exe /verysilent",
            r"C:\Apps\setup.exe /uninstall /quiet",
            r"\\server\share\uninstall.exe",
            r"uninstall.exe",
        ] {
            assert!(exe(command).is_none(), "{command}");
        }
    }

    #[test]
    fn registry_dates() {
        assert_eq!(date("20261213"), "2026-12-13");
        assert_eq!(date("20261200"), "");
        assert_eq!(date("12.12.26"), "");
    }

    #[test]
    fn registrations_are_opaque_and_arbitrary_commands_are_not_action_ids() {
        let list = programs().unwrap();
        for app in list.as_array().unwrap() {
            assert!(app.get("args").is_none());
            assert_eq!(app["id"].as_str().unwrap().len(), 16);
        }
        assert!(uninstall(r"C:\some\uninstall.exe").is_err());
    }
}
