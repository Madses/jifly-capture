//! "Start with Windows": on by default, so Ctrl+Shift+G works right after a restart. The tray
//! menu turns it off and on; once someone has chosen, that choice is kept.

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

/// Written once autostart was set, so a later "off" is never switched back on.
const DECIDED: &str = "autostart-decided";

#[cfg(target_os = "macos")]
pub const LABEL: &str = "Open at login";
#[cfg(not(target_os = "macos"))]
pub const LABEL: &str = "Start with Windows";

fn remember(app: &AppHandle) {
    if let Ok(dir) = app.path().app_config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(DECIDED), b"");
    }
}

/// Turns it on the first time the app runs. Not in dev builds: they would register themselves.
pub fn on_first_run(app: &AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let decided = app
        .path()
        .app_config_dir()
        .map(|dir| dir.join(DECIDED).exists())
        .unwrap_or(true);
    if !decided && app.autolaunch().enable().is_ok() {
        remember(app);
    }
}

pub fn is_on(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

pub fn set(app: &AppHandle, on: bool) -> Result<(), String> {
    let launcher = app.autolaunch();
    if on {
        launcher.enable()
    } else {
        launcher.disable()
    }
    .map_err(|e| e.to_string())?;
    remember(app);
    Ok(())
}
