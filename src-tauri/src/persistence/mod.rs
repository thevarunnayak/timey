use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::error::AppResult;
use crate::models::{
    default_profiles, now_epoch_ms, sanitize_settings, validate_profile, PersistedAppData,
    PersistedTimerSession,
};

const APP_DATA_FILE: &str = "app_data.json";
const SESSION_FILE: &str = "session.json";
const SOUNDS_DIR: &str = "sounds";

#[derive(Debug, Clone)]
pub struct PersistenceStore {
    base_dir: PathBuf,
    io_lock: Arc<Mutex<()>>,
}

impl PersistenceStore {
    pub fn new(base_dir: PathBuf) -> AppResult<Self> {
        fs::create_dir_all(&base_dir)?;
        fs::create_dir_all(base_dir.join(SOUNDS_DIR))?;
        Ok(Self {
            base_dir,
            io_lock: Arc::new(Mutex::new(())),
        })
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
}
