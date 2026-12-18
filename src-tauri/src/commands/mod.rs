use std::path::PathBuf;

use tauri::{AppHandle, Runtime, State};

use crate::alarm::validate_and_import_audio;
use crate::error::{AppError, AppResult};
use crate::models::{
    AppMetadata, AppSettings, CustomSound, DailySchedule, DailyScheduleState, FloatingSize,
    PersistedAppData, SwitchProfileResult, TimerProfile, TimerSnapshot,
};
use crate::state::{resolve_custom_sound_path, AppState};
use crate::windows::{apply_floating_config, show_main_window as show_main_win};

#[tauri::command]
pub fn get_timer_state(state: State<'_, AppState>) -> TimerSnapshot {
    state.timer.snapshot()
}

#[tauri::command]
pub fn timer_start(state: State<'_, AppState>) -> AppResult<TimerSnapshot> {
    state.timer.start()
}

#[tauri::command]
pub fn timer_pause(state: State<'_, AppState>) -> AppResult<TimerSnapshot> {
    state.timer.pause()
}

#[tauri::command]
pub fn timer_resume(state: State<'_, AppState>) -> AppResult<TimerSnapshot> {
    state.timer.resume()
}

#[tauri::command]
pub fn timer_restart(state: State<'_, AppState>) -> AppResult<TimerSnapshot> {
    state.timer.restart()
}

#[tauri::command]
pub fn timer_stop(state: State<'_, AppState>) -> AppResult<TimerSnapshot> {
    state.timer.stop()
}

#[tauri::command]
pub fn timer_skip(state: State<'_, AppState>) -> AppResult<TimerSnapshot> {
    state.timer.skip()
}

#[tauri::command]
pub fn timer_reset(state: State<'_, AppState>) -> AppResult<TimerSnapshot> {
    state.timer.reset()
}

#[tauri::command]
pub fn dismiss_alarm(state: State<'_, AppState>) -> AppResult<TimerSnapshot> {
    state.timer.dismiss_alarm()
}

#[tauri::command]
pub fn acknowledge_missed(state: State<'_, AppState>) -> TimerSnapshot {
    state.timer.acknowledge_missed()
}

#[tauri::command]
pub fn get_app_data(state: State<'_, AppState>) -> PersistedAppData {
    state.get_app_data()
}

#[tauri::command]
pub fn get_app_metadata() -> AppMetadata {
    AppMetadata {
        version: env!("CARGO_PKG_VERSION").to_string(),
        license: "MIT".to_string(),
        repository_url: "https://github.com/thevarunnayak/timey".to_string(),
        platform: std::env::consts::OS.to_string(),
    }
}

#[tauri::command]
pub fn update_settings<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> AppResult<PersistedAppData> {
    state.update_settings(&app, settings)
}

#[tauri::command]
pub fn upsert_profile<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    profile: TimerProfile,
) -> AppResult<PersistedAppData> {
    state.upsert_profile(&app, profile)
}

#[tauri::command]
pub fn delete_profile<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    profile_id: String,
) -> AppResult<PersistedAppData> {
    state.delete_profile(&app, &profile_id)
}

#[tauri::command]
pub fn switch_profile<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    profile_id: String,
    force: bool,
) -> AppResult<SwitchProfileResult> {
    state.switch_profile(&app, &profile_id, force)
}

#[tauri::command]
pub fn apply_quick_duration<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    interval_seconds: u32,
    force: Option<bool>,
) -> AppResult<SwitchProfileResult> {
    state.apply_quick_duration(&app, interval_seconds, force.unwrap_or(false))
}

#[tauri::command]
pub fn preview_sound(state: State<'_, AppState>, sound_id: String, volume: u8) {
    let data = state.get_app_data();
    let custom_path = resolve_custom_sound_path(&sound_id, &data.custom_sounds);
    state.audio.preview_sound(&sound_id, custom_path, volume);
}

#[tauri::command]
pub fn stop_sound_preview(state: State<'_, AppState>) {
    state.audio.stop();
}

#[tauri::command]
pub fn toggle_sound_muted<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> AppResult<PersistedAppData> {
    state.toggle_sound_muted(&app)
}

#[tauri::command]
pub async fn import_custom_sound<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    source_path: String,
) -> AppResult<CustomSound> {
    let sounds_dir = state.persistence.sounds_dir();
    let custom = tauri::async_runtime::spawn_blocking(move || {
        validate_and_import_audio(&PathBuf::from(source_path), &sounds_dir)
    })
    .await
    .map_err(|err| AppError::Audio(format!("Audio import task failed: {err}")))??;
    state.register_custom_sound(&app, custom.clone())?;
    Ok(custom)
}

#[tauri::command]
pub fn delete_custom_sound<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    sound_id: String,
) -> AppResult<PersistedAppData> {
    state.delete_custom_sound(&app, &sound_id)
}

#[tauri::command]
pub fn reset_to_defaults<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> AppResult<PersistedAppData> {
    state.reset_to_defaults(&app)
}

#[tauri::command]
pub fn toggle_floating_window<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    visible: Option<bool>,
) -> AppResult<bool> {
    state.toggle_floating_window(&app, visible)
}

#[tauri::command]
pub fn set_floating_always_on_top<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    always_on_top: bool,
) {
    let data = state.get_app_data();
    apply_floating_config(
        &app,
        data.settings.floating_size,
        always_on_top,
        data.settings.floating_position,
    );
}

#[tauri::command]
pub fn set_floating_size<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    size: FloatingSize,
) {
    let data = state.get_app_data();
    apply_floating_config(
        &app,
        size,
        data.settings.floating_always_on_top,
        data.settings.floating_position,
    );
}

#[tauri::command]
pub fn show_main_window<R: Runtime>(app: AppHandle<R>) {
    show_main_win(&app);
}

#[tauri::command]
pub fn quit_app<R: Runtime>(app: AppHandle<R>, state: State<'_, AppState>) {
    state.shutdown_and_exit(&app);
}

#[tauri::command]
pub fn get_schedule_state(state: State<'_, AppState>) -> DailyScheduleState {
    state.get_schedule_state()
}

#[tauri::command]
pub fn update_daily_schedule<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    schedule: DailySchedule,
) -> AppResult<DailyScheduleState> {
    state.update_daily_schedule(&app, schedule)
}

#[tauri::command]
pub fn set_daily_schedule_enabled<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    enabled: bool,
) -> AppResult<DailyScheduleState> {
    state.set_daily_schedule_enabled(&app, enabled)
}

#[tauri::command]
pub fn set_daily_schedule_paused<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    paused: bool,
) -> AppResult<DailyScheduleState> {
    state.set_daily_schedule_paused(&app, paused)
}

#[tauri::command]
pub fn skip_daily_schedule_today<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
) -> AppResult<DailyScheduleState> {
    state.skip_daily_schedule_today(&app)
}
