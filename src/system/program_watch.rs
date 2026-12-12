//! Watch the same registrations as the program list. An uninstaller can exit
//! before another process has finished changing the registry.
use super::programs::UNINSTALL;
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    ptr::null,
    thread,
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{ERROR_SUCCESS, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Registry::{RegNotifyChangeKeyValue, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME},
        Threading::{CreateEventW, WaitForMultipleObjects, INFINITE},
    },
};
use winreg::{enums::*, RegKey};

struct Watch {
    // Close the key (cancelling the notification) before closing the event.
    _key: RegKey,
    event: OwnedHandle,
}

fn subscribe(key: RegKey) -> Option<Watch> {
    // SAFETY: unnamed event with default security and no other owner.
    let handle = unsafe { CreateEventW(null(), 0, 0, null()) };
    if handle.is_null() {
        return None;
    }
    let event = unsafe { OwnedHandle::from_raw_handle(handle) };
    // SAFETY: key and event are kept alive on the same thread while waiting.
    let result = unsafe {
        RegNotifyChangeKeyValue(
            key.raw_handle(),
            1,
            REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
            handle,
            1,
        )
    };
    (result == ERROR_SUCCESS).then_some(Watch { _key: key, event })
}

fn registrations() -> Vec<Watch> {
    let mut watches = Vec::with_capacity(4);
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        for view in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            if let Some(watch) = RegKey::predef(root)
                .open_subkey_with_flags(UNINSTALL, KEY_NOTIFY | view)
                .ok()
                .and_then(subscribe)
            {
                watches.push(watch);
            }
        }
    }
    watches
}

fn wait(watches: &[Watch], timeout: u32) -> std::io::Result<bool> {
    let events: Vec<_> = watches.iter().map(|w| w.event.as_raw_handle()).collect();
    let count = events.len() as u32;
    // SAFETY: the slice owns all handles until this wait returns.
    match unsafe { WaitForMultipleObjects(count, events.as_ptr(), 0, timeout) } {
        WAIT_TIMEOUT => Ok(false),
        code if (WAIT_OBJECT_0..WAIT_OBJECT_0 + count).contains(&code) => Ok(true),
        _ => Err(std::io::Error::last_os_error()),
    }
}

pub fn watch_programs(changed: impl Fn() -> bool + Send + 'static) {
    const RETRY_MS: u32 = 30_000;
    let _ = thread::Builder::new()
        .name("program-watch".into())
        .spawn(move || {
            let mut watches = registrations();
            loop {
                // Some users have no per-user Uninstall key until the first install.
                let timeout = if watches.len() == 4 {
                    INFINITE
                } else {
                    RETRY_MS
                };
                let dirty = if watches.is_empty() {
                    thread::sleep(Duration::from_millis(RETRY_MS.into()));
                    false
                } else {
                    match wait(&watches, timeout) {
                        Ok(true) => {
                            // Coalesce writes from a single installer and shared WOW64 views.
                            thread::sleep(Duration::from_millis(180));
                            true
                        }
                        Ok(false) => false,
                        Err(_) => {
                            thread::sleep(Duration::from_millis(RETRY_MS.into()));
                            true
                        }
                    }
                };
                // Notifications are one-shot. Re-arm before requesting a fresh list
                // so changes made during enumeration will trigger another refresh.
                let next = registrations();
                // A change can arrive just after the retry timeout. Inspect the
                // old events once more while the replacement watches are active.
                let dirty = dirty
                    || watches.len() != next.len()
                    || (!watches.is_empty() && wait(&watches, 0).unwrap_or(true));
                watches = next;
                if dirty && !changed() {
                    break;
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_repeat_for_nested_updates_and_removal() {
        let dir = std::env::temp_dir().join(format!("space-cleaner-watch-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        {
            let root = RegKey::load_app_key(dir.join("fixture.dat"), true).unwrap();
            let parent = root.create_subkey(UNINSTALL).unwrap().0;
            let app = parent.create_subkey("Example").unwrap().0;
            let arm = || {
                [subscribe(root.open_subkey_with_flags(UNINSTALL, KEY_NOTIFY).unwrap()).unwrap()]
            };
            let first = arm();
            assert!(!wait(&first, 0).unwrap());
            app.set_value("DisplayName", &"Test").unwrap();
            assert!(wait(&first, 2000).unwrap());
            drop(first);
            let second = arm();
            assert!(!wait(&second, 0).unwrap());
            drop(app);
            parent.delete_subkey("Example").unwrap();
            assert!(wait(&second, 2000).unwrap());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
