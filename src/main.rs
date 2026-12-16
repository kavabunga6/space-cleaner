#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[macro_use]
mod i18n;
mod permanent;
#[cfg_attr(unix, path = "platform_unix.rs")]
mod platform;
#[cfg_attr(unix, path = "recycle_unix.rs")]
mod recycle;
mod scan;
mod service;
#[cfg(windows)]
mod system;
#[cfg(unix)]
mod volumes;

// Cleanup intentionally rejects path aliases. On Windows, TEMP can contain
// an 8.3 profile name, and canonicalize adds the verbatim path prefix.
#[cfg(test)]
fn test_temp_dir() -> std::path::PathBuf {
    let path = std::env::temp_dir().canonicalize().unwrap();
    #[cfg(windows)]
    if let Some(full) = path.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        let full = std::path::Path::new(full);
        assert!(full.is_absolute());
        return full.to_owned();
    }
    path
}

use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Theme, WindowBuilder},
};
#[cfg(windows)]
use tao::{
    platform::windows::{IconExtWindows, WindowExtWindows},
    window::Icon,
};
#[cfg(windows)]
use wry::WebViewBuilderExtWindows;
use wry::{WebContext, WebViewBuilder};

#[derive(Deserialize)]
struct Request {
    seq: u64,
    cmd: String,
    args: Value,
}

fn main() {
    i18n::Language::startup().with(launch);
}

fn launch() {
    if let Err(e) = run() {
        #[cfg(windows)]
        let hint = tr!(
            "Проверьте установку Microsoft Edge WebView2 Runtime.",
            "Check that Microsoft Edge WebView2 Runtime is installed."
        );
        #[cfg(target_os = "linux")]
        let hint = tr!(
            "Проверьте графическую сессию, GTK 3 и WebKitGTK 4.1.",
            "Check your desktop session and make sure GTK 3 and WebKitGTK 4.1 are installed."
        );
        #[cfg(target_os = "macos")]
        let hint = tr!(
            "Не удалось создать окно WebKit.",
            "Could not create the WebKit window."
        );
        platform::alert(&tr_format!(
            "Не удалось открыть приложение. {hint}\n\n{e}",
            "Could not open Space Cleaner. {hint}\n\n{e}"
        ));
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA")?)
        .join("SpaceCleaner");
    #[cfg(unix)]
    let dir = platform::data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let event_loop = EventLoopBuilder::<String>::with_user_event().build();
    let mut width = 1340.0_f64;
    let mut height = 854.0_f64;
    if let Some(monitor) = event_loop.primary_monitor() {
        let size = monitor.size().to_logical::<f64>(monitor.scale_factor());
        width = width.min(size.width * 0.94);
        height = height.min(size.height - 108.0);
    }
    let builder = WindowBuilder::new()
        .with_title("Space Cleaner")
        .with_theme(Some(Theme::Dark))
        .with_background_color((14, 17, 22, 255))
        .with_inner_size(LogicalSize::new(width, height))
        .with_min_inner_size(LogicalSize::new(790., 520.));
    #[cfg(windows)]
    let builder = builder.with_window_icon(Icon::from_resource(1, None).ok());
    let window = builder.build(&event_loop)?;

    #[cfg(windows)]
    let owner = window.hwnd();
    #[cfg(unix)]
    let owner = 0;
    let service = Arc::new(service::Service::new(owner, &dir));
    let proxy = event_loop.create_proxy();
    let mut context = WebContext::new(Some(dir.join("WebView")));
    #[cfg(windows)]
    let system_ui = include_str!("../ui/windows.js");
    #[cfg(unix)]
    let system_ui = "";
    let html = include_str!("../ui/index.html")
        .replace("/* STYLE */", include_str!("../ui/style.css"))
        .replace("<!-- LOGO -->", include_str!("../ui/mark.svg"))
        .replace("/* I18N */", include_str!("../ui/i18n.js"))
        .replace("/* APP */", include_str!("../ui/app.js"))
        .replace("/* CLEANUP */", include_str!("../ui/cleanup.js"))
        .replace("/* SYSTEM */", system_ui);
    // NavigateToString reports a data URL on some WebView2 releases. Allow
    // just the embedded initial document and keep the IPC bridge local.
    let first = std::cell::Cell::new(true);
    let builder = WebViewBuilder::new_with_web_context(&mut context)
        .with_background_color((14, 17, 22, 255))
        .with_navigation_handler(move |_| first.replace(false))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_devtools(false)
        .with_hotkeys_zoom(true)
        .with_ipc_handler(move |req| {
            // Allow extended Windows paths including UTF-8 and JSON escaping.
            if req.body().len() > 256 * 1024 {
                return;
            }
            let Ok(Request { seq, cmd, args }) = serde_json::from_str(req.body()) else {
                return;
            };
            let service = service.clone();
            let proxy = proxy.clone();
            std::thread::spawn(move || {
                let payload = match service.request(&cmd, &args) {
                    Ok(value) => json!([seq, value, null]),
                    Err(e) => json!([seq, null, e]),
                };
                let _ = proxy.send_event(format!("window.receive(...{payload})"));
            });
        })
        .with_html(html);
    #[cfg(windows)]
    let builder = builder
        .with_browser_accelerator_keys(false)
        .with_default_context_menus(false);
    #[cfg(any(windows, target_os = "macos"))]
    let webview = builder.build(&window)?;
    #[cfg(target_os = "linux")]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window.default_vbox().ok_or(tr!(
            "Не удалось создать контейнер GTK.",
            "Could not create the GTK container."
        ))?;
        builder.build_gtk(vbox)?
    };
    #[cfg(windows)]
    {
        let changes = event_loop.create_proxy();
        system::watch_programs(move || {
            changes
                .send_event("window.programsChanged?.()".into())
                .is_ok()
        });
    }
    event_loop.run(move |event, _, control| {
        *control = ControlFlow::Wait;
        match event {
            Event::UserEvent(js) => {
                let _ = webview.evaluate_script(&js);
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } if window.id() == window_id => *control = ControlFlow::Exit,
            _ => (),
        }
    })
}
