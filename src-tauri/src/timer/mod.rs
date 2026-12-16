use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

use crate::error::{AppError, AppResult};
use crate::models::{
    now_epoch_ms, MissedIntervalNotice, PersistedTimerSession, SleepWakePolicy, TimerProfile,
    TimerSnapshot, TimerStatus,
};

const UI_TICK_MS: u64 = 1000;
const SLEEP_JUMP_THRESHOLD_MS: u64 = 15_000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct EmittedUiKey {
    status: TimerStatus,
    active_profile_id: String,
    interval_duration_ms: u64,
    displayed_remaining_secs: u64,
    displayed_alarm_secs: u64,
    repeat_enabled: bool,
    sound_id: String,
    sound_muted: bool,
    volume: u8,
    cycle_count: u64,
    missed_intervals_count: u32,
}

impl EmittedUiKey {
    fn from_snapshot(snap: &TimerSnapshot) -> Self {
        Self {
            status: snap.status,
            active_profile_id: snap.active_profile_id.clone(),
            interval_duration_ms: snap.interval_duration_ms,
            displayed_remaining_secs: snap.remaining_ms.div_ceil(1000),
            displayed_alarm_secs: snap.alarm_remaining_ms.div_ceil(1000),
            repeat_enabled: snap.repeat_enabled,
            sound_id: snap.sound_id.clone(),
            sound_muted: snap.sound_muted,
            volume: snap.volume,
            cycle_count: snap.cycle_count,
            missed_intervals_count: snap.missed_intervals_count,
        }
    }
}

fn delay_to_next_second_boundary(remaining_ms: u64) -> Duration {
    if remaining_ms == 0 {
        return Duration::from_millis(UI_TICK_MS);
    }
    let rem_in_sec = remaining_ms % 1000;
    let boundary_ms = if rem_in_sec == 0 { 1000 } else { rem_in_sec };
    Duration::from_millis(boundary_ms.clamp(1, UI_TICK_MS))
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineEffect {
    StateChanged(TimerSnapshot),
    AlarmStarted {
        snapshot: TimerSnapshot,
        profile: TimerProfile,
    },
    AlarmStopped,
    MissedInterval(MissedIntervalNotice),
    PersistSession(PersistedTimerSession),
}

#[derive(Debug)]
pub struct TimerCore {
    status: TimerStatus,
    profile: TimerProfile,
    interval_duration_ms: u64,
    remaining_ms: u64,
    alarm_remaining_ms: u64,
    interval_deadline: Option<Instant>,
    alarm_deadline: Option<Instant>,
    last_monotonic: Instant,
    last_wall_ms: u64,
    cycle_count: u64,
    missed_intervals_count: u32,
    generation: u64,
    sound_enabled: bool,
    sound_muted: bool,
    sleep_wake_policy: SleepWakePolicy,
    last_emitted_ui: Option<EmittedUiKey>,
}

impl TimerCore {
    pub fn new(
        profile: TimerProfile,
        sound_enabled: bool,
        sleep_wake_policy: SleepWakePolicy,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Self {
        let interval_duration_ms = u64::from(profile.interval_seconds) * 1000;
        Self {
            status: TimerStatus::Idle,
            profile,
            interval_duration_ms,
            remaining_ms: interval_duration_ms,
            alarm_remaining_ms: 0,
            interval_deadline: None,
            alarm_deadline: None,
            last_monotonic: now_mono,
            last_wall_ms: now_wall_ms,
            cycle_count: 0,
            missed_intervals_count: 0,
            generation: 0,
            sound_enabled,
            sound_muted: false,
            sleep_wake_policy,
            last_emitted_ui: None,
        }
    }

    pub fn snapshot(&self, now_mono: Instant, now_wall_ms: u64) -> TimerSnapshot {
        let remaining_ms = match self.status {
            TimerStatus::Running => self
                .interval_deadline
                .map(|d| d.saturating_duration_since(now_mono).as_millis() as u64)
                .unwrap_or(self.remaining_ms),
            TimerStatus::Alarm => {
                if self.profile.repeat_enabled {
                    self.interval_deadline
                        .map(|d| d.saturating_duration_since(now_mono).as_millis() as u64)
                        .unwrap_or(self.remaining_ms)
                } else {
                    0
                }
            }
            TimerStatus::Idle => self.interval_duration_ms,
            TimerStatus::Paused | TimerStatus::Stopped => self.remaining_ms,
        };

        let alarm_remaining_ms = match self.status {
            TimerStatus::Alarm => self
                .alarm_deadline
                .map(|d| d.saturating_duration_since(now_mono).as_millis() as u64)
                .unwrap_or(self.alarm_remaining_ms),
            _ => 0,
        };

        let elapsed_ms = self.interval_duration_ms.saturating_sub(remaining_ms);
        let progress = if self.interval_duration_ms == 0 {
            0.0
        } else if self.status == TimerStatus::Alarm && !self.profile.repeat_enabled {
            1.0
        } else {
            (elapsed_ms as f64 / self.interval_duration_ms as f64).clamp(0.0, 1.0)
        };

        let next_reminder_epoch_ms = if self.status == TimerStatus::Running
            || (self.status == TimerStatus::Alarm && self.profile.repeat_enabled)
        {
            Some(now_wall_ms.saturating_add(remaining_ms))
        } else {
            None
        };

        TimerSnapshot {
            status: self.status,
            active_profile_id: self.profile.id.clone(),
            active_profile_name: self.profile.name.clone(),
            interval_duration_ms: self.interval_duration_ms,
            remaining_ms,
            elapsed_ms,
            progress,
            alarm_duration_secs: self.profile.alarm_duration_secs,
            alarm_remaining_ms,
            repeat_enabled: self.profile.repeat_enabled,
            sound_id: self.profile.sound_id.clone(),
            sound_muted: self.sound_muted,
            volume: self.profile.volume,
            cycle_count: self.cycle_count,
            next_reminder_epoch_ms,
            missed_intervals_count: self.missed_intervals_count,
        }
    }

    pub fn to_persisted_session(
        &self,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> PersistedTimerSession {
        let snap = self.snapshot(now_mono, now_wall_ms);
        PersistedTimerSession {
            status: self.status,
            active_profile_id: self.profile.id.clone(),
            interval_duration_ms: self.interval_duration_ms,
            remaining_ms: snap.remaining_ms,
            cycle_count: self.cycle_count,
            saved_at_epoch_ms: now_wall_ms,
        }
    }

    pub fn is_active(&self) -> bool {
        matches!(
            self.status,
            TimerStatus::Running | TimerStatus::Paused | TimerStatus::Alarm
        )
    }

    pub fn start(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        if !matches!(self.status, TimerStatus::Idle | TimerStatus::Stopped) {
            return Err(AppError::InvalidTransition(format!(
                "Cannot start timer while in {:?} state",
                self.status
            )));
        }
        self.missed_intervals_count = 0;
        self.remaining_ms = self.interval_duration_ms;
        self.alarm_remaining_ms = 0;
        self.status = TimerStatus::Running;
        self.generation = self.generation.wrapping_add(1);
        self.interval_deadline = Some(now_mono + Duration::from_millis(self.remaining_ms));
        self.alarm_deadline = None;
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let snap = self.snapshot(now_mono, now_wall_ms);
        let mut effects = vec![EngineEffect::PersistSession(
            self.to_persisted_session(now_mono, now_wall_ms),
        )];
        self.push_state_changed_always(snap, &mut effects);
        Ok(effects)
    }

    pub fn pause(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        if self.status != TimerStatus::Running {
            return Err(AppError::InvalidTransition(format!(
                "Cannot pause timer while in {:?} state",
                self.status
            )));
        }
        let remaining = self
            .interval_deadline
            .map(|d| d.saturating_duration_since(now_mono).as_millis() as u64)
            .unwrap_or(self.remaining_ms);
        self.remaining_ms = remaining.max(1);
        self.interval_deadline = None;
        self.alarm_deadline = None;
        self.status = TimerStatus::Paused;
        self.generation = self.generation.wrapping_add(1);
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let snap = self.snapshot(now_mono, now_wall_ms);
        let mut effects = vec![EngineEffect::PersistSession(
            self.to_persisted_session(now_mono, now_wall_ms),
        )];
        self.push_state_changed_always(snap, &mut effects);
        Ok(effects)
    }

    pub fn resume(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        if self.status != TimerStatus::Paused {
            return Err(AppError::InvalidTransition(format!(
                "Cannot resume timer while in {:?} state",
                self.status
            )));
        }
        self.status = TimerStatus::Running;
        self.generation = self.generation.wrapping_add(1);
        self.interval_deadline = Some(now_mono + Duration::from_millis(self.remaining_ms.max(1)));
        self.alarm_deadline = None;
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let snap = self.snapshot(now_mono, now_wall_ms);
        let mut effects = vec![EngineEffect::PersistSession(
            self.to_persisted_session(now_mono, now_wall_ms),
        )];
        self.push_state_changed_always(snap, &mut effects);
        Ok(effects)
    }

    pub fn restart(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        let was_alarm = self.status == TimerStatus::Alarm;
        self.missed_intervals_count = 0;
        self.remaining_ms = self.interval_duration_ms;
        self.alarm_remaining_ms = 0;
        self.status = TimerStatus::Running;
        self.generation = self.generation.wrapping_add(1);
        self.interval_deadline = Some(now_mono + Duration::from_millis(self.interval_duration_ms));
        self.alarm_deadline = None;
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let mut effects = Vec::new();
        if was_alarm {
            effects.push(EngineEffect::AlarmStopped);
        }
        effects.push(EngineEffect::PersistSession(
            self.to_persisted_session(now_mono, now_wall_ms),
        ));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        Ok(effects)
    }

    pub fn stop(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        if matches!(self.status, TimerStatus::Idle | TimerStatus::Stopped) {
            return Err(AppError::InvalidTransition(format!(
                "Cannot stop timer while in {:?} state",
                self.status
            )));
        }
        let was_alarm = self.status == TimerStatus::Alarm;
        self.status = TimerStatus::Stopped;
        self.remaining_ms = self.interval_duration_ms;
        self.alarm_remaining_ms = 0;
        self.interval_deadline = None;
        self.alarm_deadline = None;
        self.generation = self.generation.wrapping_add(1);
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let mut effects = Vec::new();
        if was_alarm {
            effects.push(EngineEffect::AlarmStopped);
        }
        effects.push(EngineEffect::PersistSession(
            self.to_persisted_session(now_mono, now_wall_ms),
        ));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        Ok(effects)
    }

    pub fn skip(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        if matches!(self.status, TimerStatus::Idle | TimerStatus::Stopped) {
            return Err(AppError::InvalidTransition(format!(
                "Cannot skip timer while in {:?} state",
                self.status
            )));
        }
        let was_alarm = self.status == TimerStatus::Alarm;
        self.cycle_count = self.cycle_count.saturating_add(1);
        self.missed_intervals_count = 0;
        self.remaining_ms = self.interval_duration_ms;
        self.alarm_remaining_ms = 0;
        self.status = TimerStatus::Running;
        self.generation = self.generation.wrapping_add(1);
        self.interval_deadline = Some(now_mono + Duration::from_millis(self.interval_duration_ms));
        self.alarm_deadline = None;
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let mut effects = Vec::new();
        if was_alarm {
            effects.push(EngineEffect::AlarmStopped);
        }
        effects.push(EngineEffect::PersistSession(
            self.to_persisted_session(now_mono, now_wall_ms),
        ));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        Ok(effects)
    }

    pub fn reset(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        let was_alarm = self.status == TimerStatus::Alarm;
        self.status = TimerStatus::Idle;
        self.remaining_ms = self.interval_duration_ms;
        self.alarm_remaining_ms = 0;
        self.interval_deadline = None;
        self.alarm_deadline = None;
        self.cycle_count = 0;
        self.missed_intervals_count = 0;
        self.generation = self.generation.wrapping_add(1);
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let mut effects = Vec::new();
        if was_alarm {
            effects.push(EngineEffect::AlarmStopped);
        }
        effects.push(EngineEffect::PersistSession(
            self.to_persisted_session(now_mono, now_wall_ms),
        ));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        Ok(effects)
    }

    pub fn dismiss_alarm(
        &mut self,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> AppResult<Vec<EngineEffect>> {
        if self.status != TimerStatus::Alarm {
            return Err(AppError::InvalidTransition(
                "No active alarm to dismiss".into(),
            ));
        }
        Ok(self.finish_alarm(now_mono, now_wall_ms))
    }

    pub fn acknowledge_missed(&mut self, now_mono: Instant, now_wall_ms: u64) -> TimerSnapshot {
        self.missed_intervals_count = 0;
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.last_emitted_ui = Some(EmittedUiKey::from_snapshot(&snap));
        snap
    }

    pub fn apply_profile(
        &mut self,
        profile: TimerProfile,
        reset_if_inactive: bool,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Vec<EngineEffect> {
        let new_duration_ms = u64::from(profile.interval_seconds) * 1000;
        self.profile = profile;
        self.interval_duration_ms = new_duration_ms;

        let mut effects = Vec::new();
        if reset_if_inactive || !self.is_active() {
            if self.status == TimerStatus::Alarm {
                effects.push(EngineEffect::AlarmStopped);
            }
            self.status = TimerStatus::Idle;
            self.remaining_ms = new_duration_ms;
            self.alarm_remaining_ms = 0;
            self.interval_deadline = None;
            self.alarm_deadline = None;
            self.generation = self.generation.wrapping_add(1);
            effects.push(EngineEffect::PersistSession(
                self.to_persisted_session(now_mono, now_wall_ms),
            ));
        }
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        effects
    }

    pub fn set_sound_config(&mut self, sound_enabled: bool, sound_muted: bool) {
        self.sound_enabled = sound_enabled;
        self.sound_muted = sound_muted;
    }

    pub fn set_sleep_wake_policy(&mut self, policy: SleepWakePolicy) {
        self.sleep_wake_policy = policy;
    }

    pub fn restore_from_session(
        &mut self,
        session: &PersistedTimerSession,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Vec<EngineEffect> {
        self.interval_duration_ms = u64::from(self.profile.interval_seconds) * 1000;
        self.cycle_count = session.cycle_count;
        self.alarm_deadline = None;
        self.alarm_remaining_ms = 0;

        match session.status {
            TimerStatus::Paused => {
                self.status = TimerStatus::Paused;
                self.remaining_ms = session.remaining_ms.min(self.interval_duration_ms).max(1);
                self.interval_deadline = None;
                let mut effects = Vec::new();
                let snap = self.snapshot(now_mono, now_wall_ms);
                self.push_state_changed_always(snap, &mut effects);
                effects
            }
            TimerStatus::Running | TimerStatus::Alarm => {
                if session.status == TimerStatus::Alarm && !self.profile.repeat_enabled {
                    // Non-repeating alarm that was interrupted by exit: do not replay stale alarm.
                    return self.handle_missed_intervals(0, now_mono, now_wall_ms);
                }
                let elapsed_ms = now_wall_ms.saturating_sub(session.saved_at_epoch_ms);
                if elapsed_ms < session.remaining_ms {
                    self.status = TimerStatus::Running;
                    self.remaining_ms = session.remaining_ms - elapsed_ms;
                    self.interval_deadline =
                        Some(now_mono + Duration::from_millis(self.remaining_ms));
                    self.last_monotonic = now_mono;
                    self.last_wall_ms = now_wall_ms;
                    let mut effects = Vec::new();
                    let snap = self.snapshot(now_mono, now_wall_ms);
                    self.push_state_changed_always(snap, &mut effects);
                    effects
                } else {
                    let overflow_ms = elapsed_ms - session.remaining_ms;
                    self.handle_missed_intervals(overflow_ms, now_mono, now_wall_ms)
                }
            }
            TimerStatus::Stopped => {
                self.status = TimerStatus::Stopped;
                self.remaining_ms = self.interval_duration_ms;
                self.interval_deadline = None;
                vec![EngineEffect::StateChanged(
                    self.snapshot(now_mono, now_wall_ms),
                )]
            }
            TimerStatus::Idle => {
                self.status = TimerStatus::Idle;
                self.remaining_ms = self.interval_duration_ms;
                self.interval_deadline = None;
                vec![EngineEffect::StateChanged(
                    self.snapshot(now_mono, now_wall_ms),
                )]
            }
        }
    }

    pub fn tick(&mut self, now_mono: Instant, now_wall_ms: u64) -> Vec<EngineEffect> {
        let mut effects = Vec::new();

        if self.status == TimerStatus::Running
            || (self.status == TimerStatus::Alarm && self.profile.repeat_enabled)
        {
            let wall_delta = now_wall_ms.saturating_sub(self.last_wall_ms);
            let mono_delta = now_mono
                .saturating_duration_since(self.last_monotonic)
                .as_millis() as u64;

            // Detect OS sleep jump while interval countdown is active in memory.
            if wall_delta > mono_delta.saturating_add(SLEEP_JUMP_THRESHOLD_MS) {
                let current_rem = self
                    .interval_deadline
                    .map(|d| d.saturating_duration_since(now_mono).as_millis() as u64)
                    .unwrap_or(self.remaining_ms);
                let rem_at_last_tick = current_rem.saturating_add(mono_delta);
                if wall_delta >= rem_at_last_tick {
                    let overflow_ms = wall_delta - rem_at_last_tick;
                    self.last_monotonic = now_mono;
                    self.last_wall_ms = now_wall_ms;
                    return self.handle_missed_intervals(overflow_ms, now_mono, now_wall_ms);
                } else {
                    let adjusted = rem_at_last_tick - wall_delta;
                    self.remaining_ms = adjusted;
                    self.interval_deadline = Some(now_mono + Duration::from_millis(adjusted));
                    if let Some(ad) = self.alarm_deadline {
                        let alarm_rem_at_last = ad
                            .saturating_duration_since(now_mono)
                            .as_millis()
                            .saturating_add(u128::from(mono_delta))
                            as u64;
                        if wall_delta >= alarm_rem_at_last {
                            self.alarm_deadline = Some(now_mono);
                        } else {
                            self.alarm_deadline = Some(
                                now_mono + Duration::from_millis(alarm_rem_at_last - wall_delta),
                            );
                        }
                    }
                }
            }
        }

        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        if self.status == TimerStatus::Running {
            if let Some(deadline) = self.interval_deadline {
                if now_mono >= deadline {
                    effects.extend(self.enter_alarm(deadline, now_mono, now_wall_ms));
                } else {
                    self.remaining_ms =
                        deadline.saturating_duration_since(now_mono).as_millis() as u64;
                    let snap = self.snapshot(now_mono, now_wall_ms);
                    self.push_state_changed_if_needed(snap, &mut effects);
                }
            }
        } else if self.status == TimerStatus::Alarm {
            let alarm_done = self.alarm_deadline.is_some_and(|ad| now_mono >= ad);
            let next_interval_done = self.interval_deadline.is_some_and(|id| now_mono >= id);

            if alarm_done && !next_interval_done {
                effects.extend(self.finish_alarm(now_mono, now_wall_ms));
            } else if next_interval_done {
                // Edge case where alarm duration >= interval duration: stop old alarm and trigger next cycle.
                if let Some(id) = self.interval_deadline {
                    effects.push(EngineEffect::AlarmStopped);
                    effects.extend(self.enter_alarm(id, now_mono, now_wall_ms));
                }
            } else {
                if let Some(ad) = self.alarm_deadline {
                    self.alarm_remaining_ms =
                        ad.saturating_duration_since(now_mono).as_millis() as u64;
                }
                if let Some(id) = self.interval_deadline {
                    self.remaining_ms = id.saturating_duration_since(now_mono).as_millis() as u64;
                }
                let snap = self.snapshot(now_mono, now_wall_ms);
                self.push_state_changed_if_needed(snap, &mut effects);
            }
        }

        effects
    }

    pub fn next_wake_delay(&self, now_mono: Instant) -> Option<Duration> {
        if !matches!(self.status, TimerStatus::Running | TimerStatus::Alarm) {
            return None;
        }
        let mut min_delay = Duration::from_millis(UI_TICK_MS);
        let mut has_deadline = false;

        if let Some(id) = self.interval_deadline {
            let rem_dur = id.saturating_duration_since(now_mono);
            let rem_ms = rem_dur.as_millis() as u64;
            min_delay = min_delay
                .min(rem_dur)
                .min(delay_to_next_second_boundary(rem_ms));
            has_deadline = true;
        }
        if let Some(ad) = self.alarm_deadline {
            let rem_dur = ad.saturating_duration_since(now_mono);
            let rem_ms = rem_dur.as_millis() as u64;
            min_delay = min_delay
                .min(rem_dur)
                .min(delay_to_next_second_boundary(rem_ms));
            has_deadline = true;
        }

        if has_deadline {
            Some(min_delay)
        } else {
            None
        }
    }

    fn push_state_changed_always(&mut self, snap: TimerSnapshot, effects: &mut Vec<EngineEffect>) {
        self.last_emitted_ui = Some(EmittedUiKey::from_snapshot(&snap));
        effects.push(EngineEffect::StateChanged(snap));
    }

    fn push_state_changed_if_needed(
        &mut self,
        snap: TimerSnapshot,
        effects: &mut Vec<EngineEffect>,
    ) {
        let key = EmittedUiKey::from_snapshot(&snap);
        if self.last_emitted_ui.as_ref() != Some(&key) {
            self.last_emitted_ui = Some(key);
            effects.push(EngineEffect::StateChanged(snap));
        }
    }

    fn enter_alarm(
        &mut self,
        reached_deadline: Instant,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Vec<EngineEffect> {
        self.cycle_count = self.cycle_count.saturating_add(1);
        self.status = TimerStatus::Alarm;
        let alarm_ms = u64::from(self.profile.alarm_duration_secs) * 1000;
        self.alarm_remaining_ms = alarm_ms;
        self.alarm_deadline = Some(now_mono + Duration::from_millis(alarm_ms));
        self.generation = self.generation.wrapping_add(1);

        // Immediately continue the next interval cadence during the alarm when repeat is enabled.
        if self.profile.repeat_enabled {
            let candidate = reached_deadline + Duration::from_millis(self.interval_duration_ms);
            let next_deadline = if candidate > now_mono {
                candidate
            } else {
                now_mono + Duration::from_millis(self.interval_duration_ms)
            };
            self.interval_deadline = Some(next_deadline);
            self.remaining_ms = next_deadline
                .saturating_duration_since(now_mono)
                .as_millis() as u64;
        } else {
            self.interval_deadline = None;
            self.remaining_ms = 0;
        }

        let snap = self.snapshot(now_mono, now_wall_ms);
        let mut effects = vec![
            EngineEffect::PersistSession(self.to_persisted_session(now_mono, now_wall_ms)),
            EngineEffect::AlarmStarted {
                snapshot: snap.clone(),
                profile: self.profile.clone(),
            },
        ];
        self.push_state_changed_always(snap, &mut effects);
        effects
    }

    fn finish_alarm(&mut self, now_mono: Instant, now_wall_ms: u64) -> Vec<EngineEffect> {
        self.alarm_remaining_ms = 0;
        self.alarm_deadline = None;
        self.generation = self.generation.wrapping_add(1);
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        if self.profile.repeat_enabled {
            self.status = TimerStatus::Running;
            self.remaining_ms = self
                .interval_deadline
                .map(|d| d.saturating_duration_since(now_mono).as_millis() as u64)
                .unwrap_or(self.interval_duration_ms);
        } else {
            self.status = TimerStatus::Stopped;
            self.remaining_ms = self.interval_duration_ms;
            self.interval_deadline = None;
        }

        let snap = self.snapshot(now_mono, now_wall_ms);
        let mut effects = vec![
            EngineEffect::AlarmStopped,
            EngineEffect::PersistSession(self.to_persisted_session(now_mono, now_wall_ms)),
        ];
        self.push_state_changed_always(snap, &mut effects);
        effects
    }

    fn handle_missed_intervals(
        &mut self,
        overflow_ms: u64,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Vec<EngineEffect> {
        let interval = self.interval_duration_ms.max(1);
        let missed_count = (1 + (overflow_ms / interval)).min(u64::from(u32::MAX)) as u32;
        self.alarm_remaining_ms = 0;
        self.alarm_deadline = None;
        self.generation = self.generation.wrapping_add(1);
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        match self.sleep_wake_policy {
            SleepWakePolicy::NotifyOnce => {
                self.status = TimerStatus::Idle;
                self.remaining_ms = interval;
                self.interval_deadline = None;
                self.missed_intervals_count = missed_count;
                let msg = if missed_count == 1 {
                    format!("Missed 1 \"{}\" interval while away.", self.profile.name)
                } else {
                    format!(
                        "Missed {} \"{}\" intervals while away.",
                        missed_count, self.profile.name
                    )
                };
                let mut effects = vec![
                    EngineEffect::AlarmStopped,
                    EngineEffect::MissedInterval(MissedIntervalNotice {
                        missed_count,
                        policy: SleepWakePolicy::NotifyOnce,
                        message: msg,
                    }),
                    EngineEffect::PersistSession(self.to_persisted_session(now_mono, now_wall_ms)),
                ];
                let snap = self.snapshot(now_mono, now_wall_ms);
                self.push_state_changed_always(snap, &mut effects);
                effects
            }
            SleepWakePolicy::SkipMissed => {
                self.cycle_count = self.cycle_count.saturating_add(u64::from(missed_count));
                let rem_in_current = overflow_ms % interval;
                let next_rem = if rem_in_current == 0 {
                    interval
                } else {
                    interval - rem_in_current
                };
                self.status = TimerStatus::Running;
                self.remaining_ms = next_rem;
                self.missed_intervals_count = 0;
                self.interval_deadline = Some(now_mono + Duration::from_millis(next_rem));
                let mut effects = vec![
                    EngineEffect::AlarmStopped,
                    EngineEffect::PersistSession(self.to_persisted_session(now_mono, now_wall_ms)),
                ];
                let snap = self.snapshot(now_mono, now_wall_ms);
                self.push_state_changed_always(snap, &mut effects);
                effects
            }
            SleepWakePolicy::RestartFresh => {
                self.cycle_count = self.cycle_count.saturating_add(u64::from(missed_count));
                self.status = TimerStatus::Running;
                self.remaining_ms = interval;
                self.missed_intervals_count = 0;
                self.interval_deadline = Some(now_mono + Duration::from_millis(interval));
                let mut effects = vec![
                    EngineEffect::AlarmStopped,
                    EngineEffect::PersistSession(self.to_persisted_session(now_mono, now_wall_ms)),
                ];
                let snap = self.snapshot(now_mono, now_wall_ms);
                self.push_state_changed_always(snap, &mut effects);
                effects
            }
        }
    }
}

pub trait EffectHandler: Send + Sync + 'static {
    fn handle_effects(&self, effects: Vec<EngineEffect>);
}

pub struct TimerEngine {
    core: Arc<Mutex<TimerCore>>,
    notify: Arc<Notify>,
    handler: Arc<dyn EffectHandler>,
}

impl TimerEngine {
    pub fn new(
        profile: TimerProfile,
        sound_enabled: bool,
        sleep_wake_policy: SleepWakePolicy,
        handler: Arc<dyn EffectHandler>,
    ) -> Arc<Self> {
        let now_mono = Instant::now();
        let now_wall = now_epoch_ms();
        let core = Arc::new(Mutex::new(TimerCore::new(
            profile,
            sound_enabled,
            sleep_wake_policy,
            now_mono,
            now_wall,
        )));
        let engine = Arc::new(Self {
            core,
            notify: Arc::new(Notify::new()),
            handler,
        });
        Self::spawn_scheduler(Arc::clone(&engine));
        engine
    }

    fn spawn_scheduler(engine: Arc<Self>) {
        tauri::async_runtime::spawn(async move {
            loop {
                let next_delay = {
                    let guard = engine.core.lock().unwrap_or_else(|e| e.into_inner());
                    guard.next_wake_delay(Instant::now())
                };

                match next_delay {
                    Some(delay) => {
                        tokio::select! {
                            _ = tokio::time::sleep(delay) => {
                                let effects = {
                                    let mut guard = engine.core.lock().unwrap_or_else(|e| e.into_inner());
                                    guard.tick(Instant::now(), now_epoch_ms())
                                };
                                if !effects.is_empty() {
                                    engine.handler.handle_effects(effects);
                                }
                            }
                            _ = engine.notify.notified() => {}
                        }
                    }
                    None => {
                        engine.notify.notified().await;
                    }
                }
            }
        });
    }

    pub fn snapshot(&self) -> TimerSnapshot {
        let guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.snapshot(Instant::now(), now_epoch_ms())
    }

    pub fn is_active(&self) -> bool {
        let guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.is_active()
    }

    pub fn current_session(&self) -> PersistedTimerSession {
        let guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.to_persisted_session(Instant::now(), now_epoch_ms())
    }

    pub fn start(&self) -> AppResult<TimerSnapshot> {
        self.mutate(|core| core.start(Instant::now(), now_epoch_ms()))
    }

    pub fn pause(&self) -> AppResult<TimerSnapshot> {
        self.mutate(|core| core.pause(Instant::now(), now_epoch_ms()))
    }

    pub fn resume(&self) -> AppResult<TimerSnapshot> {
        self.mutate(|core| core.resume(Instant::now(), now_epoch_ms()))
    }

    pub fn toggle_start_pause(&self) -> AppResult<TimerSnapshot> {
        let status = self.snapshot().status;
        match status {
            TimerStatus::Idle | TimerStatus::Stopped => self.start(),
            TimerStatus::Running => self.pause(),
            TimerStatus::Paused => self.resume(),
            TimerStatus::Alarm => self.dismiss_alarm(),
        }
    }

    pub fn restart(&self) -> AppResult<TimerSnapshot> {
        self.mutate(|core| core.restart(Instant::now(), now_epoch_ms()))
    }

    pub fn stop(&self) -> AppResult<TimerSnapshot> {
        self.mutate(|core| core.stop(Instant::now(), now_epoch_ms()))
    }

    pub fn skip(&self) -> AppResult<TimerSnapshot> {
        self.mutate(|core| core.skip(Instant::now(), now_epoch_ms()))
    }

    pub fn reset(&self) -> AppResult<TimerSnapshot> {
        self.mutate(|core| core.reset(Instant::now(), now_epoch_ms()))
    }

    pub fn dismiss_alarm(&self) -> AppResult<TimerSnapshot> {
        self.mutate(|core| core.dismiss_alarm(Instant::now(), now_epoch_ms()))
    }

    pub fn acknowledge_missed(&self) -> TimerSnapshot {
        let snap = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            guard.acknowledge_missed(Instant::now(), now_epoch_ms())
        };
        self.handler
            .handle_effects(vec![EngineEffect::StateChanged(snap.clone())]);
        snap
    }

    pub fn apply_profile(&self, profile: TimerProfile, reset_if_inactive: bool) -> TimerSnapshot {
        let (effects, snap) = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let effects =
                guard.apply_profile(profile, reset_if_inactive, Instant::now(), now_epoch_ms());
            let snap = guard.snapshot(Instant::now(), now_epoch_ms());
            (effects, snap)
        };
        self.notify.notify_one();
        self.handler.handle_effects(effects);
        snap
    }

    pub fn set_sound_config(&self, sound_enabled: bool, sound_muted: bool) {
        let snap = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            guard.set_sound_config(sound_enabled, sound_muted);
            let snap = guard.snapshot(Instant::now(), now_epoch_ms());
            guard.last_emitted_ui = Some(EmittedUiKey::from_snapshot(&snap));
            snap
        };
        self.handler
            .handle_effects(vec![EngineEffect::StateChanged(snap)]);
    }

    pub fn set_sleep_wake_policy(&self, policy: SleepWakePolicy) {
        let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.set_sleep_wake_policy(policy);
    }

    pub fn restore_session(&self, session: &PersistedTimerSession) {
        let effects = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            guard.restore_from_session(session, Instant::now(), now_epoch_ms())
        };
        self.notify.notify_one();
        self.handler.handle_effects(effects);
    }

    fn mutate<F>(&self, f: F) -> AppResult<TimerSnapshot>
    where
        F: FnOnce(&mut TimerCore) -> AppResult<Vec<EngineEffect>>,
    {
        let (effects, snap) = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let effects = f(&mut guard)?;
            let snap = guard.snapshot(Instant::now(), now_epoch_ms());
            (effects, snap)
        };
        self.notify.notify_one();
        self.handler.handle_effects(effects);
        Ok(snap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::default_profiles;

    fn sample_profile(seconds: u32, alarm_secs: u32, repeat: bool) -> TimerProfile {
        let mut p = default_profiles().into_iter().next().expect("default");
        p.interval_seconds = seconds;
        p.alarm_duration_secs = alarm_secs;
        p.repeat_enabled = repeat;
        p
    }

    #[test]
    fn continuous_interval_runs_during_alarm_and_resumes_at_remainder() {
        // Exact user scenario: 30s interval, 10s alarm -> after 10s alarm finishes, 20s remains on next interval.
        let t0 = Instant::now();
        let w0 = 1_000_000;
        let mut core = TimerCore::new(
            sample_profile(30, 10, true),
            true,
            SleepWakePolicy::NotifyOnce,
            t0,
            w0,
        );

        core.start(t0, w0).expect("start");

        // At t = 30s, interval finishes and alarm starts while next 30s interval begins immediately.
        let t1 = t0 + Duration::from_secs(30);
        let w1 = w0 + 30_000;
        let effects = core.tick(t1, w1);
        assert!(effects
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        let snap1 = core.snapshot(t1, w1);
        assert_eq!(snap1.status, TimerStatus::Alarm);
        assert_eq!(snap1.cycle_count, 1);
        assert_eq!(snap1.alarm_remaining_ms, 10_000);
        assert_eq!(snap1.remaining_ms, 30_000);

        // Midway through alarm (t = 34s): 6s alarm left, 26s interval left.
        let t2 = t0 + Duration::from_secs(34);
        let w2 = w0 + 34_000;
        core.tick(t2, w2);
        let snap2 = core.snapshot(t2, w2);
        assert_eq!(snap2.status, TimerStatus::Alarm);
        assert_eq!(snap2.alarm_remaining_ms, 6_000);
        assert_eq!(snap2.remaining_ms, 26_000);

        // At t = 40s (10s alarm finishes): alarm stops and next interval continues from 20s remaining.
        let t3 = t0 + Duration::from_secs(40);
        let w3 = w0 + 40_000;
        let effects3 = core.tick(t3, w3);
        assert!(effects3
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        let snap3 = core.snapshot(t3, w3);
        assert_eq!(snap3.status, TimerStatus::Running);
        assert_eq!(snap3.cycle_count, 1);
        assert_eq!(snap3.alarm_remaining_ms, 0);
        assert_eq!(snap3.remaining_ms, 20_000);

        // At t = 60s (20s later): second cycle completes!
        let t4 = t0 + Duration::from_secs(60);
        let w4 = w0 + 60_000;
        let effects4 = core.tick(t4, w4);
        assert!(effects4
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        let snap4 = core.snapshot(t4, w4);
        assert_eq!(snap4.status, TimerStatus::Alarm);
        assert_eq!(snap4.cycle_count, 2);
        assert_eq!(snap4.remaining_ms, 30_000);
    }

    #[test]
    fn dismiss_alarm_early_preserves_continuous_interval_countdown() {
        let t0 = Instant::now();
        let w0 = 1_000_000;
        let mut core = TimerCore::new(
            sample_profile(30, 10, true),
            true,
            SleepWakePolicy::NotifyOnce,
            t0,
            w0,
        );

        core.start(t0, w0).expect("start");
        core.tick(t0 + Duration::from_secs(30), w0 + 30_000);
        core.tick(t0 + Duration::from_secs(33), w0 + 33_000);

        let effects = core
            .dismiss_alarm(t0 + Duration::from_secs(33), w0 + 33_000)
            .expect("dismiss");
        assert!(effects
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));

        let snap = core.snapshot(t0 + Duration::from_secs(33), w0 + 33_000);
        assert_eq!(snap.status, TimerStatus::Running);
        assert_eq!(snap.cycle_count, 1);
        assert_eq!(snap.remaining_ms, 27_000);
        assert_eq!(snap.alarm_remaining_ms, 0);
    }

    #[test]
    fn legal_and_illegal_state_transitions() {
        let t0 = Instant::now();
        let w0 = 1_000_000;
        let mut core = TimerCore::new(
            sample_profile(60, 10, true),
            true,
            SleepWakePolicy::NotifyOnce,
            t0,
            w0,
        );

        assert!(core.pause(t0, w0).is_err());
        assert!(core.resume(t0, w0).is_err());
        assert!(core.stop(t0, w0).is_err());
        assert!(core.skip(t0, w0).is_err());
        assert!(core.dismiss_alarm(t0, w0).is_err());

        core.start(t0, w0).expect("start");
        assert!(core.start(t0, w0).is_err());

        // Advance 25s -> 35s left
        let t1 = t0 + Duration::from_secs(25);
        let w1 = w0 + 25_000;
        core.tick(t1, w1);
        core.pause(t1, w1).expect("pause");
        let snap = core.snapshot(t1, w1);
        assert_eq!(snap.status, TimerStatus::Paused);
        assert_eq!(snap.remaining_ms, 35_000);

        // Resume 10s later -> still 35s left
        let t2 = t1 + Duration::from_secs(10);
        let w2 = w1 + 10_000;
        core.resume(t2, w2).expect("resume");
        assert_eq!(core.snapshot(t2, w2).remaining_ms, 35_000);

        // Reach deadline -> Alarm, next 60s interval starts immediately
        let t3 = t2 + Duration::from_secs(35);
        let w3 = w2 + 35_000;
        let effects = core.tick(t3, w3);
        assert!(effects
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(core.snapshot(t3, w3).status, TimerStatus::Alarm);

        // Alarm finishes after 10s -> Running with 50s remaining
        let t4 = t3 + Duration::from_secs(10);
        let w4 = w3 + 10_000;
        let effects = core.tick(t4, w4);
        assert!(effects
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        let snap4 = core.snapshot(t4, w4);
        assert_eq!(snap4.status, TimerStatus::Running);
        assert_eq!(snap4.cycle_count, 1);
        assert_eq!(snap4.remaining_ms, 50_000);
    }

    #[test]
    fn non_repeating_alarm_stops_after_duration() {
        let t0 = Instant::now();
        let w0 = 1_000_000;
        let mut core = TimerCore::new(
            sample_profile(10, 5, false),
            true,
            SleepWakePolicy::NotifyOnce,
            t0,
            w0,
        );
        core.start(t0, w0).expect("start");
        core.tick(t0 + Duration::from_secs(10), w0 + 10_000);
        assert_eq!(
            core.snapshot(t0 + Duration::from_secs(10), w0 + 10_000)
                .status,
            TimerStatus::Alarm
        );
        core.tick(t0 + Duration::from_secs(15), w0 + 15_000);
        let snap = core.snapshot(t0 + Duration::from_secs(15), w0 + 15_000);
        assert_eq!(snap.status, TimerStatus::Stopped);
        assert_eq!(snap.cycle_count, 1);
    }

    #[test]
    fn restart_skip_and_reset_behavior() {
        let t0 = Instant::now();
        let w0 = 5_000_000;
        let mut core = TimerCore::new(
            sample_profile(30, 5, true),
            true,
            SleepWakePolicy::NotifyOnce,
            t0,
            w0,
        );
        core.start(t0, w0).expect("start");
        core.tick(t0 + Duration::from_secs(30), w0 + 30_000);
        assert_eq!(
            core.snapshot(t0 + Duration::from_secs(30), w0 + 30_000)
                .status,
            TimerStatus::Alarm
        );

        // Skip dismisses active alarm and starts a fresh full cycle
        let skip_effects = core
            .skip(t0 + Duration::from_secs(31), w0 + 31_000)
            .expect("skip");
        assert!(skip_effects
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        let snap = core.snapshot(t0 + Duration::from_secs(31), w0 + 31_000);
        assert_eq!(snap.status, TimerStatus::Running);
        assert_eq!(snap.cycle_count, 2);
        assert_eq!(snap.remaining_ms, 30_000);

        // Restart resets full duration while staying running
        core.tick(t0 + Duration::from_secs(41), w0 + 41_000);
        core.restart(t0 + Duration::from_secs(41), w0 + 41_000)
            .expect("restart");
        assert_eq!(
            core.snapshot(t0 + Duration::from_secs(41), w0 + 41_000)
                .remaining_ms,
            30_000
        );

        // Reset returns to Idle and zeroes cycle_count
        core.reset(t0 + Duration::from_secs(42), w0 + 42_000)
            .expect("reset");
        let reset_snap = core.snapshot(t0 + Duration::from_secs(42), w0 + 42_000);
        assert_eq!(reset_snap.status, TimerStatus::Idle);
        assert_eq!(reset_snap.cycle_count, 0);
        assert_eq!(reset_snap.remaining_ms, 30_000);
    }

    #[test]
    fn sleep_wake_policies_do_not_replay_alarm_storms() {
        let t0 = Instant::now();
        let w0 = 1_000_000;

        // Policy 1: NotifyOnce
        let mut notify_core = TimerCore::new(
            sample_profile(60, 10, true),
            true,
            SleepWakePolicy::NotifyOnce,
            t0,
            w0,
        );
        notify_core.start(t0, w0).expect("start");
        let effects = notify_core.tick(t0 + Duration::from_millis(200), w0 + 180_000);
        assert!(!effects
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert!(effects
            .iter()
            .any(|e| matches!(e, EngineEffect::MissedInterval(n) if n.missed_count == 3)));
        assert_eq!(
            notify_core
                .snapshot(t0 + Duration::from_millis(200), w0 + 180_000)
                .status,
            TimerStatus::Idle
        );

        // Policy 2: SkipMissed
        let mut skip_core = TimerCore::new(
            sample_profile(60, 10, true),
            true,
            SleepWakePolicy::SkipMissed,
            t0,
            w0,
        );
        skip_core.start(t0, w0).expect("start");
        skip_core.tick(t0 + Duration::from_millis(200), w0 + 150_000);
        let snap = skip_core.snapshot(t0 + Duration::from_millis(200), w0 + 150_000);
        assert_eq!(snap.status, TimerStatus::Running);
        assert_eq!(snap.cycle_count, 2);
        assert_eq!(snap.remaining_ms, 30_000);

        // Policy 3: RestartFresh
        let mut fresh_core = TimerCore::new(
            sample_profile(60, 10, true),
            true,
            SleepWakePolicy::RestartFresh,
            t0,
            w0,
        );
        fresh_core.start(t0, w0).expect("start");
        fresh_core.tick(t0 + Duration::from_millis(200), w0 + 150_000);
        let snap = fresh_core.snapshot(t0 + Duration::from_millis(200), w0 + 150_000);
        assert_eq!(snap.status, TimerStatus::Running);
        assert_eq!(snap.remaining_ms, 60_000);
    }

    #[test]
    fn tick_emits_state_only_when_displayed_second_changes() {
        let t0 = Instant::now();
        let w0 = 2_000_000;
        let mut core = TimerCore::new(
            sample_profile(5, 2, false),
            true,
            SleepWakePolicy::NotifyOnce,
            t0,
            w0,
        );
        core.start(t0, w0).expect("start");

        // Sub-second ticks within the same displayed ceiling second (5s: 4001..=5000ms) emit 0 StateChanged
        let e1 = core.tick(t0 + Duration::from_millis(200), w0 + 200);
        assert!(e1.is_empty(), "expected no emit at 4800ms (still 5s)");
        let e2 = core.tick(t0 + Duration::from_millis(900), w0 + 900);
        assert!(e2.is_empty(), "expected no emit at 4100ms (still 5s)");

        // Crossing into 4000ms (4s displayed) emits exactly one StateChanged
        let e3 = core.tick(t0 + Duration::from_millis(1000), w0 + 1000);
        assert_eq!(
            e3.iter()
                .filter(|e| matches!(e, EngineEffect::StateChanged(_)))
                .count(),
            1
        );

        // Next wake delay aligns to second boundary and never overshoots completion deadline
        let wake = core.next_wake_delay(t0 + Duration::from_millis(1250));
        assert_eq!(wake, Some(Duration::from_millis(750)));
    }

    #[test]
    fn timer_accuracy_unaffected_by_1hz_ui_ticks() {
        let t0 = Instant::now();
        let w0 = 3_000_000;
        let mut core = TimerCore::new(
            sample_profile(10, 3, true),
            true,
            SleepWakePolicy::NotifyOnce,
            t0,
            w0,
        );
        core.start(t0, w0).expect("start");

        // Advance in 1s UI ticks up to 9s; alarm must NOT fire early
        for sec in 1..10 {
            let eff = core.tick(t0 + Duration::from_secs(sec), w0 + sec * 1_000);
            assert!(
                !eff.iter()
                    .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })),
                "alarm fired early at {sec}s"
            );
        }

        // Fires accurately at exact 10s deadline
        let alarm_eff = core.tick(t0 + Duration::from_secs(10), w0 + 10_000);
        assert!(alarm_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));

        // Alarm stops accurately at exact 13s deadline
        let stop_eff = core.tick(t0 + Duration::from_secs(13), w0 + 13_000);
        assert!(stop_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        assert_eq!(
            core.snapshot(t0 + Duration::from_secs(13), w0 + 13_000)
                .status,
            TimerStatus::Running
        );
    }
}
