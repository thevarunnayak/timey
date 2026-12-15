use std::sync::Mutex;

#[cfg(not(target_os = "macos"))]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{
    image::Image,
    menu::{Menu, MenuBuilder, MenuItem, MenuItemBuilder},
    tray::{TrayIcon, TrayIconBuilder},
    AppHandle, Manager,
};

use crate::models::{TimerSnapshot, TimerStatus};
use crate::state::AppState;
use crate::windows::show_main_window;
#[cfg(not(target_os = "macos"))]
use crate::windows::toggle_main_window;

pub const TRAY_ID: &str = "main-tray";

static TRAY_ICON_BYTES: &[u8] = include_bytes!("../../icons/tray-icon.png");

pub struct TrayController {
    tray: TrayIcon,
    primary_action: MenuItem<tauri::Wry>,
    restart_item: MenuItem<tauri::Wry>,
    skip_item: MenuItem<tauri::Wry>,
    stop_item: MenuItem<tauri::Wry>,
    sound_item: MenuItem<tauri::Wry>,
    floating_item: MenuItem<tauri::Wry>,
}

pub fn init_tray(
    app: &AppHandle,
    initial_snapshot: &TimerSnapshot,
    floating_visible: bool,
) -> tauri::Result<()> {
    // Prevent duplicate tray creation if already registered.
    if app.tray_by_id(TRAY_ID).is_some() {
        return Ok(());
    }

    let show_item = MenuItemBuilder::with_id("tray-show", "Show Timey").build(app)?;
    let primary_action =
        MenuItemBuilder::with_id("tray-primary", primary_label(initial_snapshot.status))
            .build(app)?;
    let restart_item = MenuItemBuilder::with_id("tray-restart", "Restart").build(app)?;
    let skip_item = MenuItemBuilder::with_id("tray-skip", "Skip")
        .enabled(!matches!(
            initial_snapshot.status,
            TimerStatus::Idle | TimerStatus::Stopped
        ))
        .build(app)?;
    let stop_item = MenuItemBuilder::with_id("tray-stop", "Stop")
        .enabled(!matches!(
            initial_snapshot.status,
            TimerStatus::Idle | TimerStatus::Stopped
        ))
        .build(app)?;
    let sound_item =
        MenuItemBuilder::with_id("tray-sound", sound_label(!initial_snapshot.sound_muted))
            .build(app)?;
    let floating_item =
        MenuItemBuilder::with_id("tray-floating", floating_label(floating_visible)).build(app)?;
    let quit_item = MenuItemBuilder::with_id("tray-quit", "Quit Timey").build(app)?;

    let menu: Menu<tauri::Wry> = MenuBuilder::new(app)
        .item(&show_item)
        .separator()
        .item(&primary_action)
        .item(&restart_item)
        .item(&skip_item)
        .item(&stop_item)
        .separator()
        .item(&sound_item)
        .item(&floating_item)
        .separator()
        .item(&quit_item)
        .build()?;

    let icon = Image::from_bytes(TRAY_ICON_BYTES).or_else(|_| {
        app.default_window_icon()
            .cloned()
            .ok_or_else(|| tauri::Error::AssetNotFound("tray icon".into()))
    })?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip(format_tooltip(initial_snapshot));

    #[cfg(target_os = "macos")]
    {
        builder = builder.icon_templated(icon).show_menu_on_left_click(true);
    }

    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.icon(icon).show_menu_on_left_click(false);
    }

    let tray = builder
        .on_menu_event(|app_handle, event| {
            let state = app_handle.state::<AppState>();
            match event.id().as_ref() {
                "tray-show" => show_main_window(app_handle),
                "tray-primary" => {
                    let _ = state.timer.toggle_start_pause();
                }
                "tray-restart" => {
                    let _ = state.timer.restart();
                }
                "tray-skip" => {
                    let _ = state.timer.skip();
                }
                "tray-stop" => {
                    let _ = state.timer.stop();
                }
                "tray-sound" => {
                    let _ = state.toggle_sound_muted(app_handle);
                }
                "tray-floating" => {
                    let _ = state.toggle_floating_window(app_handle, None);
                }
                "tray-quit" => {
                    state.shutdown_and_exit(app_handle);
                }
                _ => {}
            }
        })
        .on_tray_icon_event(|tray_icon, event| {
            #[cfg(not(target_os = "macos"))]
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_main_window(tray_icon.app_handle());
            }
            #[cfg(target_os = "macos")]
            let _ = (tray_icon, event);
        })
        .build(app)?;

    let controller = TrayController {
        tray,
        primary_action,
        restart_item,
        skip_item,
        stop_item,
        sound_item,
        floating_item,
    };

    let state = app.state::<AppState>();
    let mut guard = state.tray.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(controller);

    Ok(())
}

pub fn update_tray(
    tray_lock: &Mutex<Option<TrayController>>,
    snapshot: &TimerSnapshot,
    sound_on: bool,
    floating_visible: bool,
) {
    let guard = tray_lock.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ctrl) = guard.as_ref() else {
        return;
    };

    let active = !matches!(snapshot.status, TimerStatus::Idle | TimerStatus::Stopped);
    let _ = ctrl.primary_action.set_text(primary_label(snapshot.status));
    let _ = ctrl.restart_item.set_enabled(true);
    let _ = ctrl.skip_item.set_enabled(active);
    let _ = ctrl.stop_item.set_enabled(active);
    let _ = ctrl.sound_item.set_text(sound_label(sound_on));
    let _ = ctrl
        .floating_item
        .set_text(floating_label(floating_visible));
    let _ = ctrl.tray.set_tooltip(Some(format_tooltip(snapshot)));
}

fn primary_label(status: TimerStatus) -> &'static str {
    match status {
        TimerStatus::Idle | TimerStatus::Stopped => "Start",
        TimerStatus::Running => "Pause",
        TimerStatus::Paused => "Resume",
        TimerStatus::Alarm => "Dismiss Alarm",
    }
}

fn sound_label(sound_on: bool) -> &'static str {
    if sound_on {
        "Sound: On (Click to Mute)"
    } else {
        "Sound: Off (Click to Unmute)"
    }
}

fn floating_label(visible: bool) -> &'static str {
    if visible {
        "Hide Floating Timer"
    } else {
        "Show Floating Timer"
    }
}

fn format_tooltip(snapshot: &TimerSnapshot) -> String {
    let secs = snapshot.remaining_ms.div_ceil(1000);
    let mins = secs / 60;
    let rem_s = secs % 60;
    let state = match snapshot.status {
        TimerStatus::Idle => "Ready",
        TimerStatus::Running => "Running",
        TimerStatus::Paused => "Paused",
        TimerStatus::Alarm => "Alarm",
        TimerStatus::Stopped => "Stopped",
    };
    format!(
        "Timey · {} — {:02}:{:02} ({})",
        snapshot.active_profile_name, mins, rem_s, state
    )
}
