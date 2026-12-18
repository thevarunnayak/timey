pub mod alarm;
pub mod commands;
pub mod error;
pub mod models;
pub mod notifications;
pub mod persistence;
pub mod platform;
pub mod schedule;
pub mod state;
pub mod timer;
pub mod tray;
pub mod windows;

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{Manager, RunEvent, Runtime, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;

use crate::error::AppResult;
use crate::persistence::PersistenceStore;
use crate::platform::{sync_autostart, sync_global_shortcuts};
use crate::schedule::ScheduleClock;
use crate::state::AppState;
use crate::timer::WallClockFn;
use crate::tray::init_tray;
use crate::windows::{
    apply_floating_config, hide_main_window, set_floating_visible, FLOATING_WINDOW_LABEL,
    MAIN_WINDOW_LABEL,
};

pub fn init_managed_state<R: Runtime>(app: &tauri::App<R>, data_dir: PathBuf) -> AppResult<()> {
    let persistence = PersistenceStore::new(data_dir)?;
    let app_state = AppState::initialize(app.handle(), persistence);
    app.manage(app_state);
    app.state::<AppState>()
        .restore_previous_session_if_enabled();
    Ok(())
}

pub fn init_managed_state_with_clock<R: Runtime>(
    app: &tauri::App<R>,
    data_dir: PathBuf,
    schedule_clock: Arc<dyn ScheduleClock>,
    now_wall_fn: WallClockFn,
) -> AppResult<()> {
    let persistence = PersistenceStore::new(data_dir)?;
    init_managed_state_with_persistence_and_clock(app, persistence, schedule_clock, now_wall_fn)
}

pub fn init_managed_state_with_persistence_and_clock<R: Runtime>(
    app: &tauri::App<R>,
    persistence: PersistenceStore,
    schedule_clock: Arc<dyn ScheduleClock>,
    now_wall_fn: WallClockFn,
) -> AppResult<()> {
    let app_state =
        AppState::initialize_with_clock(app.handle(), persistence, schedule_clock, now_wall_fn);
    app.manage(app_state);
    app.state::<AppState>()
        .restore_previous_session_if_enabled();
    Ok(())
}

pub fn configure_invoke_handler<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder.invoke_handler(tauri::generate_handler![
        commands::get_timer_state,
        commands::timer_start,
        commands::timer_pause,
        commands::timer_resume,
        commands::timer_restart,
        commands::timer_stop,
        commands::timer_skip,
        commands::timer_reset,
        commands::dismiss_alarm,
        commands::acknowledge_missed,
        commands::get_app_data,
        commands::get_app_metadata,
        commands::update_settings,
        commands::upsert_profile,
        commands::delete_profile,
        commands::switch_profile,
        commands::apply_quick_duration,
        commands::preview_sound,
        commands::stop_sound_preview,
        commands::toggle_sound_muted,
        commands::import_custom_sound,
        commands::delete_custom_sound,
        commands::reset_to_defaults,
        commands::toggle_floating_window,
        commands::set_floating_always_on_top,
        commands::set_floating_size,
        commands::show_main_window,
        commands::quit_app,
        commands::get_schedule_state,
        commands::update_daily_schedule,
        commands::set_daily_schedule_enabled,
        commands::set_daily_schedule_paused,
        commands::skip_daily_schedule_today,
    ])
}

#[cfg(mobile)]
#[tauri::mobile_entry_point]
pub fn run() {
    run_app(tauri::generate_context!());
}

pub fn run_app(context: tauri::Context<tauri::Wry>) {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let app_state = app.state::<AppState>();
            let initial_data = app_state.get_app_data();
            let initial_snap = app_state.timer.snapshot();

            init_tray(
                app.handle(),
                &initial_snap,
                initial_data.settings.floating_enabled,
            )?;

            sync_autostart(app.handle(), initial_data.settings.start_on_login);
            sync_global_shortcuts(app.handle(), &initial_data.settings.shortcuts);

            apply_floating_config(
                app.handle(),
                initial_data.settings.floating_size,
                initial_data.settings.floating_always_on_top,
                initial_data.settings.floating_position,
            );
            if initial_data.settings.floating_enabled {
                set_floating_visible(app.handle(), true);
            }

            let launched_minimized_arg = std::env::args().any(|a| a == "--minimized");
            if initial_data.settings.launch_minimized || launched_minimized_arg {
                hide_main_window(app.handle());
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            let label = window.label().to_string();
            let app_handle = window.app_handle();
            let Some(state) = app_handle.try_state::<AppState>() else {
                return;
            };

            match event {
                WindowEvent::CloseRequested { api, .. } => {
                    if state.is_quitting.load(Ordering::SeqCst) {
                        return;
                    }
                    if label == MAIN_WINDOW_LABEL {
                        let close_to_tray = state.close_to_tray();
                        if close_to_tray {
                            api.prevent_close();
                            let _ = window.hide();
                        } else {
                            state.is_quitting.store(true, Ordering::SeqCst);
                            state.save_current_state_on_exit();
                        }
                    } else if label == FLOATING_WINDOW_LABEL {
                        api.prevent_close();
                        let _ = state.toggle_floating_window(app_handle, Some(false));
                    }
                }
                WindowEvent::Moved(pos) if label == FLOATING_WINDOW_LABEL => {
                    let scale = window.scale_factor().unwrap_or(1.0);
                    let logical_x = (f64::from(pos.x) / scale).round() as i32;
                    let logical_y = (f64::from(pos.y) / scale).round() as i32;
                    state.record_floating_position(logical_x, logical_y);
                }
                WindowEvent::Focused(true)
                    if label == MAIN_WINDOW_LABEL || label == FLOATING_WINDOW_LABEL =>
                {
                    windows::push_timer_state_to_window(app_handle, &label);
                }
                _ => {}
            }
        });

    let app = configure_invoke_handler(builder)
        .build(context)
        .expect("error while building tauri application");

    // Register AppState before app.run() so no window or WebView IPC can execute before state is managed.
    let data_dir = app
        .path()
        .app_data_dir()
        .expect("failed to resolve app data directory");
    init_managed_state(&app, data_dir).expect("error while initializing application state");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.save_current_state_on_exit();
            }
        }
    });
}
