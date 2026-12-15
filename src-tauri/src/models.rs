use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
pub const MIN_INTERVAL_SECONDS: u32 = 5;
pub const MAX_INTERVAL_SECONDS: u32 = 24 * 60 * 60;
pub const MIN_ALARM_SECONDS: u32 = 1;
pub const MAX_ALARM_SECONDS: u32 = 300;
pub const DEFAULT_PROFILE_ID: &str = "deep-work";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TimerStatus {
    Idle,
    Running,
    Paused,
    Alarm,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemePreference {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccentColor {
    Slate,
    Teal,
    Amber,
    Rose,
    Mono,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SleepWakePolicy {
    NotifyOnce,
    SkipMissed,
    RestartFresh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FloatingSize {
    Compact,
    Standard,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TimerSnapshot {
    pub status: TimerStatus,
    pub active_profile_id: String,
    pub active_profile_name: String,
    pub interval_duration_ms: u64,
    pub remaining_ms: u64,
    pub elapsed_ms: u64,
    pub progress: f64,
    pub alarm_duration_secs: u32,
    pub alarm_remaining_ms: u64,
    pub repeat_enabled: bool,
    pub sound_id: String,
    pub sound_muted: bool,
    pub volume: u8,
    pub cycle_count: u64,
    pub next_reminder_epoch_ms: Option<u64>,
    pub missed_intervals_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TimerProfile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_built_in: bool,
    pub interval_seconds: u32,
    pub alarm_duration_secs: u32,
    pub sound_id: String,
    pub volume: u8,
    pub repeat_enabled: bool,
    pub notifications_enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CustomSound {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub file_path: String,
    #[serde(default)]
    pub missing: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutConfig {
    pub start_pause: String,
    pub restart: String,
    pub skip: String,
    pub show_hide: String,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            start_pause: "CommandOrControl+Shift+Space".to_string(),
            restart: "CommandOrControl+Shift+R".to_string(),
            skip: "CommandOrControl+Shift+S".to_string(),
            show_hide: "CommandOrControl+Shift+I".to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub theme: ThemePreference,
    pub accent_color: AccentColor,
    pub compact_mode: bool,
    pub start_on_login: bool,
    pub close_to_tray: bool,
    pub launch_minimized: bool,
    pub restore_session: bool,
    pub default_profile_id: String,
    pub onboarding_completed: bool,
    pub sleep_wake_policy: SleepWakePolicy,
    pub sound_enabled: bool,
    pub notifications_enabled: bool,
    pub notify_on_alarm: bool,
    pub notify_on_missed_interval: bool,
    pub notify_on_session_restored: bool,
    pub prominent_alarm_overlay: bool,
    pub floating_enabled: bool,
    pub floating_always_on_top: bool,
    pub floating_size: FloatingSize,
    pub floating_opacity: u8,
    pub floating_position: Option<WindowPosition>,
    pub shortcuts: ShortcutConfig,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreference::System,
            accent_color: AccentColor::Slate,
            compact_mode: false,
            start_on_login: false,
            close_to_tray: true,
            launch_minimized: false,
            restore_session: true,
            default_profile_id: DEFAULT_PROFILE_ID.to_string(),
            onboarding_completed: false,
            sleep_wake_policy: SleepWakePolicy::NotifyOnce,
            sound_enabled: true,
            notifications_enabled: true,
            notify_on_alarm: true,
            notify_on_missed_interval: true,
            notify_on_session_restored: true,
            prominent_alarm_overlay: true,
            floating_enabled: false,
            floating_always_on_top: true,
            floating_size: FloatingSize::Standard,
            floating_opacity: 95,
            floating_position: None,
            shortcuts: ShortcutConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedAppData {
    pub schema_version: u32,
    pub settings: AppSettings,
    pub profiles: Vec<TimerProfile>,
    pub active_profile_id: String,
    pub custom_sounds: Vec<CustomSound>,
}

impl Default for PersistedAppData {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            settings: AppSettings::default(),
            profiles: default_profiles(),
            active_profile_id: DEFAULT_PROFILE_ID.to_string(),
            custom_sounds: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PersistedTimerSession {
    pub status: TimerStatus,
    pub active_profile_id: String,
    pub interval_duration_ms: u64,
    pub remaining_ms: u64,
    pub cycle_count: u64,
    pub saved_at_epoch_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SwitchProfileResult {
    pub switched: bool,
    pub requires_confirmation: bool,
    pub app_data: PersistedAppData,
    pub timer: TimerSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissedIntervalNotice {
    pub missed_count: u32,
    pub policy: SleepWakePolicy,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppMetadata {
    pub version: String,
    pub license: String,
    pub repository_url: String,
    pub platform: String,
}

pub fn default_profiles() -> Vec<TimerProfile> {
    vec![
        TimerProfile {
            id: "deep-work".to_string(),
            name: "Deep Work".to_string(),
            description: "Focused work block with gentle interval chime".to_string(),
            is_built_in: true,
            interval_seconds: 30 * 60,
            alarm_duration_secs: 10,
            sound_id: "gentle".to_string(),
            volume: 70,
            repeat_enabled: true,
            notifications_enabled: true,
        },
        TimerProfile {
            id: "movement".to_string(),
            name: "Movement".to_string(),
            description: "Stand up and move around regularly".to_string(),
            is_built_in: true,
            interval_seconds: 45 * 60,
            alarm_duration_secs: 10,
            sound_id: "softBell".to_string(),
            volume: 70,
            repeat_enabled: true,
            notifications_enabled: true,
        },
        TimerProfile {
            id: "hydration".to_string(),
            name: "Hydration".to_string(),
            description: "Take a sip of water".to_string(),
            is_built_in: true,
            interval_seconds: 30 * 60,
            alarm_duration_secs: 8,
            sound_id: "gentle".to_string(),
            volume: 65,
            repeat_enabled: true,
            notifications_enabled: true,
        },
        TimerProfile {
            id: "eye-break".to_string(),
            name: "Eye Break".to_string(),
            description: "Look away at 20 feet for 20 seconds".to_string(),
            is_built_in: true,
            interval_seconds: 20 * 60,
            alarm_duration_secs: 8,
            sound_id: "softBell".to_string(),
            volume: 60,
            repeat_enabled: true,
            notifications_enabled: true,
        },
        TimerProfile {
            id: "stretching".to_string(),
            name: "Stretching".to_string(),
            description: "Quick neck, shoulder, and wrist stretch".to_string(),
            is_built_in: true,
            interval_seconds: 60 * 60,
            alarm_duration_secs: 12,
            sound_id: "classic".to_string(),
            volume: 75,
            repeat_enabled: true,
            notifications_enabled: true,
        },
        TimerProfile {
            id: "custom".to_string(),
            name: "Custom".to_string(),
            description: "Personal recurring interval".to_string(),
            is_built_in: true,
            interval_seconds: 15 * 60,
            alarm_duration_secs: 10,
            sound_id: "digital".to_string(),
            volume: 70,
            repeat_enabled: true,
            notifications_enabled: true,
        },
    ]
}

pub fn validate_profile(profile: &TimerProfile) -> AppResult<()> {
    if profile.id.trim().is_empty() {
        return Err(AppError::Validation("Profile ID cannot be empty".into()));
    }
    if profile.name.trim().is_empty() || profile.name.trim().len() > 40 {
        return Err(AppError::Validation(
            "Profile name must be between 1 and 40 characters".into(),
        ));
    }
    if profile.interval_seconds < MIN_INTERVAL_SECONDS
        || profile.interval_seconds > MAX_INTERVAL_SECONDS
    {
        return Err(AppError::Validation(format!(
            "Interval must be between {}s and {}s",
            MIN_INTERVAL_SECONDS, MAX_INTERVAL_SECONDS
        )));
    }
    if profile.alarm_duration_secs < MIN_ALARM_SECONDS
        || profile.alarm_duration_secs > MAX_ALARM_SECONDS
    {
        return Err(AppError::Validation(format!(
            "Alarm duration must be between {}s and {}s",
            MIN_ALARM_SECONDS, MAX_ALARM_SECONDS
        )));
    }
    if profile.volume > 100 {
        return Err(AppError::Validation(
            "Volume must be between 0 and 100".into(),
        ));
    }
    if profile.sound_id.trim().is_empty() {
        return Err(AppError::Validation(
            "Sound selection cannot be empty".into(),
        ));
    }
    Ok(())
}

pub fn sanitize_settings(mut settings: AppSettings) -> AppSettings {
    settings.floating_opacity = settings.floating_opacity.clamp(50, 100);
    if settings.default_profile_id.trim().is_empty() {
        settings.default_profile_id = DEFAULT_PROFILE_ID.to_string();
    }
    settings
}

pub fn now_epoch_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
