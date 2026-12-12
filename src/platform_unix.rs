pub use crate::volumes::drives;
use std::path::{Path, PathBuf};

pub fn home() -> Option<String> {
    let path = std::env::home_dir()?.canonicalize().ok()?;
    (path.is_dir() && path.parent().is_some())
        .then(|| path.into_os_string().into_string().ok())
        .flatten()
}

pub fn data_dir() -> Result<PathBuf, String> {
    let home = std::env::home_dir().ok_or("Недоступна домашняя папка.")?;
    #[cfg(target_os = "linux")]
    let dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(".config"))
        .join("space-cleaner");
    #[cfg(target_os = "macos")]
    let dir = home.join("Library/Application Support/SpaceCleaner");
    Ok(dir)
}

pub fn pick(_: isize) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    let chosen = rfd::FileDialog::new()
        .set_title("Выберите папку для анализа")
        .pick_folder();
    #[cfg(target_os = "linux")]
    let chosen = on_main(|| {
        use gtk::{prelude::*, FileChooserAction, FileChooserDialog, ResponseType};
        let dialog = FileChooserDialog::with_buttons(
            Some("Выберите папку для анализа"),
            parent_window().as_ref(),
            FileChooserAction::SelectFolder,
            &[
                ("Отмена", ResponseType::Cancel),
                ("Открыть", ResponseType::Accept),
            ],
        );
        dialog.set_modal(true);
        dialog.set_local_only(true);
        let path = (dialog.run() == ResponseType::Accept)
            .then(|| dialog.filename())
            .flatten();
        dialog.close();
        path
    })?;
    chosen
        .map(|p| {
            p.canonicalize()
                .map_err(|e| e.to_string())?
                .into_os_string()
                .into_string()
                .map_err(|_| "Имя папки не в UTF-8.".to_string())
        })
        .transpose()
}

#[cfg(target_os = "linux")]
fn parent_window() -> Option<gtk::Window> {
    use gtk::prelude::*;
    gtk::Window::list_toplevels()
        .into_iter()
        .filter_map(|w| w.downcast::<gtk::Window>().ok())
        .find(|w| w.is_active())
}

// IPC runs on worker threads. GTK objects only live on the GTK event loop.
#[cfg(target_os = "linux")]
fn on_main<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    gtk::glib::idle_add_once(move || {
        let _ = tx.send(f());
    });
    rx.recv().map_err(|_| "Окно приложения закрыто.".into())
}

#[cfg(target_os = "macos")]
pub fn reveal(path: &Path) -> Result<(), String> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg("-R")
        .arg(path)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Не удалось показать объект в Finder.".into())
    }
}

#[cfg(target_os = "linux")]
pub fn reveal(path: &Path) -> Result<(), String> {
    use gtk::gio::{self, prelude::*};
    let uri = gio::File::for_path(path).uri();
    if let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>) {
        let params = (vec![uri.to_string()], "").to_variant();
        if bus
            .call_sync(
                Some("org.freedesktop.FileManager1"),
                "/org/freedesktop/FileManager1",
                "org.freedesktop.FileManager1",
                "ShowItems",
                Some(&params),
                None,
                gio::DBusCallFlags::NONE,
                2200,
                None::<&gio::Cancellable>,
            )
            .is_ok()
        {
            return Ok(());
        }
    }
    // Some lightweight file managers can only open the surrounding directory.
    let folder = path
        .parent()
        .ok_or("Не удалось найти родительскую папку.")?;
    if !folder.is_dir() {
        return Err("Папка больше не существует.".into());
    }
    gio::AppInfo::launch_default_for_uri(
        &gio::File::for_path(folder).uri(),
        None::<&gio::AppLaunchContext>,
    )
    .map_err(|e| e.to_string())
}

pub fn alert(message: &str) {
    eprintln!("{message}");
    #[cfg(target_os = "macos")]
    rfd::MessageDialog::new()
        .set_title("Space Cleaner")
        .set_description(message)
        .set_level(rfd::MessageLevel::Error)
        .show();
}
