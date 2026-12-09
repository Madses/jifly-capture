//! Jifly Capture: a tray app. Ctrl+Shift+G (or the tray icon) dims the screen; drag an area,
//! press Record, then Stop. The recording goes to Jifly and opens in the editor in the browser.

mod autostart;
#[cfg(windows)]
mod capture;
mod upload;

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_opener::OpenerExt;

#[cfg(windows)]
use capture::{Area, Recording};

const SHORTCUT_LABEL: &str = "Ctrl+Shift+G";
/// The record bar's size in logical pixels (see tauri.conf.json).
const BAR_SIZE: (f64, f64) = (300.0, 48.0);

#[derive(Default)]
struct State {
    /// The screen the picker is on.
    screen: Mutex<Option<Screen>>,
    #[cfg(windows)]
    recording: Mutex<Option<Recording>>,
}

#[derive(Clone)]
struct Screen {
    name: String,
    position: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
}

fn err(e: impl ToString) -> String {
    e.to_string()
}

fn window(app: &AppHandle, label: &str) -> Result<WebviewWindow, String> {
    app.get_webview_window(label)
        .ok_or_else(|| format!("The {label} window is missing."))
}

fn is_recording(app: &AppHandle) -> bool {
    #[cfg(windows)]
    {
        app.state::<State>()
            .recording
            .lock()
            .map(|r| r.is_some())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        false
    }
}

/// Covers the screen under the mouse with the picker.
fn open_picker(app: &AppHandle) -> Result<(), String> {
    if is_recording(app) {
        return Ok(());
    }
    let picker = window(app, "picker")?;
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .ok_or("No screen found.")?;
    let screen = Screen {
        name: monitor.name().cloned().unwrap_or_default(),
        position: *monitor.position(),
        size: *monitor.size(),
        scale: monitor.scale_factor(),
    };
    picker.set_position(screen.position).map_err(err)?;
    picker.set_size(screen.size).map_err(err)?;
    *app.state::<State>().screen.lock().map_err(err)? = Some(screen);
    picker.show().map_err(err)?;
    picker.set_focus().map_err(err)?;
    picker.emit("pick", ()).map_err(err)?;
    Ok(())
}

#[tauri::command]
fn cancel_pick(app: AppHandle) -> Result<(), String> {
    window(&app, "picker")?.hide().map_err(err)
}

/// Where the record bar goes: under the area, else above it, else inside its bottom edge.
/// The area is in the screen's pixels: (x, y, width, height).
fn bar_position(screen: &Screen, area: (u32, u32, u32, u32)) -> PhysicalPosition<i32> {
    let w = (BAR_SIZE.0 * screen.scale) as i32;
    let h = (BAR_SIZE.1 * screen.scale) as i32;
    let gap = (10.0 * screen.scale) as i32;
    let (sw, sh) = (screen.size.width as i32, screen.size.height as i32);
    let (ax, ay, aw, ah) = (area.0 as i32, area.1 as i32, area.2 as i32, area.3 as i32);
    let x = (ax + aw - w).clamp(0, (sw - w).max(0));
    let y = if ay + ah + gap + h <= sh {
        ay + ah + gap
    } else if ay - gap - h >= 0 {
        ay - gap - h
    } else {
        (ay + ah - h - gap).max(0)
    };
    PhysicalPosition::new(screen.position.x + x, screen.position.y + y)
}

/// Keeps a window out of screen recordings (our own picker and bar must not be in the video).
/// Returns false on Windows versions that can't (before Windows 10 2004).
#[cfg(windows)]
fn hide_from_capture(window: &WebviewWindow) -> bool {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE,
    };
    window.hwnd().is_ok_and(|hwnd| unsafe {
        // Set fresh each recording: a window shown again while still left out can come out as
        // a black sheet over everything on Windows 10 (the second recording was black).
        let _ = SetWindowDisplayAffinity(HWND(hwnd.0), WDA_NONE);
        SetWindowDisplayAffinity(HWND(hwnd.0), WDA_EXCLUDEFROMCAPTURE).is_ok()
    })
}

/// Undoes `hide_from_capture` once a window is put away.
#[cfg(windows)]
fn show_in_capture(window: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_NONE};
    if let Ok(hwnd) = window.hwnd() {
        let _ = unsafe { SetWindowDisplayAffinity(HWND(hwnd.0), WDA_NONE) };
    }
}

/// Takes the picker off the screen and makes it clickable again for next time.
fn close_picker(app: &AppHandle) {
    if let Ok(picker) = window(app, "picker") {
        let _ = picker.hide();
        let _ = picker.set_ignore_cursor_events(false);
        #[cfg(windows)]
        show_in_capture(&picker);
    }
}

fn temp_video() -> std::path::PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("jifly-capture-{stamp}.mp4"))
}

#[cfg(windows)]
#[tauri::command]
async fn start_recording(app: AppHandle, area: Area) -> Result<(), String> {
    let picker = window(&app, "picker")?;
    let bar = window(&app, "bar")?;
    let screen = app.state::<State>().screen.lock().map_err(err)?.clone();
    let screen = screen.ok_or("Choose an area first.")?;
    eprintln!(
        "[capture] screen {:?} at {:?}, {}x{} scale {}; area {:?}",
        screen.name, screen.position, screen.size.width, screen.size.height, screen.scale, area
    );
    // While recording, the picker stays up to show the area with the rest greyed out. It is left
    // out of the video and lets clicks through. Where Windows can't leave it out, it goes away.
    if hide_from_capture(&picker) {
        picker.set_ignore_cursor_events(true).map_err(err)?;
    } else {
        picker.hide().map_err(err)?;
        // Let the dimmed picker disappear before the first frame.
        tokio_sleep(200).await;
    }

    let path = temp_video();
    let name = Some(screen.name.clone()).filter(|n| !n.is_empty());
    let recording = tauri::async_runtime::spawn_blocking(move || {
        capture::start(name.as_deref(), area, &path).map_err(err)
    })
    .await
    .map_err(err)?
    .inspect_err(|_| close_picker(&app))?;
    *app.state::<State>().recording.lock().map_err(err)? = Some(recording);

    hide_from_capture(&bar);
    bar.set_position(bar_position(
        &screen,
        (area.x, area.y, area.width, area.height),
    ))
    .map_err(err)?;
    bar.show().map_err(err)?;
    bar.emit("recording-started", ()).map_err(err)?;
    Ok(())
}

async fn tokio_sleep(ms: u64) {
    let _ = tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(ms))
    })
    .await;
}

#[cfg(windows)]
#[tauri::command]
async fn stop_recording(app: AppHandle) -> Result<(), String> {
    let recording = app.state::<State>().recording.lock().map_err(err)?.take();
    let recording = recording.ok_or("Nothing is being recorded.")?;
    close_picker(&app);
    let link = tauri::async_runtime::spawn_blocking(move || {
        let path = recording.stop().map_err(err)?;
        let sent = upload::send(&path);
        if sent.is_ok() || !cfg!(debug_assertions) {
            let _ = std::fs::remove_file(&path);
        } else {
            eprintln!("[capture] kept {} ({:?})", path.display(), sent);
        }
        sent
    })
    .await
    .map_err(err)??;
    app.opener().open_url(link, None::<&str>).map_err(err)?;
    let bar = window(&app, "bar")?;
    bar.hide().map_err(err)?;
    show_in_capture(&bar);
    Ok(())
}

#[cfg(not(windows))]
#[tauri::command]
async fn start_recording() -> Result<(), String> {
    Err("Recording isn't available on this system yet.".into())
}

#[cfg(not(windows))]
#[tauri::command]
async fn stop_recording() -> Result<(), String> {
    Err("Recording isn't available on this system yet.".into())
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let record = MenuItem::with_id(
        app,
        "record",
        format!("Record an area\t{SHORTCUT_LABEL}"),
        true,
        None::<&str>,
    )?;
    let start_up = CheckMenuItem::with_id(
        app,
        "autostart",
        autostart::LABEL,
        true,
        autostart::is_on(app),
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit Jifly Capture", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&record, &start_up, &separator, &quit])?;
    let start_up_item = start_up.clone();
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip(format!("Jifly Capture ({SHORTCUT_LABEL})"))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "record" => {
                let _ = open_picker(app);
            }
            "autostart" => {
                let on = !autostart::is_on(app);
                let _ = autostart::set(app, on);
                let _ = start_up_item.set_checked(autostart::is_on(app));
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let _ = open_picker(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let shortcut = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyG);
    tauri::Builder::default()
        // Starting it again (e.g. from the Start menu) opens the picker in the running app.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            let _ = open_picker(app);
        }))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, pressed, event| {
                    if pressed == &shortcut && event.state() == ShortcutState::Pressed {
                        let _ = open_picker(app);
                    }
                })
                .build(),
        )
        .manage(State::default())
        .setup(move |app| {
            autostart::on_first_run(app.handle());
            setup_tray(app.handle())?;
            // Another app may own the shortcut; the tray icon still works then.
            let _ = app.global_shortcut().register(shortcut);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Windows are hidden, never closed: the app lives in the tray.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            cancel_pick,
            start_recording,
            stop_recording
        ])
        .run(tauri::generate_context!())
        .expect("Jifly Capture failed to start");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen() -> Screen {
        Screen {
            name: String::new(),
            position: PhysicalPosition::new(1920, 0),
            size: PhysicalSize::new(1920, 1080),
            scale: 1.0,
        }
    }

    #[test]
    fn bar_goes_under_the_area_when_there_is_room() {
        let at = bar_position(&screen(), (300, 100, 400, 200));
        assert_eq!(at, PhysicalPosition::new(1920 + 400, 310));
    }

    #[test]
    fn bar_goes_above_a_low_area() {
        let at = bar_position(&screen(), (0, 900, 400, 170));
        assert_eq!(at, PhysicalPosition::new(1920 + 100, 900 - 10 - 48));
    }
}
