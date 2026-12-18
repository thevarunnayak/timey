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

#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedTrayState {
    primary_label: &'static str,
    skip_enabled: bool,
    stop_enabled: bool,
    sound_on: bool,
    floating_visible: bool,
    tooltip: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
struct TrayUpdateMask {
    primary_label: bool,
    skip_enabled: bool,
    stop_enabled: bool,
    sound_label: bool,
    floating_label: bool,
    tooltip: bool,
}

impl TrayUpdateMask {
    fn any(&self) -> bool {
        self.primary_label
            || self.skip_enabled
            || self.stop_enabled
            || self.sound_label
            || self.floating_label
            || self.tooltip
    }
}

fn build_tray_state(
    snapshot: &TimerSnapshot,
    sound_on: bool,
    floating_visible: bool,
) -> CachedTrayState {
    let active = !matches!(snapshot.status, TimerStatus::Idle | TimerStatus::Stopped);
    CachedTrayState {
        primary_label: primary_label(snapshot.status),
        skip_enabled: active,
        stop_enabled: active,
        sound_on,
        floating_visible,
        tooltip: format_tooltip(snapshot),
    }
}

fn compute_tray_diff(prev: Option<&CachedTrayState>, next: &CachedTrayState) -> TrayUpdateMask {
    match prev {
        None => TrayUpdateMask {
            primary_label: true,
            skip_enabled: true,
            stop_enabled: true,
            sound_label: true,
            floating_label: true,
            tooltip: true,
        },
        Some(old) => TrayUpdateMask {
            primary_label: old.primary_label != next.primary_label,
            skip_enabled: old.skip_enabled != next.skip_enabled,
            stop_enabled: old.stop_enabled != next.stop_enabled,
            sound_label: old.sound_on != next.sound_on,
            floating_label: old.floating_visible != next.floating_visible,
            tooltip: old.tooltip != next.tooltip,
        },
    }
}

pub struct TrayController {
    tray: TrayIcon,
    primary_action: MenuItem<tauri::Wry>,
    skip_item: MenuItem<tauri::Wry>,
    stop_item: MenuItem<tauri::Wry>,
    sound_item: MenuItem<tauri::Wry>,
    floating_item: MenuItem<tauri::Wry>,
    last_state: CachedTrayState,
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
        skip_item,
        stop_item,
        sound_item,
        floating_item,
        last_state: build_tray_state(
            initial_snapshot,
            !initial_snapshot.sound_muted,
            floating_visible,
        ),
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
) -> bool {
    let mut guard = tray_lock.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ctrl) = guard.as_mut() else {
        return false;
    };

    let next = build_tray_state(snapshot, sound_on, floating_visible);
    let diff = compute_tray_diff(Some(&ctrl.last_state), &next);
    if !diff.any() {
        return false;
    }

    if diff.primary_label {
        let _ = ctrl.primary_action.set_text(next.primary_label);
    }
    if diff.skip_enabled {
        let _ = ctrl.skip_item.set_enabled(next.skip_enabled);
    }
    if diff.stop_enabled {
        let _ = ctrl.stop_item.set_enabled(next.stop_enabled);
    }
    if diff.sound_label {
        let _ = ctrl.sound_item.set_text(sound_label(next.sound_on));
    }
    if diff.floating_label {
        let _ = ctrl
            .floating_item
            .set_text(floating_label(next.floating_visible));
    }
    if diff.tooltip {
        let _ = ctrl.tray.set_tooltip(Some(next.tooltip.clone()));
    }

    ctrl.last_state = next;
    true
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

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_snapshot(status: TimerStatus, remaining_ms: u64, sound_muted: bool) -> TimerSnapshot {
        TimerSnapshot {
            status,
            active_profile_id: "focus".to_string(),
            active_profile_name: "Deep Focus".to_string(),
            interval_duration_ms: 1_500_000,
            remaining_ms,
            elapsed_ms: 1_500_000_u64.saturating_sub(remaining_ms),
            progress: 0.5,
            alarm_duration_secs: 10,
            alarm_remaining_ms: 0,
            repeat_enabled: true,
            sound_id: "gentle".to_string(),
            sound_muted,
            volume: 70,
            cycle_count: 1,
            next_reminder_epoch_ms: Some(1_000),
            missed_intervals_count: 0,
            session_source: crate::models::SessionSource::Manual,
        }
    }

    #[test]
    fn tray_diff_skips_identical_state_within_same_second() {
        let s1 = sample_snapshot(TimerStatus::Running, 60_000, false);
        let s2 = sample_snapshot(TimerStatus::Running, 59_400, false);

        let c1 = build_tray_state(&s1, true, false);
        let c2 = build_tray_state(&s2, true, false);
        assert_eq!(c1, c2);
        assert!(!compute_tray_diff(Some(&c1), &c2).any());
    }

    #[test]
    fn tray_diff_updates_only_changed_fields() {
        let prev = build_tray_state(
            &sample_snapshot(TimerStatus::Running, 60_000, false),
            true,
            false,
        );

        // Next second displayed: only tooltip changes
        let next_tick = build_tray_state(
            &sample_snapshot(TimerStatus::Running, 58_900, false),
            true,
            false,
        );
        let tick_diff = compute_tray_diff(Some(&prev), &next_tick);
        assert!(tick_diff.tooltip);
        assert!(!tick_diff.primary_label);
        assert!(!tick_diff.skip_enabled);
        assert!(!tick_diff.stop_enabled);
        assert!(!tick_diff.sound_label);
        assert!(!tick_diff.floating_label);

        // Mute toggled at same second: only sound_label changes
        let next_muted = build_tray_state(
            &sample_snapshot(TimerStatus::Running, 60_000, true),
            false,
            false,
        );
        let mute_diff = compute_tray_diff(Some(&prev), &next_muted);
        assert!(mute_diff.sound_label);
        assert!(!mute_diff.tooltip);
        assert!(!mute_diff.primary_label);
    }
}
