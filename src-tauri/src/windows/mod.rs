use tauri::{AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Runtime, Size};

use crate::models::{FloatingSize, WindowPosition};
use crate::state::AppState;

pub const MAIN_WINDOW_LABEL: &str = "main";
pub const FLOATING_WINDOW_LABEL: &str = "floating";

pub fn push_timer_state_to_window<R: Runtime>(app: &AppHandle<R>, label: &str) {
    if let Some(state) = app.try_state::<AppState>() {
        let snapshot = state.timer.snapshot();
        let schedule_state = state.timer.schedule_state();
        let _ = app.emit_to(label, "timer:state", &snapshot);
        let _ = app.emit_to(label, "schedule:state", &schedule_state);
    }
}

pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        push_timer_state_to_window(app, MAIN_WINDOW_LABEL);
    }
}

pub fn hide_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let _ = win.hide();
    }
}

pub fn toggle_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(win) = app.get_webview_window(MAIN_WINDOW_LABEL) {
        let visible = win.is_visible().unwrap_or(false);
        let minimized = win.is_minimized().unwrap_or(false);
        if visible && !minimized {
            let _ = win.hide();
        } else {
            show_main_window(app);
        }
    }
}

pub fn apply_floating_config<R: Runtime>(
    app: &AppHandle<R>,
    size: FloatingSize,
    always_on_top: bool,
    position: Option<WindowPosition>,
) {
    if let Some(win) = app.get_webview_window(FLOATING_WINDOW_LABEL) {
        let (w, h) = match size {
            FloatingSize::Compact => (196.0, 82.0),
            FloatingSize::Standard => (244.0, 116.0),
        };
        let _ = win.set_size(Size::Logical(LogicalSize::new(w, h)));
        let _ = win.set_always_on_top(always_on_top);
        if let Some(pos) = position {
            // Guard against absurd off-screen coordinates
            if pos.x > -2000 && pos.x < 10000 && pos.y > -2000 && pos.y < 10000 {
                let _ = win.set_position(tauri::Position::Logical(LogicalPosition::new(
                    f64::from(pos.x),
                    f64::from(pos.y),
                )));
            }
        }
    }
}

pub fn set_floating_visible<R: Runtime>(app: &AppHandle<R>, visible: bool) {
    if let Some(win) = app.get_webview_window(FLOATING_WINDOW_LABEL) {
        if visible {
            let _ = win.show();
            push_timer_state_to_window(app, FLOATING_WINDOW_LABEL);
        } else {
            let _ = win.hide();
        }
    }
}
