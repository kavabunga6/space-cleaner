//! An exact registration snapshot is synced to disk before deletion. Its
//! digest lives in the same security boundary as the removed registration.
//! Disk files are never trusted to select a registry location by themselves.
use super::*;
use serde::Deserialize;
use serde_json::json;
use std::{
    io::{Read, Write},
    time::{SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use winreg::RegValue;

const VAULT: &str = r"Software\SpaceCleaner\MenuBackups";
const LIMIT: usize = 8 * 1024 * 1024;
fn invalid_backup() -> &'static str {
    tr!(
        "Копия повреждена или содержит неподдерживаемые данные.",
        "The backup is damaged or contains unsupported data."
    )
}
fn restore_conflict() -> &'static str {
    tr!(
        "Пункт уже существует. Восстановление отменено, чтобы не перезаписать изменения.",
        "This entry already exists. Restore canceled to avoid overwriting changes."
    )
}

#[derive(Serialize, Deserialize, Hash)]
pub(super) struct Registration {
    pub machine: bool,
    pub path: String,
    #[serde(skip)]
    pub fingerprint: Option<String>,
}

impl Registration {
    pub fn new(machine: bool, path: String) -> Self {
        let fingerprint = snapshot(machine, &path, false, 0).ok().map(id_for);
        Self {
            machine,
            path,
            fingerprint,
        }
    }

    pub(super) fn parts(&self, com: bool) -> Option<(&str, &str)> {
        let path = self.path.strip_prefix(r"Software\Classes\")?;
        let sep = if com {
            r"\shellex\ContextMenuHandlers\"
        } else {
            r"\shell\"
        };
        path.rsplit_once(sep)
    }

    pub(super) fn valid(&self, com: bool) -> bool {
        let Some((class, leaf)) = self.parts(com) else {
            return false;
        };
        let allowed = SCOPES.iter().any(|(s, _)| *s == class)
            || class
                .strip_prefix(r"SystemFileAssociations\")
                .is_some_and(component);
        allowed
            && component(leaf)
            && if com {
                !critical_handler(&self.path)
            } else {
                !protected(leaf)
            }
    }
}

pub(super) fn critical_handler(path: &str) -> bool {
    matches!(
        path.rsplit('\\')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str(),
        "new" | "open with" | "openwith" | "sendto"
    )
}

fn component(s: &str) -> bool {
    !s.is_empty() && !matches!(s, "." | "..") && !s.contains(['\\', '/', '\0', '\u{fffd}'])
}

#[derive(Serialize, Deserialize, Hash, Default, PartialEq)]
struct Tree {
    values: BTreeMap<String, (u32, Vec<u8>)>,
    children: BTreeMap<String, Tree>,
}

fn value_type(n: u32) -> io::Result<RegType> {
    match n {
        0 => Ok(REG_NONE),
        1 => Ok(REG_SZ),
        2 => Ok(REG_EXPAND_SZ),
        3 => Ok(REG_BINARY),
        4 => Ok(REG_DWORD),
        5 => Ok(REG_DWORD_BIG_ENDIAN),
        7 => Ok(REG_MULTI_SZ),
        11 => Ok(REG_QWORD),
        _ => Err(io::Error::other(invalid_backup())), // Never recreate registry links.
    }
}

fn snapshot(machine: bool, path: &str, deleting: bool, depth: u8) -> io::Result<Tree> {
    if depth > 16 {
        return Err(io::Error::other(invalid_backup()));
    }
    let root = hive(machine);
    const DELETE: u32 = 0x10000;
    let rights = if deleting {
        KEY_READ | DELETE
    } else {
        KEY_READ
    };
    let key = root.open_subkey_with_options_flags(path, REG_OPTION_OPEN_LINK, rights)?;
    if deleting {
        let (parent, _) = path
            .rsplit_once('\\')
            .ok_or_else(|| io::Error::other(invalid_backup()))?;
        root.open_subkey_with_flags(parent, KEY_CREATE_SUB_KEY)?;
    }
    let mut tree = Tree::default();
    for pair in key.enum_values() {
        let (name, value) = pair?;
        if name.contains(['\0', '\u{fffd}']) || name.eq_ignore_ascii_case("SymbolicLinkValue") {
            return Err(io::Error::other(invalid_backup()));
        }
        let ty = value.vtype as u32;
        value_type(ty)?;
        tree.values.insert(name, (ty, value.bytes));
    }
    for child in key.enum_keys() {
        let name = child?;
        if !component(&name) {
            return Err(io::Error::other(invalid_backup()));
        }
        let sub = snapshot(machine, &format!(r"{path}\{name}"), deleting, depth + 1)?;
        tree.children.insert(name, sub);
    }
    Ok(tree)
}

impl Tree {
    fn remove(&self, machine: bool, path: &str) -> io::Result<()> {
        for (name, child) in &self.children {
            child.remove(machine, &format!(r"{path}\{name}"))?;
        }
        // Never delete a newly appeared subkey or a changed value.
        let current = snapshot(machine, path, false, 0)?;
        if !current.children.is_empty() || current.values != self.values {
            return Err(io::Error::other(stale_record()));
        }
        hive(machine).delete_subkey(path)
    }

    // A previous attempt can leave a subset of the original tree. Resume only
    // if every remaining value and child still matches its captured version.
    fn includes(&self, current: &Tree) -> bool {
        current
            .values
            .iter()
            .all(|(k, v)| self.values.get(k) == Some(v))
            && current
                .children
                .iter()
                .all(|(k, c)| self.children.get(k).is_some_and(|tree| tree.includes(c)))
    }

    fn check(&self, machine: bool, path: &str) -> io::Result<()> {
        match snapshot(machine, path, false, 0) {
            Ok(existing) if self.includes(&existing) => Ok(()),
            Ok(_) => Err(io::Error::other(restore_conflict())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn restore(&self, machine: bool, path: &str) -> io::Result<()> {
        if snapshot(machine, path, false, 0)
            .as_ref()
            .is_ok_and(|tree| tree == self)
        {
            return Ok(());
        }
        self.check(machine, path)?;
        let (key, _) =
            hive(machine).create_subkey_with_flags(path, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
        for (name, (ty, data)) in &self.values {
            if name.contains('\0') {
                return Err(io::Error::other(invalid_backup()));
            }
            let value = RegValue {
                vtype: value_type(*ty)?,
                bytes: data.clone(),
            };
            match key.get_raw_value(name) {
                Ok(v) if v == value => (),
                Ok(_) => return Err(io::Error::other(restore_conflict())),
                Err(e) if e.kind() == io::ErrorKind::NotFound => key.set_raw_value(name, &value)?,
                Err(e) => return Err(e),
            }
        }
        for (name, child) in &self.children {
            if !component(name) {
                return Err(io::Error::other(invalid_backup()));
            }
            child.restore(machine, &format!(r"{path}\{name}"))?;
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Backup {
    name: String,
    scope: String,
    target: String,
    clsid: Option<String>,
    disabled: bool,
    keys: Vec<Registration>,
    trees: Vec<Tree>,
}

impl Backup {
    fn valid(&self, machine: bool) -> bool {
        !self.keys.is_empty()
            && self.keys.len() == self.trees.len()
            && self.keys.iter().any(|r| r.machine) == machine
            && self.clsid.as_deref().map_or(self.keys.len() == 1, is_guid)
            && self.keys.iter().all(|r| r.valid(self.clsid.is_some()))
    }

    fn summary(&self, id: &str, machine: bool) -> Value {
        let detail = if self.disabled {
            tr!(
                "До удаления пункт был отключён",
                "The entry was disabled before removal"
            )
        } else {
            tr!(
                "До удаления пункт был включён",
                "The entry was enabled before removal"
            )
        };
        json!({
            "id": id, "name": self.name, "target": self.target,
            "scope": display_scope(&self.keys, self.clsid.is_some(), &self.scope),
            "registry": location(&self.keys),
            "kind": if self.clsid.is_some() { "com" } else { "command" },
            "machine": machine, "count": self.keys.len(), "disabled": self.disabled,
            "detail": detail
        })
    }
}

fn digest(data: &[u8]) -> io::Result<RegValue> {
    if data.len() > LIMIT {
        return Err(io::Error::other(invalid_backup()));
    }
    let mut bytes = vec![0u8; 32];
    // SAFETY: SHA-256 has a 32-byte digest. Both slice capacities are explicit.
    let code = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            data.as_ptr(),
            data.len() as u32,
            bytes.as_mut_ptr(),
            32,
        )
    };
    if code < 0 {
        return Err(io::Error::other(tr!(
            "Не удалось вычислить контрольную сумму.",
            "Could not calculate the checksum."
        )));
    }
    Ok(RegValue {
        vtype: REG_BINARY,
        bytes,
    })
}

fn path_for(dir: &Path, id: &str) -> io::Result<std::path::PathBuf> {
    if id.len() != 16 || !id.bytes().all(|v| v.is_ascii_hexdigit()) {
        return Err(io::Error::other(stale_record()));
    }
    Ok(dir.join(format!("{id}.json")))
}

fn read(dir: &Path, id: &str, machine: bool, seal: &RegValue) -> io::Result<Backup> {
    let path = path_for(dir, id)?;
    if !path.symlink_metadata()?.is_file() {
        return Err(io::Error::other(invalid_backup()));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if seal.vtype != REG_BINARY
        || !(32..=33).contains(&seal.bytes.len())
        || digest(&bytes)?.bytes != seal.bytes[..32]
    {
        return Err(io::Error::other(invalid_backup()));
    }
    let backup: Backup = serde_json::from_slice(&bytes)?;
    if !backup.valid(machine) {
        return Err(io::Error::other(invalid_backup()));
    }
    Ok(backup)
}

fn persist(dir: &Path, backup: &Backup, machine: bool) -> io::Result<(RegKey, String, RegValue)> {
    if !backup.valid(machine) {
        return Err(io::Error::other(invalid_backup()));
    }
    let data = serde_json::to_vec(backup)?;
    let mut seal = digest(&data)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let id = id_for((now, &seal.bytes));
    let (vault, _) =
        hive(machine).create_subkey_with_flags(VAULT, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
    validate_marker(vault.get_raw_value(&id), true)?;
    fs::create_dir_all(dir)?;
    let mut file = fs::File::create_new(path_for(dir, &id)?)?;
    file.write_all(&data)?;
    file.sync_all()?;
    drop(file);
    read(dir, &id, machine, &seal)?;
    // The extra byte marks an unfinished operation that may be resumed.
    seal.bytes.push(1);
    vault.set_raw_value(&id, &seal)?;
    Ok((vault, id, seal))
}

fn error(e: io::Error) -> String {
    if e.kind() == io::ErrorKind::PermissionDenied {
        tr!(
            "Доступ запрещён. Для системных пунктов могут потребоваться права администратора.",
            "Access denied. System entries may require administrator privileges."
        )
        .into()
    } else {
        tr_format!("Операция отменена. {e}", "Operation canceled. {e}")
    }
}

fn remove(item: Entry, dir: &Path) -> io::Result<()> {
    let mut trees = Vec::new();
    for r in &item.keys {
        let tree = snapshot(r.machine, &r.path, true, 0)?;
        if Some(id_for(&tree)) != r.fingerprint {
            return Err(io::Error::other(stale_record()));
        }
        trees.push(tree);
    }
    let backup = Backup {
        name: item.name,
        scope: item.scope,
        target: item.target,
        clsid: item.clsid,
        disabled: item.state == "disabled",
        keys: item.keys,
        trees,
    };
    let (vault, id, mut seal) = persist(dir, &backup, item.machine)?;
    let remove_all = || -> io::Result<()> {
        for (r, tree) in backup.keys.iter().zip(&backup.trees) {
            tree.remove(r.machine, &r.path)?;
        }
        // The per-user COM block applies beyond the registrations we found.
        // Never re-enable unrelated menus as a side effect of removal.
        Ok(())
    };
    if let Err(e) = remove_all() {
        let mut complete = true;
        for (r, tree) in backup.keys.iter().zip(&backup.trees) {
            complete &= tree.restore(r.machine, &r.path).is_ok();
        }
        if !complete {
            return Err(io::Error::other(tr_format!(
                "Удаление прервано. Восстановите оставшиеся записи из копии. {e}",
                "Removal interrupted. Restore the remaining entries from the backup. {e}"
            )));
        }
        vault.delete_value(&id)?;
        let _ = fs::remove_file(path_for(dir, &id)?);
        return Err(e);
    }
    seal.bytes.truncate(32);
    vault.set_raw_value(id, &seal)
}

pub fn remove_menu(id: &str, backups: &Path) -> Result<String, String> {
    let item = inventory()?
        .into_iter()
        .find(|r| r.id == id)
        .ok_or(stale_record())?;
    if !item.can_remove {
        return Err(tr!(
            "Пункт защищён или его нельзя сохранить целиком.",
            "The entry is protected or cannot be backed up in full."
        )
        .into());
    }
    remove(item, backups).map_err(error)?;
    notify();
    Ok(tr!(
        "Пункт удалён. Резервная копия доступна в разделе удалённых.",
        "Entry removed. Its backup is available under Removed."
    )
    .into())
}

pub fn menu_backups(backups: &Path) -> Result<Value, String> {
    let mut entries = Vec::new();
    for machine in [false, true] {
        let vault = match hive(machine).open_subkey(VAULT) {
            Ok(key) => key,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(error(e)),
        };
        for (id, seal) in vault.enum_values().flatten() {
            if let Ok(backup) = read(backups, &id, machine, &seal) {
                let token = id_for(("restore", machine, &id, &seal.bytes));
                entries.push(backup.summary(&token, machine));
            }
        }
    }
    Ok(Value::Array(entries))
}

fn restore(token: &str, dir: &Path) -> io::Result<()> {
    for machine in [false, true] {
        let vault = match hive(machine).open_subkey(VAULT) {
            Ok(value) => value,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let Some((id, mut seal)) = vault
            .enum_values()
            .flatten()
            .find(|(id, seal)| id_for(("restore", machine, id, &seal.bytes)) == token)
        else {
            continue;
        };
        drop(vault);
        let backup = read(dir, &id, machine, &seal)?;
        let vault = hive(machine).open_subkey_with_flags(VAULT, KEY_QUERY_VALUE | KEY_SET_VALUE)?;
        if vault.get_raw_value(&id)? != seal {
            return Err(io::Error::other(stale_record()));
        }
        for (r, tree) in backup.keys.iter().zip(&backup.trees) {
            if seal.bytes.len() == 32
                && !hive(r.machine)
                    .open_subkey(&r.path)
                    .is_err_and(|e| e.kind() == io::ErrorKind::NotFound)
            {
                return Err(io::Error::other(restore_conflict()));
            }
            tree.check(r.machine, &r.path)?;
        }
        if seal.bytes.len() == 32 {
            seal.bytes.push(1);
            vault.set_raw_value(&id, &seal)?;
        }
        if let Some(clsid) = backup.clsid.as_deref().filter(|_| backup.disabled) {
            let ours = hive(false)
                .open_subkey(BLOCKED)
                .and_then(|k| k.get_raw_value(clsid))
                .is_ok_and(|v| v == MARKER.to_reg_value());
            if !ours {
                change_com(clsid, true)?;
            }
        }
        for (r, tree) in backup.keys.iter().zip(&backup.trees) {
            tree.restore(r.machine, &r.path)?;
        }
        vault.delete_value(&id)?;
        let _ = fs::remove_file(path_for(dir, &id)?);
        return Ok(());
    }
    Err(io::Error::other(stale_record()))
}

pub fn restore_menu(id: &str, backups: &Path) -> Result<String, String> {
    restore(id, backups).map_err(error)?;
    notify();
    Ok(tr!(
        "Пункт восстановлен. Может потребоваться перезапуск Проводника.",
        "Entry restored. You may need to restart File Explorer."
    )
    .into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registration(path: &str) -> Registration {
        Registration {
            machine: true,
            path: path.into(),
            fingerprint: None,
        }
    }

    #[test]
    fn restore_addresses_are_restricted_to_menu_registrations() {
        assert!(registration(r"Software\Classes\Directory\Background\shell\MyApp").valid(false));
        assert!(
            registration(r"Software\Classes\SystemFileAssociations\.tar\shell\MyApp").valid(false)
        );
        assert!(registration(r"Software\Classes\*\shellex\ContextMenuHandlers\MyApp").valid(true));
        for path in [
            r"Software\Classes\Directory\shell\Open",
            r"Software\Classes\Folder\shell\edit",
            r"Software\Classes\Drive\shell\verb\command",
            r"Software\Classes\*\shellex\ContextMenuHandlers\New",
            r"Software\Classes\CLSID\{12345678-ABCD-EF01-2345-678901234567}\InprocServer32",
            r"Software\Classes\SystemFileAssociations\other\branch\shell\MyApp",
        ] {
            assert!(
                !registration(path).valid(false) && !registration(path).valid(true),
                "{path}"
            );
        }
        assert!(path_for(Path::new("."), r"..\invalid").is_err());
        assert!(value_type(REG_LINK as u32).is_err());
    }

    #[test]
    fn multi_scope_backup_round_trips_raw_registry_values() {
        let mut tree = Tree::default();
        tree.values.insert(String::new(), (3, vec![255, 0, 124, 3]));
        tree.children.insert("child".into(), Tree::default());
        let backup = Backup {
            name: "Тест".into(),
            scope: "Папки и файлы".into(),
            target: "test.dll".into(),
            clsid: Some("{12345678-ABCD-EF01-2345-678901234567}".into()),
            disabled: true,
            keys: vec![
                registration(r"Software\Classes\*\shellex\ContextMenuHandlers\Demo"),
                registration(r"Software\Classes\Folder\shellex\ContextMenuHandlers\Demo"),
            ],
            trees: vec![tree, Tree::default()],
        };
        let mut bytes = serde_json::to_vec(&backup).unwrap();
        let seal = digest(&bytes).unwrap();
        assert_eq!(seal.bytes.len(), 32);
        let unsealed: Backup = serde_json::from_slice(&bytes).unwrap();
        assert!(unsealed.valid(true));
        assert!(!unsealed.valid(false));
        assert_eq!(unsealed.trees[0].values[""].1, [255, 0, 124, 3]);
        assert_eq!(unsealed.trees[0].children.len(), 1);
        bytes.push(b' ');
        assert_ne!(digest(&bytes).unwrap(), seal);
    }

    #[test]
    fn read_only_inventory_matches_menu_snapshot() {
        let entries = inventory().unwrap();
        let mut count = 0;
        for item in entries.iter().filter(|e| e.can_remove) {
            for r in &item.keys {
                let tree = snapshot(r.machine, &r.path, false, 0).unwrap();
                assert_eq!(r.fingerprint, Some(id_for(&tree)));
                count += 1;
            }
        }
        println!(
            "{} entries, {} toggleable, {} removable, {count} registration snapshots checked",
            entries.len(),
            entries.iter().filter(|r| r.can_toggle).count(),
            entries.iter().filter(|r| r.can_remove).count()
        );
    }
}
