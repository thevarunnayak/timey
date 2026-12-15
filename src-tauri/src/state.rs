use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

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
use crate::windows::{apply_floating_config, set_floating_visible};

pub struct AppState {
    pub persistence: PersistenceStore,
    pub data: Mutex<PersistedAppData>,
    pub timer: Arc<TimerEngine>,
    pub audio: Arc<AudioEngine>,
    pub tray: Mutex<Option<TrayController>>,
    pub is_quitting: AtomicBool,
}

struct TauriEffectHandler<R: Runtime> {
    app: AppHandle<R>,
}

impl<R: Runtime> EffectHandler for TauriEffectHandler<R> {
    fn handle_effects(&self, effects: Vec<EngineEffect>) {
        let Some(state) = self.app.try_state::<AppState>() else {
            return;
        };

        let (settings, custom_sounds) = {
            let guard = state.data.lock().unwrap_or_else(|e| e.into_inner());
            (guard.settings.clone(), guard.custom_sounds.clone())
        };

        for effect in effects {
            match effect {
                EngineEffect::StateChanged(snapshot) => {
                    let sound_on = settings.sound_enabled && !snapshot.sound_muted;
                    update_tray(&state.tray, &snapshot, sound_on, settings.floating_enabled);
                    let _ = self.app.emit("timer:state", &snapshot);
                }
                EngineEffect::AlarmStarted { snapshot, profile } => {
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

        let audio = Arc::new(AudioEngine::new());
        let handler: Arc<dyn EffectHandler> = Arc::new(TauriEffectHandler { app: app.clone() });
        let timer = TimerEngine::new(
            active_profile,
            data.settings.sound_enabled,
            data.settings.sleep_wake_policy,
            handler,
        );

        Self {
            persistence,
            data: Mutex::new(data),
            timer,
            audio,
            tray: Mutex::new(None),
            is_quitting: AtomicBool::new(false),
        }
    }

    pub fn restore_previous_session_if_enabled(&self) {
        let should_restore = {
            let guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            guard.settings.restore_session
        };
        if !should_restore {
            return;
        }
        if let Some(session) = self.persistence.load_session() {
            let profile = {
                let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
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
            };
            if let Some(p) = profile {
                self.timer.apply_profile(p, false);
                self.timer.restore_session(&session);
            }
        }
    }

    pub fn get_app_data(&self) -> PersistedAppData {
        self.data.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn update_settings<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        incoming: AppSettings,
    ) -> AppResult<PersistedAppData> {
        let sanitized = sanitize_settings(incoming);
        let (updated, prev_shortcuts, prev_autostart) = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            let prev_shortcuts = guard.settings.shortcuts.clone();
            let prev_autostart = guard.settings.start_on_login;
            guard.settings = sanitized;
            self.persistence.save_app_data(&guard)?;
            (guard.clone(), prev_shortcuts, prev_autostart)
        };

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

        apply_floating_config(
            app,
            updated.settings.floating_size,
            updated.settings.floating_always_on_top,
            updated.settings.floating_position,
        );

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

        let (updated, is_active) = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(existing) = guard.profiles.iter_mut().find(|p| p.id == profile.id) {
                profile.is_built_in = existing.is_built_in;
                *existing = profile.clone();
            } else {
                profile.is_built_in = false;
                guard.profiles.push(profile.clone());
            }
            let is_active = guard.active_profile_id == profile.id;
            self.persistence.save_app_data(&guard)?;
            (guard.clone(), is_active)
        };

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
        let (updated, switched_to) = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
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
            self.persistence.save_app_data(&guard)?;
            (guard.clone(), switched_to)
        };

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
        let (target_profile, current_data) = {
            let guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            let found = guard
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .cloned()
                .ok_or_else(|| AppError::NotFound(profile_id.to_string()))?;
            (found, guard.clone())
        };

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

        let updated = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            guard.active_profile_id = target_profile.id.clone();
            self.persistence.save_app_data(&guard)?;
            guard.clone()
        };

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

        let updated_profile = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            let active_id = guard.active_profile_id.clone();
            let profile = guard
                .profiles
                .iter_mut()
                .find(|p| p.id == active_id)
                .ok_or_else(|| AppError::NotFound(active_id.clone()))?;
            profile.interval_seconds = interval_seconds;
            validate_profile(profile)?;
            let cloned = profile.clone();
            self.persistence.save_app_data(&guard)?;
            cloned
        };

        let updated = self.get_app_data();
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
        let updated = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            guard.custom_sounds.push(sound);
            self.persistence.save_app_data(&guard)?;
            guard.clone()
        };
        let _ = app.emit("app:data-updated", &updated);
        Ok(updated)
    }

    pub fn delete_custom_sound<R: Runtime>(
        &self,
        app: &AppHandle<R>,
        sound_id: &str,
    ) -> AppResult<PersistedAppData> {
        let (updated, fallback_needed, removed_path) = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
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
            self.persistence.save_app_data(&guard)?;
            (guard.clone(), active_changed, removed_path)
        };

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
        let updated = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            *guard = defaults;
            // Preserve onboarding completed so user stays inside the app after reset
            guard.settings.onboarding_completed = true;
            self.persistence.save_app_data(&guard)?;
            guard.clone()
        };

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
        let (next_visible, updated) = {
            let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
            let next_visible = visible_override.unwrap_or(!guard.settings.floating_enabled);
            guard.settings.floating_enabled = next_visible;
            self.persistence.save_app_data(&guard)?;
            (next_visible, guard.clone())
        };

        apply_floating_config(
            app,
            updated.settings.floating_size,
            updated.settings.floating_always_on_top,
            updated.settings.floating_position,
        );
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

    pub fn record_floating_position(&self, x: i32, y: i32) {
        let mut guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
        guard.settings.floating_position = Some(WindowPosition { x, y });
    }

    pub fn save_current_state_on_exit(&self) {
        self.audio.stop();
        self.audio.shutdown();
        let session = self.timer.current_session();
        let _ = self.persistence.save_session(&session);
        let guard = self.data.lock().unwrap_or_else(|e| e.into_inner());
        let _ = self.persistence.save_app_data(&guard);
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
