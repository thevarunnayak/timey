use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::error::AppResult;
use crate::models::{
    default_profiles, now_epoch_ms, sanitize_settings, validate_and_normalize_schedule,
    validate_profile, DailySchedule, PersistedAppData, PersistedTimerSession,
};

const APP_DATA_FILE: &str = "app_data.json";
const SESSION_FILE: &str = "session.json";
const SOUNDS_DIR: &str = "sounds";

pub trait PersistenceFaultHook: std::fmt::Debug + Send + Sync {
    fn before_save_app_data(&self) -> AppResult<()> {
        Ok(())
    }

    fn before_clear_session(&self) -> AppResult<()> {
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct PersistenceStore {
    base_dir: PathBuf,
    io_lock: Arc<Mutex<()>>,
    fault_hook: Option<Arc<dyn PersistenceFaultHook>>,
}

impl PersistenceStore {
    pub fn new(base_dir: PathBuf) -> AppResult<Self> {
        fs::create_dir_all(&base_dir)?;
        fs::create_dir_all(base_dir.join(SOUNDS_DIR))?;
        Ok(Self {
            base_dir,
            io_lock: Arc::new(Mutex::new(())),
            fault_hook: None,
        })
    }

    pub fn with_fault_hook(mut self, hook: Arc<dyn PersistenceFaultHook>) -> Self {
        self.fault_hook = Some(hook);
        self
    }

    pub fn app_data_path(&self) -> PathBuf {
        self.base_dir.join(APP_DATA_FILE)
    }

    pub fn session_path(&self) -> PathBuf {
        self.base_dir.join(SESSION_FILE)
    }

    pub fn sounds_dir(&self) -> PathBuf {
        self.base_dir.join(SOUNDS_DIR)
    }

    pub fn load_app_data(&self) -> PersistedAppData {
        let path = self.app_data_path();
        if !path.exists() {
            return PersistedAppData::default();
        }

        match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<PersistedAppData>(&raw) {
                Ok(mut parsed) => {
                    parsed.settings = sanitize_settings(parsed.settings);
                    // Retain valid profiles; ensure built-ins exist if profiles list was emptied.
                    parsed
                        .profiles
                        .retain(|profile| validate_profile(profile).is_ok());
                    if parsed.profiles.is_empty() {
                        parsed.profiles = default_profiles();
                    }
                    if !parsed
                        .profiles
                        .iter()
                        .any(|p| p.id == parsed.active_profile_id)
                    {
                        parsed.active_profile_id = parsed.profiles[0].id.clone();
                    }
                    if !parsed
                        .profiles
                        .iter()
                        .any(|p| p.id == parsed.settings.default_profile_id)
                    {
                        parsed.settings.default_profile_id = parsed.profiles[0].id.clone();
                    }
                    for sound in &mut parsed.custom_sounds {
                        sound.missing = !Path::new(&sound.file_path).is_file();
                    }
                    parsed.daily_schedule = match validate_and_normalize_schedule(
                        parsed.daily_schedule.clone(),
                    ) {
                        Ok(valid) => valid,
                        Err(err) => {
                            log::warn!(
                                    "Invalid persisted dailySchedule ({}); resetting schedule to disabled defaults",
                                    err
                                );
                            DailySchedule::default()
                        }
                    };
                    parsed
                }
                Err(err) => {
                    log::warn!(
                        "Corrupted app_data.json ({}); backing up and restoring defaults",
                        err
                    );
                    self.backup_corrupted_file(&path);
                    PersistedAppData::default()
                }
            },
            Err(err) => {
                log::warn!("Failed reading app_data.json ({}); using defaults", err);
                PersistedAppData::default()
            }
        }
    }

    pub fn save_app_data(&self, data: &PersistedAppData) -> AppResult<()> {
        if let Some(hook) = &self.fault_hook {
            hook.before_save_app_data()?;
        }
        let json = serde_json::to_string_pretty(data)?;
        self.atomic_write(&self.app_data_path(), json.as_bytes())
    }

    pub fn load_session(&self) -> Option<PersistedTimerSession> {
        let path = self.session_path();
        if !path.exists() {
            return None;
        }
        match fs::read_to_string(&path) {
            Ok(raw) => match serde_json::from_str::<PersistedTimerSession>(&raw) {
                Ok(session) => Some(session),
                Err(err) => {
                    log::warn!("Corrupted session.json ({}); backing up", err);
                    self.backup_corrupted_file(&path);
                    None
                }
            },
            Err(err) => {
                log::warn!("Failed reading session.json: {}", err);
                None
            }
        }
    }

    pub fn save_session(&self, session: &PersistedTimerSession) -> AppResult<()> {
        let json = serde_json::to_string_pretty(session)?;
        self.atomic_write(&self.session_path(), json.as_bytes())
    }

    pub fn clear_session(&self) -> AppResult<()> {
        let _io_guard = self.io_lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(hook) = &self.fault_hook {
            hook.before_clear_session()?;
        }
        let path = self.session_path();
        if path.exists() {
            fs::remove_file(path)?;
        }
        Ok(())
    }

    fn backup_corrupted_file(&self, path: &Path) {
        if let Some(file_name) = path.file_name().and_then(|s| s.to_str()) {
            let backup_name = format!("{}.corrupt.{}.bak", file_name, now_epoch_ms());
            let backup_path = self.base_dir.join(backup_name);
            if let Err(err) = fs::rename(path, &backup_path) {
                log::error!("Failed backing up corrupted file {:?}: {}", path, err);
            }
        }
    }

    fn atomic_write(&self, target: &Path, bytes: &[u8]) -> AppResult<()> {
        let _io_guard = self.io_lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = target.with_extension("tmp");
        fs::write(&tmp_path, bytes)?;
        fs::rename(&tmp_path, target)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn restores_defaults_and_backs_up_corrupt_json() {
        let dir = tempdir().expect("tempdir");
        let store = PersistenceStore::new(dir.path().to_path_buf()).expect("store");
        fs::write(store.app_data_path(), "{not valid json!!!").expect("write corrupt");

        let loaded = store.load_app_data();
        assert_eq!(loaded, PersistedAppData::default());
        assert!(!store.app_data_path().exists());

        let backups: Vec<_> = fs::read_dir(dir.path())
            .expect("read dir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt."))
            .collect();
        assert_eq!(backups.len(), 1);
    }

    #[test]
    fn persists_and_reloads_app_data_and_session() {
        let dir = tempdir().expect("tempdir");
        let store = PersistenceStore::new(dir.path().to_path_buf()).expect("store");

        let mut data = PersistedAppData::default();
        data.settings.floating_opacity = 80;
        store.save_app_data(&data).expect("save app data");

        let reloaded = store.load_app_data();
        assert_eq!(reloaded.settings.floating_opacity, 80);

        let session = PersistedTimerSession {
            status: crate::models::TimerStatus::Paused,
            active_profile_id: "deep-work".to_string(),
            interval_duration_ms: 1_800_000,
            remaining_ms: 900_000,
            cycle_count: 2,
            saved_at_epoch_ms: 123456,
            session_source: crate::models::SessionSource::Manual,
            consumed_schedule_slot_ms: None,
            consumed_schedule_occurrence: None,
            consumed_schedule_history: Vec::new(),
            reset_epoch: 0,
        };
        store.save_session(&session).expect("save session");
        assert_eq!(store.load_session(), Some(session));
    }

    #[test]
    fn concurrent_saves_preserve_valid_json_without_corruption() {
        use std::sync::Arc;
        use std::thread;

        let dir = tempdir().expect("tempdir");
        let store = Arc::new(PersistenceStore::new(dir.path().to_path_buf()).expect("store"));
        let mut handles = Vec::new();
        for idx in 0..8 {
            let s = Arc::clone(&store);
            handles.push(thread::spawn(move || {
                let mut data = PersistedAppData::default();
                data.settings.floating_opacity = 60 + idx;
                s.save_app_data(&data).expect("concurrent save");
            }));
        }
        for handle in handles {
            handle.join().expect("thread join");
        }

        let reloaded = store.load_app_data();
        assert!((60..68).contains(&reloaded.settings.floating_opacity));
    }

    #[test]
    fn loads_legacy_persisted_data_without_daily_schedule_as_disabled() {
        let dir = tempdir().expect("tempdir");
        let store = PersistenceStore::new(dir.path().to_path_buf()).expect("store");

        let legacy_app = PersistedAppData::default();
        let mut raw_value = serde_json::to_value(&legacy_app).expect("to value");
        raw_value
            .as_object_mut()
            .expect("obj")
            .remove("dailySchedule");
        fs::write(
            store.app_data_path(),
            serde_json::to_string_pretty(&raw_value).expect("json"),
        )
        .expect("write legacy app_data");

        let loaded = store.load_app_data();
        assert!(!loaded.daily_schedule.enabled);
        assert_eq!(loaded.daily_schedule, DailySchedule::default());
        assert_eq!(loaded.session_reset_epoch, 0);

        // Legacy session JSON without sessionSource or resetEpoch defaults to Manual and epoch 0
        let legacy_session = r#"{
            "status": "paused",
            "activeProfileId": "deep-work",
            "intervalDurationMs": 1800000,
            "remainingMs": 900000,
            "cycleCount": 1,
            "savedAtEpochMs": 1000
        }"#;
        fs::write(store.session_path(), legacy_session).expect("write legacy session");
        let loaded_session = store.load_session().expect("load legacy session");
        assert_eq!(
            loaded_session.session_source,
            crate::models::SessionSource::Manual
        );
        assert_eq!(loaded_session.reset_epoch, 0);
    }

    #[test]
    fn invalid_persisted_daily_schedule_falls_back_safely_without_losing_settings() {
        let dir = tempdir().expect("tempdir");
        let store = PersistenceStore::new(dir.path().to_path_buf()).expect("store");

        let mut app = PersistedAppData::default();
        app.settings.floating_opacity = 72;
        app.daily_schedule.enabled = true;
        app.daily_schedule.start_minutes_local = 1000;
        app.daily_schedule.end_minutes_local = 600; // invalid end <= start
        store.save_app_data(&app).expect("write invalid schedule");

        let loaded = store.load_app_data();
        assert_eq!(loaded.settings.floating_opacity, 72);
        assert!(!loaded.daily_schedule.enabled);
    }

    #[test]
    fn persists_consumed_schedule_history_and_migrates_legacy_session() {
        let dir = tempdir().expect("tempdir");
        let store = PersistenceStore::new(dir.path().to_path_buf()).expect("store");

        let occ = crate::models::ScheduleOccurrenceKey {
            local_date: "2026-12-16".to_string(),
            start_minutes_local: 600,
            end_minutes_local: 900,
            interval_minutes: 15,
            window_end_epoch_ms: Some(1_797_433_200_000),
        };
        let session = PersistedTimerSession {
            status: crate::models::TimerStatus::Running,
            active_profile_id: "deep-work".to_string(),
            interval_duration_ms: 900_000,
            remaining_ms: 600_000,
            cycle_count: 1,
            saved_at_epoch_ms: 1_797_416_100_000,
            session_source: crate::models::SessionSource::Schedule,
            consumed_schedule_slot_ms: Some(1_797_416_100_000),
            consumed_schedule_occurrence: Some(occ.clone()),
            consumed_schedule_history: vec![crate::models::ConsumedScheduleOccurrence {
                occurrence: occ.clone(),
                consumed_through_slot_ms: 1_797_416_100_000,
                updated_at_epoch_ms: 1_797_416_100_000,
            }],
            reset_epoch: 0,
        };
        store.save_session(&session).expect("save history session");
        assert_eq!(store.load_session(), Some(session));

        // Pre-history session JSON with only single-occurrence fields deserializes cleanly
        let legacy_single_occ = r#"{
            "status": "running",
            "activeProfileId": "deep-work",
            "intervalDurationMs": 900000,
            "remainingMs": 600000,
            "cycleCount": 1,
            "savedAtEpochMs": 1797416100000,
            "sessionSource": "schedule",
            "consumedScheduleSlotMs": 1797416100000,
            "consumedScheduleOccurrence": {
                "localDate": "2026-12-16",
                "startMinutesLocal": 600,
                "endMinutesLocal": 900,
                "intervalMinutes": 15,
                "windowEndEpochMs": 1797433200000
            }
        }"#;
        fs::write(store.session_path(), legacy_single_occ).expect("write legacy single occ");
        let loaded = store.load_session().expect("load legacy single occ");
        assert!(loaded.consumed_schedule_history.is_empty());
        assert_eq!(loaded.consumed_schedule_occurrence, Some(occ));
    }
}
