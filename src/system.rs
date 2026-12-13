//! Native Windows integrations. The web view only gets opaque identifiers.
//! Mutations always enumerate the registry again and match the full action.
mod menu;
mod program_watch;
mod programs;

pub use menu::{menu, menu_backups, remove_menu, restore_menu, set_disabled};
pub use program_watch::watch_programs;
pub use programs::{programs, uninstall};

use std::{
    collections::hash_map::RandomState,
    hash::{BuildHasher, Hash},
    path::Path,
    sync::OnceLock,
};
use windows_sys::Win32::{
    Storage::FileSystem::GetDriveTypeW, System::Environment::ExpandEnvironmentStringsW,
};
use winreg::{enums::*, RegKey};

fn stale_record() -> &'static str {
    tr!(
        "Запись изменилась или исчезла. Обновите список и повторите действие.",
        "This entry changed or disappeared. Refresh the list and try again."
    )
}

fn id_for(data: impl Hash) -> String {
    static HASH: OnceLock<RandomState> = OnceLock::new();
    format!("{:016x}", HASH.get_or_init(RandomState::new).hash_one(data))
}

fn text(key: &RegKey, name: &str) -> String {
    key.get_value::<String, _>(name)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn is_guid(s: &str) -> bool {
    s.len() == 38
        && s.bytes().enumerate().all(|(i, b)| match i {
            0 => b == b'{',
            37 => b == b'}',
            9 | 14 | 19 | 24 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

// Reject malformed registry strings instead of truncating or launching a path
// containing a replacement character introduced by a lossy UTF-16 conversion.
fn expand(s: &str) -> Option<String> {
    if s.contains(['\0', '\n', '\r', '\u{fffd}']) {
        return None;
    }
    if !s.contains('%') {
        return Some(s.to_owned());
    }
    let input: Vec<u16> = s.encode_utf16().chain([0]).collect();
    // SAFETY: input is NUL-terminated. Both calls pass the actual output capacity.
    let len = unsafe { ExpandEnvironmentStringsW(input.as_ptr(), std::ptr::null_mut(), 0) };
    if !(1..=32768).contains(&len) {
        return None;
    }
    let mut buffer = vec![0; len as usize];
    let written = unsafe { ExpandEnvironmentStringsW(input.as_ptr(), buffer.as_mut_ptr(), len) };
    if !(1..=len).contains(&written) {
        return None;
    }
    String::from_utf16(&buffer[..written as usize - 1]).ok()
}

// Parse only a plain executable and its argument tail. Never look up a binary
// in PATH, interpret shell syntax, or mistake an executable argument for it.
fn split_exe(command: &str) -> Option<(&str, &str)> {
    let command = command.trim();
    let (binary, tail) = if let Some(rest) = command.strip_prefix('"') {
        rest.split_once('"')?
    } else {
        let end = command.to_ascii_lowercase().find(".exe")? + 4;
        command.split_at(end)
    };
    if !tail.is_empty() && !tail.starts_with([' ', '\t']) {
        return None;
    }
    if !binary.to_ascii_lowercase().ends_with(".exe") || binary.contains('"') {
        return None;
    }
    Some((binary, tail.trim()))
}

fn local_path(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.len() > 3
        && bytes[0].is_ascii_alphabetic()
        && &bytes[1..3] == b":\\"
        && !s[3..].contains([':', '%', '"', '/', '|', '?', '*', '<', '>', '\u{fffd}'])
        && !s.chars().any(char::is_control)
        && !s[3..]
            .split('\\')
            .any(|p| p.is_empty() || p.ends_with(['.', ' ']))
}

fn on_fixed_drive(path: &str) -> bool {
    if !local_path(path) {
        return false;
    }
    let root = [path.as_bytes()[0] as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: root is a NUL-terminated drive root, for example C:\.
    unsafe {
        GetDriveTypeW(root.as_ptr()) == 3 /* DRIVE_FIXED */
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untrusted_command_lines() {
        assert_eq!(
            split_exe(r#""C:\Apps\Пример 1\remove.exe" /u "some args""#),
            Some((r"C:\Apps\Пример 1\remove.exe", r#"/u "some args""#))
        );
        assert_eq!(
            split_exe(r"C:\My App\Remove.EXE /u"),
            Some((r"C:\My App\Remove.EXE", "/u"))
        );
        assert_eq!(split_exe(r#""C:\a\b.exe"junk"#), None);
        assert_eq!(split_exe(r"C:\a\b.exe.ps1"), None);
        assert_eq!(split_exe(r#""C:\a\b.exe"#), None);
        assert!(local_path(r"D:\Folder with spaces\файл.exe"));
        for path in [
            r"\\server\share\file.exe",
            r"C:relative.exe",
            r"\\?\C:\file.exe",
            r"C:\folder\..\file.exe",
            r"C:\file:s.exe",
            r"C:\%UNSET%\foo.exe",
            r"app.exe",
        ] {
            assert!(!local_path(path), "{path}");
        }
        assert!(expand("file.exe\0other.exe").is_none());
    }
}
