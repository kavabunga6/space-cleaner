use super::*;
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, fs, io, ptr::null};
use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
use winreg::types::ToRegValue;
mod backup;
use backup::Registration;
pub use backup::{menu_backups, remove_menu, restore_menu};

const LEGACY: &str = "LegacyDisable";
const BLOCKED: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
const MARKER: &str = "Space Cleaner / disabled / v1";
const SCOPES: &[(&str, &str)] = &[
    ("*", "Файлы"),
    ("AllFilesystemObjects", "Файлы и папки"),
    ("Directory", "Папки"),
    (r"Directory\Background", "Фон папки"),
    ("DesktopBackground", "Рабочий стол"),
    ("Folder", "Все папки"),
    ("Drive", "Диски"),
    ("LibraryFolder", "Библиотеки"),
    (r"LibraryFolder\Background", "Фон библиотеки"),
];

#[derive(Serialize, Hash)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: String,
    name: String,
    scope: String,
    target: String,
    kind: &'static str,
    state: &'static str,
    detail: String,
    registry: String,
    #[serde(skip)]
    clsid: Option<String>,
    #[serde(skip)]
    keys: Vec<Registration>,
    machine: bool,
    count: usize,
    can_toggle: bool,
    can_remove: bool,
}

#[cfg(test)]
thread_local! {
    // Per-test application hive. No process-wide registry overrides, so
    // concurrent read-only inventory tests continue to see the real system.
    static TEST_HIVE: std::cell::OnceCell<RegKey> = const { std::cell::OnceCell::new() };
}

fn hive(machine: bool) -> RegKey {
    #[cfg(test)]
    if let Some(key) = TEST_HIVE.with(|fixture| {
        fixture.get().map(|root| {
            root.open_subkey_with_flags(if machine { "Machine" } else { "User" }, KEY_ALL_ACCESS)
                .unwrap()
        })
    }) {
        return key;
    }
    RegKey::predef(if machine {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    })
}

fn location(keys: &[Registration]) -> String {
    keys.iter()
        .map(|r| format!(r"{}\{}", if r.machine { "HKLM" } else { "HKCU" }, r.path))
        .collect::<Vec<_>>()
        .join("\n")
}

fn notify() {
    #[cfg(test)]
    if TEST_HIVE.with(|fixture| fixture.get().is_some()) {
        return;
    }
    // SAFETY: SHCNE_ASSOCCHANGED takes two null item pointers.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}

// An inaccessible/network/removable drive or an unresolvable parameter is
// not evidence of an uninstalled application. Only definite local misses count.
fn inspect_file(path: &str) -> (&'static str, &'static str) {
    if !on_fixed_drive(path) {
        return ("unknown", "Путь не указывает на локальный несъёмный диск");
    }
    match fs::metadata(path) {
        Ok(file) if file.is_file() => ("ok", "Файл найден"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => ("broken", "Файл не найден"),
        _ => ("unknown", "Не удалось проверить файл"),
    }
}

fn command_target(binary: &str) -> String {
    // Explorer also registers bare names of system utilities. Verify only
    // these well-known locations; never search PATH or the working directory.
    let path = match binary.to_ascii_lowercase().as_str() {
        "cmd.exe" => r"%SystemRoot%\System32\cmd.exe",
        "wsl.exe" => r"%SystemRoot%\System32\wsl.exe",
        "powershell.exe" => r"%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe",
        _ => return binary.to_owned(),
    };
    expand(path)
        .filter(|s| inspect_file(s).0 == "ok")
        .unwrap_or_else(|| binary.to_owned())
}

fn protected(verb: &str) -> bool {
    matches!(
        verb.to_ascii_lowercase().as_str(),
        "open"
            | "opennew"
            | "opennewwindow"
            | "opennewprocess"
            | "edit"
            | "explore"
            | "print"
            | "printto"
            | "runas"
            | "runasuser"
            | "properties"
            | "find"
            | "openas"
            | "openwith"
            | "delete"
            | "rename"
            | "cut"
            | "copy"
            | "paste"
    )
}

// Mark only the original verb key. A per-user copy of a machine key can
// shadow unrelated settings in the HKCR merged view.
fn commands(machine: bool, class: &str, scope: &str, entries: &mut Vec<Entry>) {
    let prefix = if machine { "HKLM" } else { "HKCU" };
    let shell = format!(r"Software\Classes\{class}\shell");
    let Ok(parent) = hive(machine).open_subkey(&shell) else {
        return;
    };
    for verb in parent.enum_keys().flatten() {
        if protected(&verb) || verb.contains(['\\', '\0', '\u{fffd}']) {
            continue;
        }
        let Ok(key) = parent.open_subkey(&verb) else {
            continue;
        };
        let (ours, external) = match key.get_raw_value(LEGACY) {
            Ok(value) if value == MARKER.to_reg_value() => (true, false),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (false, false),
            _ => (false, true),
        };
        let command = key.open_subkey("command").ok();
        let raw = command.as_ref().map(|k| text(k, "")).unwrap_or_default();
        if !ours
            && (raw.is_empty()
                || [
                    "ProgrammaticAccessOnly",
                    "ExplorerCommandHandler",
                    "SubCommands",
                ]
                .iter()
                .any(|value| key.get_raw_value(value).is_ok())
                || command
                    .as_ref()
                    .is_some_and(|k| k.get_raw_value("DelegateExecute").is_ok())
                || key.open_subkey("DropTarget").is_ok())
        {
            continue;
        }
        let path = format!(r"{shell}\{verb}");
        let name = [text(&key, "MUIVerb"), text(&key, "")]
            .into_iter()
            .find(|s| !s.is_empty() && !s.starts_with('@'))
            .unwrap_or(verb);
        let expanded = expand(&raw).unwrap_or_default();
        let binary = split_exe(&expanded).map(|p| p.0);
        let target = binary.map(command_target).unwrap_or_else(|| raw.clone());
        let (state, reason) = if external {
            (
                "disabled",
                "Отключено Windows или другой программой. Измените в исходных настройках.",
            )
        } else if ours {
            ("disabled", "Отключено в Space Cleaner")
        } else if binary.is_some() {
            inspect_file(&target)
        } else {
            ("unknown", "Сложная команда, требуется ручная проверка")
        };
        let detail = if !external && machine {
            format!("{reason}. Для изменения могут потребоваться права администратора.")
        } else {
            reason.to_owned()
        };
        let registration = Registration::new(machine, path.clone());
        let mut entry = Entry {
            id: String::new(),
            name,
            scope: scope.to_owned(),
            target,
            kind: "command",
            state,
            detail,
            registry: format!(r"{prefix}\{path}"),
            clsid: None,
            machine,
            count: 1,
            can_toggle: !external,
            can_remove: !external
                && registration.fingerprint.is_some()
                && registration.valid(false),
            keys: vec![registration],
        };
        entry.id = id_for(("verb", &entry, &raw));
        entries.push(entry);
    }
}

type Diagnosis = (String, &'static str, &'static str);

fn inspect_com_view(clsid: &str, view: u32) -> Option<Diagnosis> {
    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    let unknown = || {
        Some((
            clsid.to_owned(),
            "unknown",
            "Не удалось проверить обработчик",
        ))
    };
    let class = match hkcr.open_subkey_with_flags(format!(r"CLSID\{clsid}"), KEY_READ | view) {
        Ok(key) => key,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return None,
        _ => return unknown(),
    };
    let Ok(server) = class.open_subkey_with_flags("InprocServer32", KEY_READ | view) else {
        return unknown();
    };
    let Some(value) = expand(&text(&server, "")) else {
        return unknown();
    };
    let path = value.trim_matches('"');
    let (state, reason) = inspect_file(path);
    if state == "broken"
        && (view == KEY_WOW64_32KEY
            || class.open_subkey("LocalServer32").is_ok()
            || class.open_subkey("TreatAs").is_ok())
    {
        return unknown();
    }
    Some((path.to_owned(), state, reason))
}

fn inspect_com(clsid: &str) -> Diagnosis {
    // Handler keys are shared across WOW64. Blocking their GUID also affects
    // 32-bit file dialogs, even if Explorer itself has no matching COM server.
    let views = [KEY_WOW64_64KEY, KEY_WOW64_32KEY];
    let diagnosis = views
        .into_iter()
        .filter_map(|view| inspect_com_view(clsid, view))
        .min_by_key(|(_, state, _)| match *state {
            "ok" => 0,
            "unknown" => 1,
            _ => 2,
        });
    if let Some(report) = diagnosis {
        return report;
    }
    // MSIX registrations may live entirely outside the classic COM tree.
    if RegKey::predef(HKEY_CLASSES_ROOT)
        .open_subkey(format!(r"PackagedCom\ClassIndex\{clsid}"))
        .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
    {
        (clsid.to_owned(), "broken", "Обработчик не зарегистрирован")
    } else {
        (
            clsid.to_owned(),
            "unknown",
            "Не удалось проверить обработчик",
        )
    }
}

// Blocking a CLSID affects all scopes. Report that as one action, not several
// independent toggles.
fn handlers(scopes: &[(String, String)], entries: &mut Vec<Entry>) {
    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    #[derive(Default)]
    struct Group<'a> {
        name: String,
        scopes: Vec<&'a str>,
        keys: Vec<Registration>,
    }
    let mut groups = BTreeMap::<String, Group>::new();
    for (class, scope) in scopes {
        // HKCR merges registrations and loses their origin. Persist each actual
        // location so removal and rollback cover the exact same set of keys.
        for machine in [false, true] {
            let parent_path = format!(r"Software\Classes\{class}\shellex\ContextMenuHandlers");
            let Ok(parent) = hive(machine).open_subkey(&parent_path) else {
                continue;
            };
            for key in parent.enum_keys().flatten() {
                if key.contains(['\\', '\0', '\u{fffd}']) {
                    continue;
                }
                let Ok(handler) = parent.open_subkey(&key) else {
                    continue;
                };
                let value = text(&handler, "");
                let (clsid, name) = if is_guid(&key) {
                    (&key, &value)
                } else {
                    (&value, &key)
                };
                if !is_guid(clsid) {
                    continue;
                }
                let group = groups.entry(clsid.to_ascii_uppercase()).or_default();
                if group.name.is_empty() && !is_guid(name) && !name.starts_with('@') {
                    group.name = name.clone();
                }
                if !group.scopes.contains(&scope.as_str()) {
                    group.scopes.push(scope);
                }
                group
                    .keys
                    .push(Registration::new(machine, format!(r"{parent_path}\{key}")));
            }
        }
    }
    let user = hive(false).open_subkey(BLOCKED).ok();
    let machine = hive(true).open_subkey(BLOCKED).ok();
    // A block without any remaining association is not a menu item. Keep
    // the policy in place for other contexts and for later restoration.
    for (
        clsid,
        Group {
            mut name,
            scopes,
            keys,
        },
    ) in groups
    {
        let policy = user.as_ref().and_then(|k| k.get_raw_value(&clsid).ok());
        let ours = policy.as_ref().is_some_and(|v| v == &MARKER.to_reg_value());
        let external = (!ours && policy.is_some())
            || machine
                .as_ref()
                .is_some_and(|k| k.get_raw_value(&clsid).is_ok());
        if name.is_empty() {
            name = hkcr
                .open_subkey(format!(r"CLSID\{clsid}"))
                .map(|k| text(&k, ""))
                .unwrap_or_default();
            if name.is_empty() || name.starts_with('@') {
                name = clsid.clone();
            }
        }
        let critical = keys.iter().any(|k| backup::critical_handler(&k.path));
        let (target, mut state, mut reason) = inspect_com(&clsid);
        if external {
            state = "disabled";
            reason = "Заблокировано Windows или другой программой. Измените в исходных настройках.";
        } else if ours {
            state = "disabled";
            reason = "Отключено в Space Cleaner для всех меню пользователя";
        } else if critical {
            reason = "Системная команда Проводника защищена от изменений.";
        }
        let mut entry = Entry {
            id: String::new(),
            name,
            scope: scopes.join(", "),
            target,
            kind: "com",
            state,
            detail: reason.into(),
            registry: location(&keys),
            clsid: Some(clsid),
            machine: keys.iter().any(|r| r.machine),
            count: keys.len(),
            can_toggle: !external && (!critical || ours),
            can_remove: !external
                && !keys.is_empty()
                && keys
                    .iter()
                    .all(|k| k.fingerprint.is_some() && k.valid(true)),
            keys,
        };
        entry.id = id_for(("handler", &entry));
        entries.push(entry);
    }
}

fn inventory() -> Result<Vec<Entry>, String> {
    let hkcr = RegKey::predef(HKEY_CLASSES_ROOT);
    if hkcr.open_subkey("Directory").is_err() {
        return Err("Не удалось прочитать реестр контекстного меню.".into());
    }
    let mut scopes: Vec<_> = SCOPES
        .iter()
        .map(|&(class, scope)| (class.to_owned(), scope.to_owned()))
        .collect();
    if let Ok(associations) = hkcr.open_subkey("SystemFileAssociations") {
        for name in associations.enum_keys().flatten() {
            if !name.contains(['\\', '\0', '\u{fffd}']) {
                scopes.push((
                    format!(r"SystemFileAssociations\{name}"),
                    format!("Тип файла · {name}"),
                ));
            }
        }
    }
    let mut entries = Vec::new();
    for (class, scope) in &scopes {
        commands(false, class, scope, &mut entries);
        commands(true, class, scope, &mut entries);
    }
    handlers(&scopes, &mut entries);
    entries.sort_by_cached_key(|e| {
        (
            match e.state {
                "broken" => 0,
                "disabled" => 1,
                "unknown" => 2,
                _ => 3,
            },
            e.name.to_lowercase(),
        )
    });
    Ok(entries)
}

pub fn menu() -> Result<Value, String> {
    serde_json::to_value(inventory()?).map_err(|e| e.to_string())
}

fn validate_marker(current: io::Result<winreg::RegValue>, disabled: bool) -> io::Result<()> {
    // Never replace an existing value or remove another tool's policy.
    match (disabled, current) {
        (true, Err(e)) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        (false, Ok(value)) if value == MARKER.to_reg_value() => Ok(()),
        (_, Err(e)) => Err(e),
        _ => Err(io::Error::other(STALE)),
    }
}

fn change_marker(key: RegKey, name: &str, disabled: bool) -> io::Result<()> {
    validate_marker(key.get_raw_value(name), disabled)?;
    if disabled {
        key.set_value(name, &MARKER)
    } else {
        key.delete_value(name)
    }
}

fn change_com(clsid: &str, disabled: bool) -> io::Result<()> {
    let flags = KEY_QUERY_VALUE | KEY_SET_VALUE;
    let root = hive(false);
    let key = if disabled {
        root.create_subkey_with_flags(BLOCKED, flags)?.0
    } else {
        root.open_subkey_with_flags(BLOCKED, flags)?
    };
    change_marker(key, clsid, disabled)
}

fn apply(item: Entry, disabled: bool) -> io::Result<()> {
    if let Some(clsid) = item.clsid {
        change_com(&clsid, disabled)?;
    } else {
        let reg = &item.keys[0];
        let key = hive(reg.machine).open_subkey_with_options_flags(
            &reg.path,
            REG_OPTION_OPEN_LINK,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
        )?;
        if key.get_raw_value("SymbolicLinkValue").is_ok() {
            return Err(io::Error::other(STALE));
        }
        change_marker(key, LEGACY, disabled)?;
    }
    Ok(())
}

fn may_change(state: &str, disabled: bool) -> bool {
    matches!(
        (state, disabled),
        ("broken" | "ok" | "unknown", true) | ("disabled", false)
    )
}

pub fn set_disabled(id: &str, disabled: bool) -> Result<String, String> {
    let item = inventory()?
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or(STALE)?;
    if !item.can_toggle || !may_change(item.state, disabled) {
        return Err(STALE.into());
    }
    apply(item, disabled).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => {
            "Доступ запрещён. Для системных пунктов могут потребоваться права администратора."
                .to_owned()
        }
        _ => format!("Не удалось изменить запись. {e}"),
    })?;
    notify();
    let status = if disabled {
        "Пункт отключён."
    } else {
        "Отключение отменено."
    };
    Ok(format!(
        "{status} Может потребоваться перезапуск Проводника."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggle_remove_and_restore_in_private_application_hive() {
        let dir = std::env::temp_dir().join(format!("space-cleaner-hive-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let test_dir = dir.clone();
        let result = std::thread::spawn(move || {
            let root = RegKey::load_app_key(test_dir.join("fixture.dat"), true).unwrap();
            let user = root.create_subkey("User").unwrap().0;
            let machine = root.create_subkey("Machine").unwrap().0;
            TEST_HIVE.with(|fixture| assert!(fixture.set(root).is_ok()));
            let backups = test_dir.join("snapshots");
            let verb = r"Software\Classes\Directory\shell\Example";
            let command = format!(r"{verb}\command");
            let launch = r#""C:\SpaceCleanerFixture\missing.exe" "%1""#;
            user.create_subkey(&command)
                .unwrap()
                .0
                .set_value("", &launch)
                .unwrap();
            let find = |name: &str| inventory().unwrap().into_iter().find(|r| r.name == name);
            let item = find("Example").unwrap();
            set_disabled(&item.id, true).unwrap();
            assert!(remove_menu(&item.id, &backups).is_err()); // obsolete selection
            let disabled = find("Example").unwrap();
            assert_eq!(disabled.state, "disabled");
            set_disabled(&disabled.id, false).unwrap();
            remove_menu(&find("Example").unwrap().id, &backups).unwrap();
            assert!(user.open_subkey(verb).is_err());
            assert!(find("Example").is_none());
            let saved = menu_backups(&backups).unwrap();
            let token = saved[0]["id"].as_str().unwrap();
            let backup = fs::read_dir(&backups)
                .unwrap()
                .next()
                .unwrap()
                .unwrap()
                .path();
            let data = fs::read(&backup).unwrap();
            fs::write(&backup, b"{}").unwrap();
            assert!(restore_menu(token, &backups).is_err());
            assert!(user.open_subkey(verb).is_err());
            fs::write(&backup, data).unwrap();
            restore_menu(token, &backups).unwrap();
            assert_eq!(
                user.open_subkey(&command)
                    .unwrap()
                    .get_value::<String, _>("")
                    .unwrap(),
                launch
            );
            assert!(!backup.exists());

            let clsid = "{845B2FA0-86A5-410C-B462-5CA260F67041}";
            let a = r"Software\Classes\*\shellex\ContextMenuHandlers\Fixture";
            let b = r"Software\Classes\Folder\shellex\ContextMenuHandlers\Fixture";
            user.create_subkey(a)
                .unwrap()
                .0
                .set_value("", &clsid)
                .unwrap();
            machine
                .create_subkey(b)
                .unwrap()
                .0
                .set_value("", &clsid)
                .unwrap();
            let group = find("Fixture").unwrap();
            assert_eq!(group.count, 2);
            set_disabled(&group.id, true).unwrap();
            remove_menu(&find("Fixture").unwrap().id, &backups).unwrap();
            assert!(find("Fixture").is_none());
            assert!(user.open_subkey(a).is_err() && machine.open_subkey(b).is_err());
            assert!(user
                .open_subkey(BLOCKED)
                .unwrap()
                .get_raw_value(clsid)
                .is_ok());
            let saved = menu_backups(&backups).unwrap();
            restore_menu(saved[0]["id"].as_str().unwrap(), &backups).unwrap();
            let restored = find("Fixture").unwrap();
            assert_eq!(restored.state, "disabled");
            assert_eq!(restored.count, 2);
            set_disabled(&restored.id, false).unwrap();
            assert!(menu_backups(&backups)
                .unwrap()
                .as_array()
                .unwrap()
                .is_empty());
        })
        .join();
        // All application hive handles were closed when the thread exited.
        fs::remove_dir_all(dir).unwrap();
        result.unwrap();
    }

    #[test]
    fn toggle_all_active_entries_and_only_our_own_disabled_entries() {
        for state in ["unknown", "ok", "broken", "disabled"] {
            assert_eq!(may_change(state, true), state != "disabled");
            assert_eq!(may_change(state, false), state == "disabled");
        }
        assert!(protected("Open"));
        assert!(protected("RunAS"));
    }

    #[test]
    fn uncertain_targets_are_never_reported_as_missing() {
        for path in [
            r"relative.exe",
            r"\\server\share\tool.exe",
            r"%1",
            r"D:\%APP%\tool.exe",
        ] {
            assert_eq!(inspect_file(path).0, "unknown");
        }
    }

    #[test]
    fn marker_must_be_absent_to_set_and_ours_to_remove() {
        assert!(validate_marker(Err(io::ErrorKind::NotFound.into()), true).is_ok());
        assert!(validate_marker(Err(io::ErrorKind::PermissionDenied.into()), true).is_err());
        assert!(validate_marker(Ok(MARKER.to_reg_value()), true).is_err());
        assert!(validate_marker(Ok(MARKER.to_reg_value()), false).is_ok());
        for disable in [true, false] {
            assert!(validate_marker(Ok("other".to_reg_value()), disable).is_err());
            assert!(validate_marker(Ok("".to_reg_value()), disable).is_err());
        }
    }

    #[test]
    fn registry_inventory_is_read_only_and_ids_are_stable() {
        let first = inventory().unwrap();
        let next = inventory().unwrap();
        assert!(first.iter().all(|e| next.iter().any(|n| n.id == e.id)));
        assert!(first.iter().all(|e| !e.name.is_empty() && !e.id.is_empty()));
        assert!(set_disabled("an arbitrary registry path", true).is_err());
    }
}
