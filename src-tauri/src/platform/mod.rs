use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::models::ShortcutConfig;
use crate::state::AppState;
use crate::windows::toggle_main_window;

pub fn sync_autostart<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    if app
        .try_state::<tauri_plugin_autostart::AutoLaunchManager>()
        .is_none()
    {
        return;
    }
    let manager = app.autolaunch();
    let current = manager.is_enabled().unwrap_or(false);
    if current == enabled {
        return;
    }
    let res = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(err) = res {
        log::warn!("Autostart sync failed (enabled={}): {}", enabled, err);
    }
}

pub fn sync_global_shortcuts<R: Runtime>(app: &AppHandle<R>, shortcuts: &ShortcutConfig) {
    if app
        .try_state::<tauri_plugin_global_shortcut::GlobalShortcut<R>>()
        .is_none()
    {
        return;
    }
    let gs = app.global_shortcut();
    if let Err(err) = gs.unregister_all() {
        log::warn!("Failed clearing existing global shortcuts: {}", err);
    }

    register_action(app, &shortcuts.start_pause, "start_pause");
    register_action(app, &shortcuts.restart, "restart");
    register_action(app, &shortcuts.skip, "skip");
    register_action(app, &shortcuts.show_hide, "show_hide");
}

fn register_action<R: Runtime>(app: &AppHandle<R>, accel: &str, action: &'static str) {
    let trimmed = accel.trim();
    if trimmed.is_empty() {
        return;
    }

    let gs = app.global_shortcut();
    let res = gs.on_shortcut(trimmed, move |app_handle, _shortcut, event| {
        if event.state != ShortcutState::Pressed {
            return;
        }
        let state = app_handle.state::<AppState>();
        match action {
            "start_pause" => {
                let _ = state.timer.toggle_start_pause();
            }
            "restart" => {
                let _ = state.timer.restart();
            }
            "skip" => {
                let _ = state.timer.skip();
            }
            "show_hide" => {
                toggle_main_window(app_handle);
            }
            _ => {}
        }
    });

    if let Err(err) = res {
        log::warn!(
            "Could not register global shortcut '{}' for {}: {}",
            trimmed,
            action,
            err
        );
    }
}
