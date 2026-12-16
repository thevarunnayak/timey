use std::path::PathBuf;
#[cfg(debug_assertions)]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(debug_assertions)]
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::alarm::AudioEngine;
use crate::error::{AppError, AppResult};
use crate::models::{
    default_profiles, sanitize_settings, validate_profile, AppSettings, CustomSound,
    PersistedAppData, SwitchProfileResult, TimerProfile, WindowPosition,
};
use crate::notifications::send_native_notification;
use crate::persistence::PersistenceStore;
use crate::platform::{sync_autostart, sync_global_shortcuts};
use crate::timer::{EffectHandler, EngineEffect, TimerEngine};
use crate::tray::{update_tray, TrayController};
use crate::windows::{
    apply_floating_config, set_floating_visible, FLOATING_WINDOW_LABEL, MAIN_WINDOW_LABEL,
};

#[cfg(debug_assertions)]
#[derive(Default)]
struct DevMetrics {
    engine_ticks: AtomicU64,
    timer_state_emits: AtomicU64,
    tray_updates: AtomicU64,
    data_lock_count: AtomicU64,
    max_data_lock_us: AtomicU64,
    last_report_epoch_ms: AtomicU64,
}

#[cfg(debug_assertions)]
impl DevMetrics {
    fn record_data_lock(&self, hold_us: u64) {
        self.data_lock_count.fetch_add(1, Ordering::Relaxed);
        let mut prev = self.max_data_lock_us.load(Ordering::Relaxed);
        while hold_us > prev {
            match self.max_data_lock_us.compare_exchange_weak(
                prev,
                hold_us,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(cur) => prev = cur,
            }
        }
    }

    fn record_tick(&self, emitted_windows: u64, tray_updated: bool) {
        self.engine_ticks.fetch_add(1, Ordering::Relaxed);
        if emitted_windows > 0 {
            self.timer_state_emits
                .fetch_add(emitted_windows, Ordering::Relaxed);
        }
        if tray_updated {
            self.tray_updates.fetch_add(1, Ordering::Relaxed);
        }
        self.maybe_report();
    }

    fn maybe_report(&self) {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let last = self.last_report_epoch_ms.load(Ordering::Relaxed);
        if now_ms.saturating_sub(last) < 10_000 {
            return;
        }
        if self
            .last_report_epoch_ms
            .compare_exchange(last, now_ms, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
        {
            return;
        }
        if last == 0 {
            return;
        }
        let ticks = self.engine_ticks.swap(0, Ordering::Relaxed);
        let emits = self.timer_state_emits.swap(0, Ordering::Relaxed);
        let tray = self.tray_updates.swap(0, Ordering::Relaxed);
        let locks = self.data_lock_count.swap(0, Ordering::Relaxed);
        let max_lock_us = self.max_data_lock_us.swap(0, Ordering::Relaxed);
        if ticks > 0 || emits > 0 || tray > 0 || locks > 0 {
            log::debug!(
                "perf(10s): ticks={}, timer_emits={}, tray_updates={}, data_locks={}, max_data_lock_us={}",
                ticks,
                emits,
                tray,
                locks,
                max_lock_us
            );
        }
    }
}

pub struct AppState {
    pub persistence: PersistenceStore,
    pub data: Mutex<PersistedAppData>,
    persist_io_lock: Mutex<()>,
    pub timer: Arc<TimerEngine>,
    pub audio: Arc<AudioEngine>,
    pub tray: Mutex<Option<TrayController>>,
    pub is_quitting: AtomicBool,
    sound_enabled: AtomicBool,
    floating_enabled: AtomicBool,
    floating_pos_dirty: AtomicBool,
    floating_pos_x: AtomicI32,
    floating_pos_y: AtomicI32,
    #[cfg(debug_assertions)]
    dev_metrics: DevMetrics,
}

fn is_window_visible<R: Runtime>(app: &AppHandle<R>, label: &str) -> bool {
    app.get_webview_window(label)
        .and_then(|win| win.is_visible().ok())
        .unwrap_or(false)
}

fn emit_timer_state_to_visible<R: Runtime>(
    app: &AppHandle<R>,
    state: &AppState,
    snapshot: &crate::models::TimerSnapshot,
) -> u64 {
    let mut count = 0_u64;
    if is_window_visible(app, MAIN_WINDOW_LABEL)
        && app
            .emit_to(MAIN_WINDOW_LABEL, "timer:state", snapshot)
            .is_ok()
    {
        count += 1;
    }
    if state.floating_enabled.load(Ordering::Relaxed)
        && is_window_visible(app, FLOATING_WINDOW_LABEL)
        && app
            .emit_to(FLOATING_WINDOW_LABEL, "timer:state", snapshot)
            .is_ok()
    {
        count += 1;
    }
    count
}

struct TauriEffectHandler<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> EffectHandler for TauriEffectHandler<R> {
    fn handle_effects(&self, effects: Vec<EngineEffect>) {
        let Some(state) = self.app.try_state::<AppState>() else {
            return;
        };

        let mut cached_settings: Option<(AppSettings, Vec<CustomSound>)> = None;

        for effect in effects {
            match effect {
                EngineEffect::StateChanged(snapshot) => {
                    let sound_on =
                        state.sound_enabled.load(Ordering::Relaxed) && !snapshot.sound_muted;
                    let floating_visible = state.floating_enabled.load(Ordering::Relaxed);
                    let tray_updated =
                        update_tray(&state.tray, &snapshot, sound_on, floating_visible);
                    let emitted_windows = emit_timer_state_to_visible(&self.app, &state, &snapshot);
                    #[cfg(debug_assertions)]
                    state.dev_metrics.record_tick(emitted_windows, tray_updated);
                    #[cfg(not(debug_assertions))]
                    let _ = (tray_updated, emitted_windows);
                }
                EngineEffect::AlarmStarted { snapshot, profile } => {
                    let (settings, custom_sounds) = cached_settings
                        .get_or_insert_with(|| {
                            state.with_data_read(|d| (d.settings.clone(), d.custom_sounds.clone()))
                        })
                        .clone();
                    if settings.sound_enabled && !snapshot.sound_muted {
                        let custom_path =
                            resolve_custom_sound_path(&profile.sound_id, &custom_sounds);
                        state.audio.play_alarm(
                            &profile.sound_id,
                            custom_path,
                            profile.volume,
                            profile.alarm_duration_secs,
                        );
                    }
                    if profile.notifications_enabled && settings.notify_on_alarm {
                        let body = if profile.description.is_empty() {
                            format!("{} interval completed.", profile.name)
                        } else {
                            profile.description.clone()
                        };
                        send_native_notification(
                            &self.app,
                            &settings,
                            &format!("Timey · {}", profile.name),
                            &body,
                        );
                    }
                }
                EngineEffect::AlarmStopped => {
                    state.audio.stop();
                }
                EngineEffect::MissedInterval(notice) => {
                    let (settings, _) = cached_settings
                        .get_or_insert_with(|| {
                            state.with_data_read(|d| (d.settings.clone(), d.custom_sounds.clone()))
                        })
                        .clone();
                    if settings.notify_on_missed_interval {
                        send_native_notification(
                            &self.app,
                            &settings,
                            "Timey · Missed Reminder",
                            &notice.message,
                        );
                    }
                    let _ = self.app.emit("app:missed-interval", &notice);
                }
                EngineEffect::PersistSession(session) => {
                    if let Err(err) = state.persistence.save_session(&session) {
                        log::warn!("Failed persisting timer session: {}", err);
                    }
                }
            }
        }
    }
}

impl AppState {
    pub fn initialize<R: Runtime>(app: &AppHandle<R>, persistence: PersistenceStore) -> Self {
        let data = persistence.load_app_data();
        let active_profile = data
            .profiles
            .iter()
            .find(|p| p.id == data.active_profile_id)
            .cloned()
            .unwrap_or_else(|| data.profiles[0].clone());

        let sound_enabled = data.settings.sound_enabled;
        let floating_enabled = data.settings.floating_enabled;
        let (init_x, init_y) = data
            .settings
            .floating_position
            .map(|p| (p.x, p.y))
            .unwrap_or((0, 0));

        let audio = Arc::new(AudioEngine::new());
        let handler: Arc<dyn EffectHandler> = Arc::new(TauriEffectHandler { app: app.clone() });
        let timer = TimerEngine::new(
            active_profile,
            sound_enabled,
            data.settings.sleep_wake_policy,
            handler,
        );

        Self {
            persistence,
            data: Mutex::new(data),
            persist_io_lock: Mutex::new(()),
            timer,
            audio,
            tray: Mutex::new(None),
            is_quitting: AtomicBool::new(false),
            sound_enabled: AtomicBool::new(sound_enabled),
            floating_enabled: AtomicBool::new(floating_enabled),
            floating_pos_dirty: AtomicBool::new(false),
            floating_pos_x: AtomicI32::new(init_x),
            floating_pos_y: AtomicI32::new(init_y),
            #[cfg(debug_assertions)]
            dev_metrics: DevMetrics::default(),
        }
    }

    fn with_data_read<T>(&self, f: impl FnOnce(&PersistedAppData) -> T) -> T {
        #[cfg(debug_assertions)]
        let start = Instant::now();
        let guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let out = f(&guard);
        drop(guard);
        #[cfg(debug_assertions)]
        self.dev_metrics
            .record_data_lock(start.elapsed().as_micros() as u64);
        out
    }

    fn with_data_mut<T>(&self, f: impl FnOnce(&mut PersistedAppData) -> T) -> T {
        #[cfg(debug_assertions)]
        let start = Instant::now();
        let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let out = f(&mut guard);
        drop(guard);
        #[cfg(debug_assertions)]
        self.dev_metrics
            .record_data_lock(start.elapsed().as_micros() as u64);
        out
    }

    fn flush_floating_position_locked(&self, guard: &mut PersistedAppData) {
        if self.floating_pos_dirty.swap(false, Ordering::AcqRel) {
            guard.settings.floating_position = Some(WindowPosition {
                x: self.floating_pos_x.load(Ordering::Acquire),
                y: self.floating_pos_y.load(Ordering::Acquire),
            });
        }
    }

    /// Serializes disk writes without holding `self.data` across file I/O.
    fn persist_latest_app_data(&self) -> AppResult<PersistedAppData> {
        let _io_guard = self
            .persist_io_lock
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let snapshot = self.with_data_mut(|guard| {
            self.flush_floating_position_locked(guard);
            guard.clone()
        });
        self.persistence.save_app_data(&snapshot)?;
        Ok(snapshot)
    }

    pub fn restore_previous_session_if_enabled(&self) {
        let should_restore = self.with_data_read(|guard| guard.settings.restore_session);
        if !should_restore {
            return;
        }
        if let Some(session) = self.persistence.load_session() {
            let profile = self.with_data_mut(|guard| {
                if let Some(found) = guard
                    .profiles
                    .iter()
                    .find(|p| p.id == session.active_profile_id)
                    .cloned()
                {
                    guard.active_profile_id = found.id.clone();
                    Some(found)
                } else {
                    None
                }
            });
            if let Some(p) = profile {
                self.timer.apply_profile(p, false);
                self.timer.restore_session(&session);
            }
        }
    }

    pub fn get_app_data(&self) -> PersistedAppData {
        if self.floating_pos_dirty.load(Ordering::Acquire) {
            self.with_data_mut(|guard| {
                self.flush_floating_position_locked(guard);
                guard.clone()
            })
        } else {
            self.with_data_read(|guard| guard.clone())
        }
    }

    pub fn update_settings<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        incoming: AppSettings,
    ) -> AppResult<PersistedAppData> {
        let mut sanitized = sanitize_settings(incoming);
        let (prev_shortcuts, prev_autostart, prev_floating_size, prev_always_on_top, prev_pos) =
            self.with_data_mut(|guard| {
                let pre_flush_pos = guard.settings.floating_position;
                let had_dirty_pos = self.floating_pos_dirty.load(Ordering::Acquire);
                self.flush_floating_position_locked(guard);
                let prev_shortcuts = guard.settings.shortcuts.clone();
                let prev_autostart = guard.settings.start_on_login;
                let prev_floating_size = guard.settings.floating_size;
                let prev_always_on_top = guard.settings.floating_always_on_top;
                let prev_pos = guard.settings.floating_position;
                // Keep latest dragged coordinates if caller sent stale/unchanged position.
                if (sanitized.floating_position.is_none() && prev_pos.is_some())
                    || (had_dirty_pos && sanitized.floating_position == pre_flush_pos)
                {
                    sanitized.floating_position = prev_pos;
                }
                guard.settings = sanitized;
                (
                    prev_shortcuts,
                    prev_autostart,
                    prev_floating_size,
                    prev_always_on_top,
                    prev_pos,
                )
            });

        let updated = self.persist_latest_app_data()?;
        self.sound_enabled
            .store(updated.settings.sound_enabled, Ordering::Relaxed);
        self.floating_enabled
            .store(updated.settings.floating_enabled, Ordering::Relaxed);

        let snap = self.timer.snapshot();
        self.timer
            .set_sound_config(updated.settings.sound_enabled, snap.sound_muted);
        self.timer
            .set_sleep_wake_policy(updated.settings.sleep_wake_policy);

        if updated.settings.start_on_login != prev_autostart {
            sync_autostart(app, updated.settings.start_on_login);
        }
        if updated.settings.shortcuts != prev_shortcuts {
            sync_global_shortcuts(app, &updated.settings.shortcuts);
        }

        let floating_changed = updated.settings.floating_size != prev_floating_size
            || updated.settings.floating_always_on_top != prev_always_on_top
            || updated.settings.floating_position != prev_pos;
        if floating_changed {
            apply_floating_config(
                app,
                updated.settings.floating_size,
                updated.settings.floating_always_on_top,
                updated.settings.floating_position,
            );
        }

        let _ = app.emit("app:data-updated", &updated);
        Ok(updated)
    }

    pub fn upsert_profile<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        mut profile: TimerProfile,
    ) -> AppResult<PersistedAppData> {
        profile.name = profile.name.trim().to_string();
        profile.description = profile.description.trim().to_string();
        validate_profile(&profile)?;

        let is_active = self.with_data_mut(|guard| {
            if let Some(existing) = guard.profiles.iter_mut().find(|p| p.id == profile.id) {
                profile.is_built_in = existing.is_built_in;
                *existing = profile.clone();
            } else {
                profile.is_built_in = false;
                guard.profiles.push(profile.clone());
            }
            guard.active_profile_id == profile.id
        });
        let updated = self.persist_latest_app_data()?;

        if is_active {
            self.timer.apply_profile(profile, false);
        }
        let _ = app.emit("app:data-updated", &updated);
        Ok(updated)
    }

    pub fn delete_profile<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        profile_id: &str,
    ) -> AppResult<PersistedAppData> {
        let switched_to = self.with_data_mut(|guard| {
            let target = guard
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .ok_or_else(|| AppError::NotFound(profile_id.to_string()))?;

            if target.is_built_in {
                return Err(AppError::Validation(
                    "Built-in profiles cannot be deleted".into(),
                ));
            }
            guard.profiles.retain(|p| p.id != profile_id);
            let mut switched_to = None;
            if guard.active_profile_id == profile_id {
                let fallback = guard.profiles[0].clone();
                guard.active_profile_id = fallback.id.clone();
                switched_to = Some(fallback);
            }
            if guard.settings.default_profile_id == profile_id {
                guard.settings.default_profile_id = guard.profiles[0].id.clone();
            }
            Ok(switched_to)
        })?;
        let updated = self.persist_latest_app_data()?;

        if let Some(profile) = switched_to {
            self.timer.apply_profile(profile, true);
        }
        let _ = app.emit("app:data-updated", &updated);
        Ok(updated)
    }

    pub fn switch_profile<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        profile_id: &str,
        force: bool,
    ) -> AppResult<SwitchProfileResult> {
        let (target_profile, current_data) = self.with_data_read(|guard| {
            let found = guard
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(profile_id.to_string()))?;
            Ok::<_, AppError>((found, guard.clone()))
        })?;

        if current_data.active_profile_id == profile_id {
            return Ok(SwitchProfileResult {
                switched: true,
                requires_confirmation: false,
                app_data: current_data,
                timer: self.timer.snapshot(),
            });
        }

        if self.timer.is_active() && !force {
            return Ok(SwitchProfileResult {
                switched: false,
                requires_confirmation: true,
                app_data: current_data,
                timer: self.timer.snapshot(),
            });
        }

        self.with_data_mut(|guard| {
            guard.active_profile_id = target_profile.id.clone();
        });
        let updated = self.persist_latest_app_data()?;

        let timer = self.timer.apply_profile(target_profile, true);
        let _ = app.emit("app:data-updated", &updated);
        Ok(SwitchProfileResult {
            switched: true,
            requires_confirmation: false,
            app_data: updated,
            timer,
        })
    }

    pub fn apply_quick_duration<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        interval_seconds: u32,
    ) -> AppResult<SwitchProfileResult> {
        let current_data = self.get_app_data();
        if self.timer.is_active() {
            return Ok(SwitchProfileResult {
                switched: false,
                requires_confirmation: true,
                app_data: current_data,
                timer: self.timer.snapshot(),
            });
        }

        let updated_profile = self.with_data_mut(|guard| {
            let active_id = guard.active_profile_id.clone();
            let profile = guard
                .profiles
                .iter_mut()
                .find(|p| p.id == active_id)
                .ok_or_else(|| AppError::NotFound(active_id.clone()))?;
            profile.interval_seconds = interval_seconds;
            validate_profile(profile)?;
            Ok::<_, AppError>(profile.clone())
        })?;

        let updated = self.persist_latest_app_data()?;
        let timer = self.timer.apply_profile(updated_profile, true);
        let _ = app.emit("app:data-updated", &updated);
        Ok(SwitchProfileResult {
            switched: true,
            requires_confirmation: false,
            app_data: updated,
            timer,
        })
    }

    pub fn toggle_sound_muted<R: Runtime>(
        &self,
        app: &AppHandle<R>,
    ) -> AppResult<PersistedAppData> {
        let snap = self.timer.snapshot();
        let next_muted = !snap.sound_muted;
        let data = self.get_app_data();
        self.timer
            .set_sound_config(data.settings.sound_enabled, next_muted);
        if next_muted {
            self.audio.stop();
        }
        let updated_snap = self.timer.snapshot();
        update_tray(
            &self.tray,
            &updated_snap,
            data.settings.sound_enabled && !next_muted,
            data.settings.floating_enabled,
        );
        let _ = app.emit("app:data-updated", &data);
        Ok(data)
    }

    pub fn register_custom_sound<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        sound: CustomSound,
    ) -> AppResult<PersistedAppData> {
        self.with_data_mut(|guard| {
            guard.custom_sounds.push(sound);
        });
        let updated = self.persist_latest_app_data()?;
        let _ = app.emit("app:data-updated", &updated);
        Ok(updated)
    }

    pub fn delete_custom_sound<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        sound_id: &str,
    ) -> AppResult<PersistedAppData> {
        let (fallback_needed, removed_path) = self.with_data_mut(|guard| {
            let removed_path = guard
                .custom_sounds
                .iter()
                .find(|s| s.id == sound_id)
                .map(|s| PathBuf::from(&s.file_path));
            guard.custom_sounds.retain(|s| s.id != sound_id);
            let mut active_changed = false;
            let active_id = guard.active_profile_id.clone();
            for p in &mut guard.profiles {
                if p.sound_id == sound_id {
                    p.sound_id = "gentle".to_string();
                    if p.id == active_id {
                        active_changed = true;
                    }
                }
            }
            (active_changed, removed_path)
        });
        let updated = self.persist_latest_app_data()?;

        if let Some(path) = removed_path {
            if path.is_file() {
                let _ = std::fs::remove_file(path);
            }
        }
        if fallback_needed {
            if let Some(active) = updated
                .profiles
                .iter()
                .find(|p| p.id == updated.active_profile_id)
                .cloned()
            {
                self.timer.apply_profile(active, false);
            }
        }
        let _ = app.emit("app:data-updated", &updated);
        Ok(updated)
    }

    pub fn reset_to_defaults<R: Runtime>(&self, app: &AppHandle<R>) -> AppResult<PersistedAppData> {
        let defaults = PersistedAppData {
            profiles: default_profiles(),
            ..PersistedAppData::default()
        };
        self.with_data_mut(|guard| {
            *guard = defaults;
            // Preserve onboarding completed so user stays inside the app after reset
            guard.settings.onboarding_completed = true;
        });
        self.floating_pos_dirty.store(false, Ordering::Release);
        let updated = self.persist_latest_app_data()?;
        self.sound_enabled
            .store(updated.settings.sound_enabled, Ordering::Relaxed);
        self.floating_enabled
            .store(updated.settings.floating_enabled, Ordering::Relaxed);

        self.audio.stop();
        let active_profile = updated.profiles[0].clone();
        self.timer.apply_profile(active_profile, true);
        self.timer.set_sound_config(true, false);
        self.timer
            .set_sleep_wake_policy(updated.settings.sleep_wake_policy);
        let _ = self.persistence.clear_session();
        sync_autostart(app, false);
        sync_global_shortcuts(app, &updated.settings.shortcuts);
        set_floating_visible(app, false);

        let _ = app.emit("app:data-updated", &updated);
        Ok(updated)
    }

    pub fn toggle_floating_window<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        visible_override: Option<bool>,
    ) -> AppResult<bool> {
        let next_visible = self.with_data_mut(|guard| {
            self.flush_floating_position_locked(guard);
            let next_visible = visible_override.unwrap_or(!guard.settings.floating_enabled);
            guard.settings.floating_enabled = next_visible;
            next_visible
        });
        let updated = self.persist_latest_app_data()?;
        self.floating_enabled.store(next_visible, Ordering::Relaxed);

        if next_visible {
            apply_floating_config(
                app,
                updated.settings.floating_size,
                updated.settings.floating_always_on_top,
                updated.settings.floating_position,
            );
        }
        set_floating_visible(app, next_visible);

        let snap = self.timer.snapshot();
        update_tray(
            &self.tray,
            &snap,
            updated.settings.sound_enabled && !snap.sound_muted,
            next_visible,
        );
        let _ = app.emit("app:data-updated", &updated);
        Ok(next_visible)
    }

    pub fn close_to_tray(&self) -> bool {
        self.with_data_read(|guard| guard.settings.close_to_tray)
    }

    pub fn record_floating_position(&self, x: i32, y: i32) {
        self.floating_pos_x.store(x, Ordering::Release);
        self.floating_pos_y.store(y, Ordering::Release);
        self.floating_pos_dirty.store(true, Ordering::Release);
    }

    pub fn save_current_state_on_exit(&self) {
        self.audio.stop();
        self.audio.shutdown();
        let session = self.timer.current_session();
        let _ = self.persistence.save_session(&session);
        let _ = self.persist_latest_app_data();
    }

    pub fn shutdown_and_exit<R: Runtime>(&self, app: &AppHandle<R>) {
        self.is_quitting.store(true, Ordering::SeqCst);
        self.save_current_state_on_exit();
        app.exit(0);
    }
}

pub fn resolve_custom_sound_path(sound_id: &str, custom_sounds: &[CustomSound]) -> Option<PathBuf> {
    if !sound_id.starts_with("custom:") {
        return None;
    }
    custom_sounds
        .iter()
        .find(|s| s.id == sound_id)
        .map(|s| PathBuf::from(&s.file_path))
}
