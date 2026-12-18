use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

use crate::error::{AppError, AppResult};
use crate::models::{
    now_epoch_ms, ConsumedScheduleOccurrence, DailySchedule, DailyScheduleState,
    MissedIntervalNotice, PersistedTimerSession, ScheduleOccurrenceKey, ScheduleRuntimeSnapshot,
    ScheduleStatus, SessionSource, SleepWakePolicy, TimerProfile, TimerSnapshot, TimerStatus,
    CONSUMED_SCHEDULE_RETENTION_DAYS, MAX_CONSUMED_SCHEDULE_HISTORY_ENTRIES,
};
use crate::schedule::{evaluate_schedule, ScheduleClock, SystemScheduleClock};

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
    session_source: SessionSource,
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
            session_source: snap.session_source,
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
    PersistSession {
        session: PersistedTimerSession,
        reset_epoch: u64,
    },
    ScheduleStateChanged(DailyScheduleState),
    DailyScheduleSynced {
        schedule: DailySchedule,
        reset_epoch: u64,
    },
}

pub struct TimerCore {
    status: TimerStatus,
    session_source: SessionSource,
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
    schedule: DailySchedule,
    clock: Arc<dyn ScheduleClock>,
    schedule_slot_epoch_ms: Option<u64>,
    schedule_window_end_epoch_ms: Option<u64>,
    schedule_consumed_history: Vec<ConsumedScheduleOccurrence>,
    schedule_repeat_active: bool,
    last_emitted_schedule: Option<DailyScheduleState>,
    reset_epoch: u64,
}

impl std::fmt::Debug for TimerCore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TimerCore")
            .field("status", &self.status)
            .field("session_source", &self.session_source)
            .field("interval_duration_ms", &self.interval_duration_ms)
            .field("remaining_ms", &self.remaining_ms)
            .field("schedule", &self.schedule)
            .finish()
    }
}

impl TimerCore {
    pub fn new(
        profile: TimerProfile,
        sound_enabled: bool,
        sleep_wake_policy: SleepWakePolicy,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Self {
        Self::new_with_clock(
            profile,
            DailySchedule::default(),
            sound_enabled,
            sleep_wake_policy,
            Arc::new(SystemScheduleClock),
            now_mono,
            now_wall_ms,
        )
    }

    pub fn new_with_clock(
        profile: TimerProfile,
        schedule: DailySchedule,
        sound_enabled: bool,
        sleep_wake_policy: SleepWakePolicy,
        clock: Arc<dyn ScheduleClock>,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Self {
        Self::new_with_clock_and_epoch(
            profile,
            schedule,
            sound_enabled,
            sleep_wake_policy,
            clock,
            now_mono,
            now_wall_ms,
            0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_clock_and_epoch(
        profile: TimerProfile,
        schedule: DailySchedule,
        sound_enabled: bool,
        sleep_wake_policy: SleepWakePolicy,
        clock: Arc<dyn ScheduleClock>,
        now_mono: Instant,
        now_wall_ms: u64,
        initial_reset_epoch: u64,
    ) -> Self {
        let interval_duration_ms = u64::from(profile.interval_seconds) * 1000;
        Self {
            status: TimerStatus::Idle,
            session_source: SessionSource::Manual,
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
            schedule,
            clock,
            schedule_slot_epoch_ms: None,
            schedule_window_end_epoch_ms: None,
            schedule_consumed_history: Vec::new(),
            schedule_repeat_active: false,
            last_emitted_schedule: None,
            reset_epoch: initial_reset_epoch,
        }
    }

    fn manual_interval_ms(&self) -> u64 {
        u64::from(self.profile.interval_seconds) * 1000
    }

    fn schedule_interval_ms(&self) -> u64 {
        u64::from(self.schedule.interval_minutes.max(1)).saturating_mul(60_000)
    }

    fn effective_repeat_enabled(&self) -> bool {
        if self.session_source == SessionSource::Schedule {
            self.schedule_repeat_active
        } else {
            self.profile.repeat_enabled
        }
    }

    pub fn snapshot(&self, now_mono: Instant, now_wall_ms: u64) -> TimerSnapshot {
        let effective_repeat = self.effective_repeat_enabled();
        let remaining_ms = match self.status {
            TimerStatus::Running => self
                .interval_deadline
                .map(|d| d.saturating_duration_since(now_mono).as_millis() as u64)
                .unwrap_or(self.remaining_ms),
            TimerStatus::Alarm => {
                if effective_repeat {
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
        } else if self.status == TimerStatus::Alarm && !effective_repeat {
            1.0
        } else {
            (elapsed_ms as f64 / self.interval_duration_ms as f64).clamp(0.0, 1.0)
        };

        let next_reminder_epoch_ms = if self.status == TimerStatus::Running
            || (self.status == TimerStatus::Alarm && effective_repeat)
        {
            if self.session_source == SessionSource::Schedule {
                self.schedule_slot_epoch_ms
                    .or_else(|| Some(now_wall_ms.saturating_add(remaining_ms)))
            } else {
                Some(now_wall_ms.saturating_add(remaining_ms))
            }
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
            repeat_enabled: effective_repeat,
            sound_id: self.profile.sound_id.clone(),
            sound_muted: self.sound_muted,
            volume: self.profile.volume,
            cycle_count: self.cycle_count,
            next_reminder_epoch_ms,
            missed_intervals_count: self.missed_intervals_count,
            session_source: self.session_source,
        }
    }

    fn current_occurrence_key(
        &self,
        eval: &crate::schedule::ScheduleEvaluation,
    ) -> ScheduleOccurrenceKey {
        ScheduleOccurrenceKey {
            local_date: eval.local_date.clone(),
            start_minutes_local: self.schedule.start_minutes_local,
            end_minutes_local: self.schedule.end_minutes_local,
            interval_minutes: self.schedule.interval_minutes,
            window_end_epoch_ms: eval.window_end_epoch_ms,
        }
    }

    fn consumed_slot_for(&self, occ: &ScheduleOccurrenceKey) -> Option<u64> {
        self.schedule_consumed_history
            .iter()
            .find(|entry| &entry.occurrence == occ)
            .map(|entry| entry.consumed_through_slot_ms)
    }

    fn upsert_consumed_history(
        &mut self,
        occ: ScheduleOccurrenceKey,
        slot_ms: u64,
        updated_at_epoch_ms: u64,
        current_local_date: &str,
    ) {
        if let Some(existing) = self
            .schedule_consumed_history
            .iter_mut()
            .find(|entry| entry.occurrence == occ)
        {
            existing.consumed_through_slot_ms = existing.consumed_through_slot_ms.max(slot_ms);
            existing.updated_at_epoch_ms = updated_at_epoch_ms;
        } else {
            self.schedule_consumed_history
                .push(ConsumedScheduleOccurrence {
                    occurrence: occ,
                    consumed_through_slot_ms: slot_ms,
                    updated_at_epoch_ms,
                });
        }
        self.prune_consumed_history(current_local_date);
    }

    /// Prunes consumed occurrence records strictly older than `CONSUMED_SCHEDULE_RETENTION_DAYS`
    /// behind `current_local_date` (never pruning future-dated records during clock rollbacks) and
    /// bounds total history size to `MAX_CONSUMED_SCHEDULE_HISTORY_ENTRIES`.
    fn prune_consumed_history(&mut self, current_local_date: &str) {
        let cutoff_date = chrono::NaiveDate::parse_from_str(current_local_date, "%Y-%m-%d")
            .ok()
            .and_then(|today| {
                today.checked_sub_signed(chrono::Duration::days(CONSUMED_SCHEDULE_RETENTION_DAYS))
            });

        self.schedule_consumed_history.retain(|entry| {
            let Ok(entry_date) =
                chrono::NaiveDate::parse_from_str(&entry.occurrence.local_date, "%Y-%m-%d")
            else {
                return false;
            };
            cutoff_date.is_none() || cutoff_date.is_some_and(|cutoff| entry_date >= cutoff)
        });

        if self.schedule_consumed_history.len() > MAX_CONSUMED_SCHEDULE_HISTORY_ENTRIES {
            self.schedule_consumed_history.sort_by(|a, b| {
                b.occurrence
                    .local_date
                    .cmp(&a.occurrence.local_date)
                    .then_with(|| b.updated_at_epoch_ms.cmp(&a.updated_at_epoch_ms))
            });
            self.schedule_consumed_history
                .truncate(MAX_CONSUMED_SCHEDULE_HISTORY_ENTRIES);
        }
    }

    fn record_consumed_schedule_slot(
        &mut self,
        eval: &crate::schedule::ScheduleEvaluation,
        slot_ms: u64,
        now_wall_ms: u64,
    ) {
        let current_occ = self.current_occurrence_key(eval);
        self.upsert_consumed_history(current_occ, slot_ms, now_wall_ms, &eval.local_date);
    }

    fn persist_session_effect(&self, now_mono: Instant, now_wall_ms: u64) -> EngineEffect {
        EngineEffect::PersistSession {
            session: self.to_persisted_session(now_mono, now_wall_ms),
            reset_epoch: self.reset_epoch,
        }
    }

    pub fn reset_epoch(&self) -> u64 {
        self.reset_epoch
    }

    fn clear_consumed_schedule_history(&mut self) {
        self.schedule_consumed_history.clear();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn reset_to_defaults(
        &mut self,
        target_reset_epoch: u64,
        profile: TimerProfile,
        sound_enabled: bool,
        sound_muted: bool,
        sleep_wake_policy: SleepWakePolicy,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Vec<EngineEffect> {
        let was_alarm = self.status == TimerStatus::Alarm;
        self.reset_epoch = target_reset_epoch;
        self.schedule_consumed_history.clear();
        self.clear_schedule_runtime_ownership();
        self.schedule = DailySchedule::default();
        self.session_source = SessionSource::Manual;
        self.profile = profile;
        let new_duration_ms = self.manual_interval_ms();
        self.interval_duration_ms = new_duration_ms;
        self.remaining_ms = new_duration_ms;
        self.alarm_remaining_ms = 0;
        self.interval_deadline = None;
        self.alarm_deadline = None;
        self.cycle_count = 0;
        self.missed_intervals_count = 0;
        self.status = TimerStatus::Idle;
        self.generation = self.generation.wrapping_add(1);
        self.sound_enabled = sound_enabled;
        self.sound_muted = sound_muted;
        self.sleep_wake_policy = sleep_wake_policy;
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let mut effects = Vec::new();
        if was_alarm {
            effects.push(EngineEffect::AlarmStopped);
        }
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        effects
    }

    pub fn restore_consumed_schedule_state(
        &mut self,
        session: &PersistedTimerSession,
        now_wall_ms: u64,
    ) {
        let eval = evaluate_schedule(&self.schedule, self.clock.as_ref(), now_wall_ms);
        let mut merged: Vec<ConsumedScheduleOccurrence> = session
            .consumed_schedule_history
            .iter()
            .filter(|entry| entry.occurrence.matches_schedule_config(&self.schedule))
            .cloned()
            .collect();

        // Migrate legacy single-occurrence fields when present.
        match (
            session.consumed_schedule_occurrence.as_ref(),
            session.consumed_schedule_slot_ms,
        ) {
            (Some(occ), Some(slot)) if occ.matches_schedule_config(&self.schedule) => {
                if let Some(existing) = merged.iter_mut().find(|e| &e.occurrence == occ) {
                    existing.consumed_through_slot_ms = existing.consumed_through_slot_ms.max(slot);
                } else {
                    merged.push(ConsumedScheduleOccurrence {
                        occurrence: occ.clone(),
                        consumed_through_slot_ms: slot,
                        updated_at_epoch_ms: session.saved_at_epoch_ms,
                    });
                }
            }
            (None, Some(slot))
                if session.session_source == SessionSource::Schedule
                    && eval.in_active_window
                    && eval.window_start_epoch_ms.is_some_and(|start| slot > start)
                    && eval.window_end_epoch_ms.is_some_and(|end| slot < end)
                    && session.interval_duration_ms == self.schedule_interval_ms() =>
            {
                let current_occ = self.current_occurrence_key(&eval);
                if let Some(existing) = merged.iter_mut().find(|e| e.occurrence == current_occ) {
                    existing.consumed_through_slot_ms = existing.consumed_through_slot_ms.max(slot);
                } else {
                    merged.push(ConsumedScheduleOccurrence {
                        occurrence: current_occ,
                        consumed_through_slot_ms: slot,
                        updated_at_epoch_ms: session.saved_at_epoch_ms,
                    });
                }
            }
            _ => {}
        }

        self.schedule_consumed_history = merged;
        self.prune_consumed_history(&eval.local_date);
    }

    fn effective_schedule_slots(
        &self,
        eval: &crate::schedule::ScheduleEvaluation,
    ) -> (Option<u64>, bool) {
        let Some(raw_slot) = eval.next_reminder_epoch_ms else {
            return (None, false);
        };
        let Some(win_end) = eval.window_end_epoch_ms else {
            return (None, false);
        };
        let sched_interval_ms = self.schedule_interval_ms();
        let current_occ = self.current_occurrence_key(eval);
        let candidate = match self.consumed_slot_for(&current_occ) {
            Some(consumed) if raw_slot <= consumed => consumed.saturating_add(sched_interval_ms),
            _ => raw_slot,
        };
        if candidate < win_end {
            let following = candidate.saturating_add(sched_interval_ms);
            (Some(candidate), following < win_end)
        } else {
            (None, false)
        }
    }

    pub fn schedule_state(&self, now_wall_ms: u64) -> DailyScheduleState {
        let eval = evaluate_schedule(&self.schedule, self.clock.as_ref(), now_wall_ms);
        let manual_precedence = self.session_source == SessionSource::Manual && self.is_active();
        let next_reminder_epoch_ms = if eval.status == ScheduleStatus::Active {
            if self.session_source == SessionSource::Schedule
                && (self.status == TimerStatus::Running
                    || (self.status == TimerStatus::Alarm && self.schedule_repeat_active))
            {
                self.schedule_slot_epoch_ms
                    .or_else(|| self.effective_schedule_slots(&eval).0)
            } else {
                self.effective_schedule_slots(&eval).0
            }
        } else {
            None
        };

        DailyScheduleState {
            schedule: self.schedule.clone(),
            runtime: ScheduleRuntimeSnapshot {
                status: eval.status,
                session_source: self.session_source,
                manual_precedence,
                local_date: eval.local_date,
                window_start_epoch_ms: eval.window_start_epoch_ms,
                window_end_epoch_ms: eval.window_end_epoch_ms,
                next_reminder_epoch_ms,
                next_activation_epoch_ms: eval.next_activation_epoch_ms,
                paused: self.schedule.paused,
                skipped_today: eval.skipped_today,
            },
        }
    }

    pub fn to_persisted_session(
        &self,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> PersistedTimerSession {
        let snap = self.snapshot(now_mono, now_wall_ms);
        let eval = evaluate_schedule(&self.schedule, self.clock.as_ref(), now_wall_ms);
        let current_occ = self.current_occurrence_key(&eval);
        let current_consumed = self.consumed_slot_for(&current_occ);
        PersistedTimerSession {
            status: self.status,
            active_profile_id: self.profile.id.clone(),
            interval_duration_ms: self.interval_duration_ms,
            remaining_ms: snap.remaining_ms,
            cycle_count: self.cycle_count,
            saved_at_epoch_ms: now_wall_ms,
            session_source: self.session_source,
            consumed_schedule_slot_ms: current_consumed,
            consumed_schedule_occurrence: current_consumed.map(|_| current_occ),
            consumed_schedule_history: self.schedule_consumed_history.clone(),
            reset_epoch: self.reset_epoch,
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
        self.clear_schedule_runtime_ownership();
        self.session_source = SessionSource::Manual;
        self.interval_duration_ms = self.manual_interval_ms();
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
        let mut effects = vec![self.persist_session_effect(now_mono, now_wall_ms)];
        self.push_state_changed_always(snap, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        Ok(effects)
    }

    pub fn pause(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        if self.status != TimerStatus::Running {
            return Err(AppError::InvalidTransition(format!(
                "Cannot pause timer while in {:?} state",
                self.status
            )));
        }
        if self.session_source == SessionSource::Schedule {
            return Ok(self.set_schedule_paused_internal(true, now_mono, now_wall_ms, true));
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
        let mut effects = vec![self.persist_session_effect(now_mono, now_wall_ms)];
        self.push_state_changed_always(snap, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        Ok(effects)
    }

    pub fn resume(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        if self.status != TimerStatus::Paused {
            return Err(AppError::InvalidTransition(format!(
                "Cannot resume timer while in {:?} state",
                self.status
            )));
        }
        self.session_source = SessionSource::Manual;
        self.status = TimerStatus::Running;
        self.generation = self.generation.wrapping_add(1);
        self.interval_deadline = Some(now_mono + Duration::from_millis(self.remaining_ms.max(1)));
        self.alarm_deadline = None;
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let snap = self.snapshot(now_mono, now_wall_ms);
        let mut effects = vec![self.persist_session_effect(now_mono, now_wall_ms)];
        self.push_state_changed_always(snap, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        Ok(effects)
    }

    pub fn restart(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        let was_alarm = self.status == TimerStatus::Alarm;
        self.clear_schedule_runtime_ownership();
        self.session_source = SessionSource::Manual;
        self.interval_duration_ms = self.manual_interval_ms();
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
        effects.push(self.persist_session_effect(now_mono, now_wall_ms));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        Ok(effects)
    }

    pub fn stop(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        if matches!(self.status, TimerStatus::Idle | TimerStatus::Stopped) {
            return Err(AppError::InvalidTransition(format!(
                "Cannot stop timer while in {:?} state",
                self.status
            )));
        }
        if self.session_source == SessionSource::Schedule {
            // Stopping a schedule-owned countdown pauses today's reminders without disabling the daily schedule.
            return Ok(self.set_schedule_paused_internal(true, now_mono, now_wall_ms, true));
        }

        let was_alarm = self.status == TimerStatus::Alarm;
        self.status = TimerStatus::Stopped;
        self.interval_duration_ms = self.manual_interval_ms();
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
        effects.push(self.persist_session_effect(now_mono, now_wall_ms));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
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
        if self.session_source == SessionSource::Schedule {
            let mut effects = Vec::new();
            if was_alarm {
                effects.push(EngineEffect::AlarmStopped);
            }
            let eval = evaluate_schedule(&self.schedule, self.clock.as_ref(), now_wall_ms);
            if !was_alarm {
                // Consume the currently targeted countdown slot so subsequent ticks never restore it.
                let skipped_slot = self
                    .schedule_slot_epoch_ms
                    .or_else(|| self.effective_schedule_slots(&eval).0);
                if let Some(slot_ms) = skipped_slot {
                    self.record_consumed_schedule_slot(&eval, slot_ms, now_wall_ms);
                }
            }
            if let Some(win_end) = eval.window_end_epoch_ms {
                self.schedule_window_end_epoch_ms = Some(win_end);
            }

            let (next_slot, has_following) = self.effective_schedule_slots(&eval);
            if let Some(target_slot) = next_slot {
                if target_slot > now_wall_ms {
                    let rem = target_slot.saturating_sub(now_wall_ms).max(1);
                    self.cycle_count = self.cycle_count.saturating_add(1);
                    self.status = TimerStatus::Running;
                    self.alarm_deadline = None;
                    self.alarm_remaining_ms = 0;
                    self.schedule_slot_epoch_ms = Some(target_slot);
                    self.schedule_repeat_active = has_following;
                    self.remaining_ms = rem;
                    self.interval_deadline = Some(now_mono + Duration::from_millis(rem));
                    self.generation = self.generation.wrapping_add(1);
                    self.last_monotonic = now_mono;
                    self.last_wall_ms = now_wall_ms;
                    effects.push(self.persist_session_effect(now_mono, now_wall_ms));
                    let snap = self.snapshot(now_mono, now_wall_ms);
                    self.push_state_changed_always(snap, &mut effects);
                    self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
                    return Ok(effects);
                }
            }

            // No more unconsumed slots remain in today's window after this skip.
            self.cycle_count = self.cycle_count.saturating_add(1);
            self.status = TimerStatus::Idle;
            self.alarm_deadline = None;
            self.alarm_remaining_ms = 0;
            self.interval_deadline = None;
            self.schedule_slot_epoch_ms = None;
            self.schedule_repeat_active = false;
            self.remaining_ms = self.interval_duration_ms;
            self.generation = self.generation.wrapping_add(1);
            effects.push(self.persist_session_effect(now_mono, now_wall_ms));
            let snap = self.snapshot(now_mono, now_wall_ms);
            self.push_state_changed_always(snap, &mut effects);
            self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
            return Ok(effects);
        }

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
        effects.push(self.persist_session_effect(now_mono, now_wall_ms));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        Ok(effects)
    }

    pub fn reset(&mut self, now_mono: Instant, now_wall_ms: u64) -> AppResult<Vec<EngineEffect>> {
        let was_alarm = self.status == TimerStatus::Alarm;
        self.clear_schedule_runtime_ownership();
        self.session_source = SessionSource::Manual;
        self.status = TimerStatus::Idle;
        self.interval_duration_ms = self.manual_interval_ms();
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
        effects.push(self.persist_session_effect(now_mono, now_wall_ms));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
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

        let mut effects = Vec::new();
        if self.session_source == SessionSource::Schedule && !reset_if_inactive {
            // Preserve the running schedule cadence while picking up any updated sound/alarm config.
            let snap = self.snapshot(now_mono, now_wall_ms);
            self.push_state_changed_always(snap, &mut effects);
            return effects;
        }

        self.interval_duration_ms = new_duration_ms;
        if reset_if_inactive || !self.is_active() {
            if self.status == TimerStatus::Alarm {
                effects.push(EngineEffect::AlarmStopped);
            }
            self.clear_schedule_runtime_ownership();
            self.session_source = SessionSource::Manual;
            self.status = TimerStatus::Idle;
            self.remaining_ms = new_duration_ms;
            self.alarm_remaining_ms = 0;
            self.interval_deadline = None;
            self.alarm_deadline = None;
            self.generation = self.generation.wrapping_add(1);
            effects.push(self.persist_session_effect(now_mono, now_wall_ms));
        }
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        effects
    }

    pub fn apply_quick_duration(
        &mut self,
        profile: TimerProfile,
        start_immediately: bool,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Vec<EngineEffect> {
        let was_alarm = self.status == TimerStatus::Alarm;
        self.clear_schedule_runtime_ownership();
        self.session_source = SessionSource::Manual;
        self.profile = profile;
        let new_duration_ms = self.manual_interval_ms();
        self.interval_duration_ms = new_duration_ms;
        self.missed_intervals_count = 0;
        self.remaining_ms = new_duration_ms;
        self.alarm_remaining_ms = 0;
        self.alarm_deadline = None;
        self.generation = self.generation.wrapping_add(1);
        self.last_monotonic = now_mono;
        self.last_wall_ms = now_wall_ms;

        let mut effects = Vec::new();
        if was_alarm {
            effects.push(EngineEffect::AlarmStopped);
        }

        if start_immediately {
            self.status = TimerStatus::Running;
            self.interval_deadline = Some(now_mono + Duration::from_millis(new_duration_ms));
        } else {
            self.status = TimerStatus::Idle;
            self.interval_deadline = None;
        }

        effects.push(self.persist_session_effect(now_mono, now_wall_ms));
        let snap = self.snapshot(now_mono, now_wall_ms);
        self.push_state_changed_always(snap, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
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
        self.restore_consumed_schedule_state(session, now_wall_ms);

        if session.session_source == SessionSource::Schedule {
            // Schedule sessions recover cleanly from persisted DailySchedule + current local clock without alarm bursts.
            self.session_source = SessionSource::Manual;
            self.interval_duration_ms = self.manual_interval_ms();
            self.status = TimerStatus::Idle;
            self.remaining_ms = self.interval_duration_ms;
            self.cycle_count = session.cycle_count;
            let mut effects = Vec::new();
            self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
            if effects.is_empty() {
                let snap = self.snapshot(now_mono, now_wall_ms);
                self.push_state_changed_always(snap, &mut effects);
            }
            return effects;
        }

        self.clear_schedule_runtime_ownership();
        self.session_source = SessionSource::Manual;
        self.interval_duration_ms = self.manual_interval_ms();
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
                let mut effects = Vec::new();
                let snap = self.snapshot(now_mono, now_wall_ms);
                self.push_state_changed_always(snap, &mut effects);
                effects
            }
            TimerStatus::Idle => {
                self.status = TimerStatus::Idle;
                self.remaining_ms = self.interval_duration_ms;
                self.interval_deadline = None;
                let mut effects = Vec::new();
                let snap = self.snapshot(now_mono, now_wall_ms);
                self.push_state_changed_always(snap, &mut effects);
                effects
            }
        }
    }

    pub fn update_daily_schedule(
        &mut self,
        schedule: DailySchedule,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Vec<EngineEffect> {
        let was_enabled = self.schedule.enabled;
        let became_enabled = !was_enabled && schedule.enabled;
        self.schedule = schedule;
        if became_enabled {
            self.schedule.paused = false;
        }
        // Purge history entries whose schedule timing/interval no longer match the edited config.
        let updated_sched = self.schedule.clone();
        self.schedule_consumed_history
            .retain(|entry| entry.occurrence.matches_schedule_config(&updated_sched));
        if self.session_source == SessionSource::Schedule {
            self.schedule_slot_epoch_ms = None;
        }
        let mut effects = Vec::new();
        self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        effects
    }

    pub fn set_daily_schedule_paused(
        &mut self,
        paused: bool,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Vec<EngineEffect> {
        self.set_schedule_paused_internal(paused, now_mono, now_wall_ms, false)
    }

    pub fn skip_daily_schedule_today(
        &mut self,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> (DailySchedule, Vec<EngineEffect>) {
        let eval = evaluate_schedule(&self.schedule, self.clock.as_ref(), now_wall_ms);
        self.schedule.skipped_date = Some(eval.local_date);
        self.schedule.paused = false;
        let mut effects = Vec::new();
        self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        (self.schedule.clone(), effects)
    }

    pub fn reconcile_schedule(&mut self, now_mono: Instant, now_wall_ms: u64) -> Vec<EngineEffect> {
        let mut effects = Vec::new();
        self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
        effects
    }

    fn clear_schedule_runtime_ownership(&mut self) {
        self.schedule_slot_epoch_ms = None;
        self.schedule_window_end_epoch_ms = None;
        self.schedule_repeat_active = false;
    }

    fn set_schedule_paused_internal(
        &mut self,
        paused: bool,
        now_mono: Instant,
        now_wall_ms: u64,
        sync_to_store: bool,
    ) -> Vec<EngineEffect> {
        self.schedule.paused = paused;
        let mut effects = Vec::new();
        if sync_to_store {
            effects.push(EngineEffect::DailyScheduleSynced {
                schedule: self.schedule.clone(),
                reset_epoch: self.reset_epoch,
            });
        }
        self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
        self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        effects
    }

    fn push_schedule_changed_if_needed(
        &mut self,
        now_wall_ms: u64,
        effects: &mut Vec<EngineEffect>,
    ) {
        let next = self.schedule_state(now_wall_ms);
        if self.last_emitted_schedule.as_ref() != Some(&next) {
            self.last_emitted_schedule = Some(next.clone());
            effects.push(EngineEffect::ScheduleStateChanged(next));
        }
    }

    fn reconcile_schedule_into(
        &mut self,
        now_mono: Instant,
        now_wall_ms: u64,
        effects: &mut Vec<EngineEffect>,
    ) {
        let eval = evaluate_schedule(&self.schedule, self.clock.as_ref(), now_wall_ms);

        // Manual sessions always take precedence while active and cannot be interrupted by schedule transitions.
        if self.session_source == SessionSource::Manual && self.is_active() {
            self.push_schedule_changed_if_needed(now_wall_ms, effects);
            return;
        }

        // An already-ringing schedule alarm stays authoritative until its monotonic deadline completes
        // (unless the user explicitly disables, pauses, or skips today's schedule).
        if self.session_source == SessionSource::Schedule
            && self.status == TimerStatus::Alarm
            && self.schedule.enabled
            && !self.schedule.paused
            && !eval.skipped_today
        {
            self.push_schedule_changed_if_needed(now_wall_ms, effects);
            return;
        }

        if eval.status == ScheduleStatus::Active {
            let sched_interval_ms = self.schedule_interval_ms();
            let (target_slot_opt, has_following) = self.effective_schedule_slots(&eval);
            if let Some(target_slot_ms) = target_slot_opt {
                let already_aligned = self.session_source == SessionSource::Schedule
                    && self.interval_duration_ms == sched_interval_ms
                    && self.schedule_window_end_epoch_ms == eval.window_end_epoch_ms
                    && self.schedule_slot_epoch_ms == Some(target_slot_ms)
                    && matches!(self.status, TimerStatus::Running | TimerStatus::Alarm)
                    && self.interval_deadline.is_some_and(|d| now_mono < d);

                if !already_aligned {
                    let was_alarm = self.status == TimerStatus::Alarm;
                    if was_alarm {
                        effects.push(EngineEffect::AlarmStopped);
                    }
                    let rem_ms = target_slot_ms.saturating_sub(now_wall_ms).max(1);
                    self.session_source = SessionSource::Schedule;
                    self.interval_duration_ms = sched_interval_ms;
                    self.remaining_ms = rem_ms;
                    self.alarm_remaining_ms = 0;
                    self.alarm_deadline = None;
                    self.missed_intervals_count = 0;
                    self.status = TimerStatus::Running;
                    self.schedule_slot_epoch_ms = Some(target_slot_ms);
                    self.schedule_window_end_epoch_ms = eval.window_end_epoch_ms;
                    self.schedule_repeat_active = has_following;
                    self.interval_deadline = Some(now_mono + Duration::from_millis(rem_ms));
                    self.generation = self.generation.wrapping_add(1);
                    self.last_monotonic = now_mono;
                    self.last_wall_ms = now_wall_ms;

                    effects.push(self.persist_session_effect(now_mono, now_wall_ms));
                    let snap = self.snapshot(now_mono, now_wall_ms);
                    self.push_state_changed_always(snap, effects);
                }
            } else {
                // Past the final cadence slot before window end (e.g., 2:45..3:00): allow only final alarm to finish, never trigger another countdown.
                let keeping_final_alarm = self.session_source == SessionSource::Schedule
                    && self.status == TimerStatus::Alarm
                    && !self.schedule_repeat_active;
                if !keeping_final_alarm {
                    let was_running_or_alarm =
                        self.session_source == SessionSource::Schedule && self.is_active();
                    if self.status == TimerStatus::Alarm {
                        effects.push(EngineEffect::AlarmStopped);
                    }
                    self.session_source = SessionSource::Schedule;
                    self.status = TimerStatus::Idle;
                    self.interval_duration_ms = sched_interval_ms;
                    self.remaining_ms = sched_interval_ms;
                    self.alarm_remaining_ms = 0;
                    self.interval_deadline = None;
                    self.alarm_deadline = None;
                    self.schedule_slot_epoch_ms = None;
                    self.schedule_window_end_epoch_ms = eval.window_end_epoch_ms;
                    self.schedule_repeat_active = false;
                    if was_running_or_alarm {
                        self.generation = self.generation.wrapping_add(1);
                        effects.push(self.persist_session_effect(now_mono, now_wall_ms));
                        let snap = self.snapshot(now_mono, now_wall_ms);
                        self.push_state_changed_always(snap, effects);
                    }
                }
            }
        } else if self.session_source == SessionSource::Schedule {
            // Schedule window ended, paused, skipped, or disabled: stop only schedule-owned activity cleanly.
            let was_active = self.is_active();
            let was_alarm = self.status == TimerStatus::Alarm;
            if was_alarm {
                effects.push(EngineEffect::AlarmStopped);
            }
            self.clear_schedule_runtime_ownership();
            self.session_source = SessionSource::Manual;
            self.interval_duration_ms = self.manual_interval_ms();
            self.status = TimerStatus::Idle;
            self.remaining_ms = self.interval_duration_ms;
            self.alarm_remaining_ms = 0;
            self.interval_deadline = None;
            self.alarm_deadline = None;
            self.generation = self.generation.wrapping_add(1);
            if was_active {
                effects.push(self.persist_session_effect(now_mono, now_wall_ms));
            }
            let snap = self.snapshot(now_mono, now_wall_ms);
            self.push_state_changed_always(snap, effects);
        }

        self.push_schedule_changed_if_needed(now_wall_ms, effects);
    }

    pub fn tick(&mut self, now_mono: Instant, now_wall_ms: u64) -> Vec<EngineEffect> {
        let mut effects = Vec::new();
        let wall_went_backward = now_wall_ms < self.last_wall_ms;
        let wall_delta = now_wall_ms.saturating_sub(self.last_wall_ms);
        let mono_delta = now_mono
            .saturating_duration_since(self.last_monotonic)
            .as_millis() as u64;
        let sleep_or_clock_jump =
            wall_went_backward || wall_delta > mono_delta.saturating_add(SLEEP_JUMP_THRESHOLD_MS);

        if self.session_source == SessionSource::Schedule {
            self.last_monotonic = now_mono;
            self.last_wall_ms = now_wall_ms;

            // Stop immediately at/after window end or re-evaluate cleanly after sleep/clock jump without alarm bursts,
            // except while an alarm is actively ringing (its monotonic deadline remains authoritative until completion).
            if self.status != TimerStatus::Alarm
                && (sleep_or_clock_jump
                    || self
                        .schedule_window_end_epoch_ms
                        .is_some_and(|end| now_wall_ms >= end))
            {
                self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
                return effects;
            }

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
                    return effects;
                } else if next_interval_done {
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
                        self.remaining_ms =
                            id.saturating_duration_since(now_mono).as_millis() as u64;
                    }
                    let snap = self.snapshot(now_mono, now_wall_ms);
                    self.push_state_changed_if_needed(snap, &mut effects);
                }
            }

            // Catch day/timezone/window transitions cleanly; no-op when already aligned or alarm still ringing.
            self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
            return effects;
        }

        if self.status == TimerStatus::Running
            || (self.status == TimerStatus::Alarm && self.profile.repeat_enabled)
        {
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
                    let mut missed_effects =
                        self.handle_missed_intervals(overflow_ms, now_mono, now_wall_ms);
                    self.reconcile_schedule_into(now_mono, now_wall_ms, &mut missed_effects);
                    return missed_effects;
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

        if self.schedule.enabled && !self.is_active() {
            self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
        } else {
            self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
        }

        effects
    }

    pub fn next_wake_delay(&self, now_mono: Instant) -> Option<Duration> {
        self.next_wake_delay_with_wall(now_mono, self.last_wall_ms)
    }

    pub fn next_wake_delay_with_wall(
        &self,
        now_mono: Instant,
        now_wall_ms: u64,
    ) -> Option<Duration> {
        if matches!(self.status, TimerStatus::Running | TimerStatus::Alarm) {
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
            if self.session_source == SessionSource::Schedule {
                if let Some(win_end) = self.schedule_window_end_epoch_ms {
                    let until_end = win_end.saturating_sub(now_wall_ms).max(1);
                    min_delay = min_delay.min(Duration::from_millis(until_end));
                }
            }

            if has_deadline {
                return Some(min_delay);
            }
        }

        if self.schedule.enabled {
            let eval = evaluate_schedule(&self.schedule, self.clock.as_ref(), now_wall_ms);
            let wait_ms = if eval.in_active_window {
                eval.window_end_epoch_ms
                    .map(|end| end.saturating_sub(now_wall_ms))
                    .unwrap_or(60_000)
            } else if let Some(act_ms) = eval.next_activation_epoch_ms {
                act_ms.saturating_sub(now_wall_ms)
            } else {
                60_000
            };
            return Some(Duration::from_millis(wait_ms.clamp(50, 60_000)));
        }

        None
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
        if self.session_source == SessionSource::Schedule {
            let eval = evaluate_schedule(&self.schedule, self.clock.as_ref(), now_wall_ms);
            let Some(win_end) = eval.window_end_epoch_ms else {
                let mut effects = Vec::new();
                self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
                return effects;
            };
            if now_wall_ms >= win_end
                || !eval.in_active_window
                || self.schedule.paused
                || self
                    .schedule_window_end_epoch_ms
                    .is_some_and(|prev_end| prev_end != win_end)
            {
                let mut effects = Vec::new();
                self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
                return effects;
            }

            let current_slot_ms = self.schedule_slot_epoch_ms.unwrap_or(now_wall_ms);
            self.schedule_window_end_epoch_ms = Some(win_end);
            self.record_consumed_schedule_slot(&eval, current_slot_ms, now_wall_ms);
            let sched_interval_ms = self.schedule_interval_ms();
            let raw_alarm_ms = u64::from(self.profile.alarm_duration_secs) * 1000;
            let until_window_end_ms = win_end.saturating_sub(now_wall_ms).max(1);
            let alarm_ms = raw_alarm_ms.min(until_window_end_ms);

            self.cycle_count = self.cycle_count.saturating_add(1);
            self.status = TimerStatus::Alarm;
            self.alarm_remaining_ms = alarm_ms;
            self.alarm_deadline = Some(now_mono + Duration::from_millis(alarm_ms));
            self.generation = self.generation.wrapping_add(1);

            let next_slot_ms = current_slot_ms.saturating_add(sched_interval_ms);
            if next_slot_ms < win_end {
                let following_ms = next_slot_ms.saturating_add(sched_interval_ms);
                self.schedule_slot_epoch_ms = Some(next_slot_ms);
                self.schedule_repeat_active = following_ms < win_end;
                let rem_ms = next_slot_ms.saturating_sub(now_wall_ms).max(1);
                self.remaining_ms = rem_ms;
                self.interval_deadline = Some(now_mono + Duration::from_millis(rem_ms));
            } else {
                // Final reminder before window end: do not queue a cycle that would land at/after end.
                self.schedule_slot_epoch_ms = None;
                self.schedule_repeat_active = false;
                self.remaining_ms = 0;
                self.interval_deadline = None;
            }

            let snap = self.snapshot(now_mono, now_wall_ms);
            let mut effects = vec![
                self.persist_session_effect(now_mono, now_wall_ms),
                EngineEffect::AlarmStarted {
                    snapshot: snap.clone(),
                    profile: self.profile.clone(),
                },
            ];
            self.push_state_changed_always(snap, &mut effects);
            self.push_schedule_changed_if_needed(now_wall_ms, &mut effects);
            return effects;
        }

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
            self.persist_session_effect(now_mono, now_wall_ms),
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

        if self.session_source == SessionSource::Schedule {
            if self.schedule_slot_epoch_ms.is_some() {
                self.status = TimerStatus::Running;
                self.remaining_ms = self
                    .interval_deadline
                    .map(|d| d.saturating_duration_since(now_mono).as_millis() as u64)
                    .unwrap_or(self.interval_duration_ms);
            } else {
                self.status = TimerStatus::Idle;
                self.remaining_ms = self.interval_duration_ms;
                self.interval_deadline = None;
            }
            let snap = self.snapshot(now_mono, now_wall_ms);
            let mut effects = vec![
                EngineEffect::AlarmStopped,
                self.persist_session_effect(now_mono, now_wall_ms),
            ];
            self.push_state_changed_always(snap, &mut effects);
            // Recalculate future slots from current local time (in case clock/timezone changed while ringing).
            self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
            return effects;
        }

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
            self.persist_session_effect(now_mono, now_wall_ms),
        ];
        self.push_state_changed_always(snap, &mut effects);
        if !self.is_active() {
            self.reconcile_schedule_into(now_mono, now_wall_ms, &mut effects);
        }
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
                    self.persist_session_effect(now_mono, now_wall_ms),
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
                    self.persist_session_effect(now_mono, now_wall_ms),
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
                    self.persist_session_effect(now_mono, now_wall_ms),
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

pub type WallClockFn = Arc<dyn Fn() -> u64 + Send + Sync>;

pub struct TimerEngine {
    core: Arc<Mutex<TimerCore>>,
    notify: Arc<Notify>,
    handler: Arc<dyn EffectHandler>,
    now_wall_fn: WallClockFn,
}

impl TimerEngine {
    pub fn new(
        profile: TimerProfile,
        schedule: DailySchedule,
        sound_enabled: bool,
        sleep_wake_policy: SleepWakePolicy,
        handler: Arc<dyn EffectHandler>,
    ) -> Arc<Self> {
        Self::new_with_clock(
            profile,
            schedule,
            sound_enabled,
            sleep_wake_policy,
            handler,
            Arc::new(SystemScheduleClock),
            Arc::new(now_epoch_ms),
            0,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_clock(
        profile: TimerProfile,
        schedule: DailySchedule,
        sound_enabled: bool,
        sleep_wake_policy: SleepWakePolicy,
        handler: Arc<dyn EffectHandler>,
        schedule_clock: Arc<dyn ScheduleClock>,
        now_wall_fn: WallClockFn,
        initial_reset_epoch: u64,
    ) -> Arc<Self> {
        let now_mono = Instant::now();
        let now_wall = now_wall_fn();
        let core = Arc::new(Mutex::new(TimerCore::new_with_clock_and_epoch(
            profile,
            schedule,
            sound_enabled,
            sleep_wake_policy,
            schedule_clock,
            now_mono,
            now_wall,
            initial_reset_epoch,
        )));
        let engine = Arc::new(Self {
            core,
            notify: Arc::new(Notify::new()),
            handler,
            now_wall_fn,
        });
        Self::spawn_scheduler(Arc::clone(&engine));
        engine
    }

    fn spawn_scheduler(engine: Arc<Self>) {
        tauri::async_runtime::spawn(async move {
            loop {
                let next_delay = {
                    let guard = engine.core.lock().unwrap_or_else(|e| e.into_inner());
                    guard.next_wake_delay_with_wall(Instant::now(), (engine.now_wall_fn)())
                };

                match next_delay {
                    Some(delay) => {
                        tokio::select! {
                            _ = tokio::time::sleep(delay) => {
                                engine.process_tick();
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

    pub fn process_tick(&self) {
        let effects = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            guard.tick(Instant::now(), (self.now_wall_fn)())
        };
        if !effects.is_empty() {
            self.handler.handle_effects(effects);
        }
    }

    pub fn snapshot(&self) -> TimerSnapshot {
        let guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.snapshot(Instant::now(), (self.now_wall_fn)())
    }

    pub fn is_active(&self) -> bool {
        let guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.is_active()
    }

    pub fn current_session(&self) -> PersistedTimerSession {
        let guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.to_persisted_session(Instant::now(), (self.now_wall_fn)())
    }

    pub fn current_session_with_epoch(&self) -> (PersistedTimerSession, u64) {
        let guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        (
            guard.to_persisted_session(Instant::now(), (self.now_wall_fn)()),
            guard.reset_epoch(),
        )
    }

    pub fn start(&self) -> AppResult<TimerSnapshot> {
        let now_wall = (self.now_wall_fn)();
        self.mutate(|core| core.start(Instant::now(), now_wall))
    }

    pub fn pause(&self) -> AppResult<TimerSnapshot> {
        let now_wall = (self.now_wall_fn)();
        self.mutate(|core| core.pause(Instant::now(), now_wall))
    }

    pub fn resume(&self) -> AppResult<TimerSnapshot> {
        let now_wall = (self.now_wall_fn)();
        self.mutate(|core| core.resume(Instant::now(), now_wall))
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
        let now_wall = (self.now_wall_fn)();
        self.mutate(|core| core.restart(Instant::now(), now_wall))
    }

    pub fn stop(&self) -> AppResult<TimerSnapshot> {
        let now_wall = (self.now_wall_fn)();
        self.mutate(|core| core.stop(Instant::now(), now_wall))
    }

    pub fn skip(&self) -> AppResult<TimerSnapshot> {
        let now_wall = (self.now_wall_fn)();
        self.mutate(|core| core.skip(Instant::now(), now_wall))
    }

    pub fn reset(&self) -> AppResult<TimerSnapshot> {
        let now_wall = (self.now_wall_fn)();
        self.mutate(|core| core.reset(Instant::now(), now_wall))
    }

    pub fn dismiss_alarm(&self) -> AppResult<TimerSnapshot> {
        let now_wall = (self.now_wall_fn)();
        self.mutate(|core| core.dismiss_alarm(Instant::now(), now_wall))
    }

    pub fn acknowledge_missed(&self) -> TimerSnapshot {
        let snap = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            guard.acknowledge_missed(Instant::now(), (self.now_wall_fn)())
        };
        self.handler
            .handle_effects(vec![EngineEffect::StateChanged(snap.clone())]);
        snap
    }

    pub fn apply_profile(&self, profile: TimerProfile, reset_if_inactive: bool) -> TimerSnapshot {
        let (effects, snap) = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let now_mono = Instant::now();
            let now_wall = (self.now_wall_fn)();
            let effects = guard.apply_profile(profile, reset_if_inactive, now_mono, now_wall);
            let snap = guard.snapshot(now_mono, now_wall);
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
            let snap = guard.snapshot(Instant::now(), (self.now_wall_fn)());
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
            guard.restore_from_session(session, Instant::now(), (self.now_wall_fn)())
        };
        self.notify.notify_one();
        self.handler.handle_effects(effects);
    }

    pub fn restore_consumed_schedule_from_session(&self, session: &PersistedTimerSession) {
        let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.restore_consumed_schedule_state(session, (self.now_wall_fn)());
    }

    pub fn clear_consumed_schedule_history(&self) {
        let effects = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            guard.clear_consumed_schedule_history();
            let now_mono = Instant::now();
            let now_wall = (self.now_wall_fn)();
            vec![guard.persist_session_effect(now_mono, now_wall)]
        };
        self.handler.handle_effects(effects);
    }

    pub fn reset_to_defaults(
        &self,
        target_reset_epoch: u64,
        profile: TimerProfile,
        sound_enabled: bool,
        sound_muted: bool,
        sleep_wake_policy: SleepWakePolicy,
    ) -> Vec<EngineEffect> {
        let res = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let now_mono = Instant::now();
            let now_wall = (self.now_wall_fn)();
            guard.reset_to_defaults(
                target_reset_epoch,
                profile,
                sound_enabled,
                sound_muted,
                sleep_wake_policy,
                now_mono,
                now_wall,
            )
        };
        self.notify.notify_one();
        res
    }

    pub fn emit_effects(&self, effects: Vec<EngineEffect>) {
        if !effects.is_empty() {
            self.handler.handle_effects(effects);
        }
    }

    pub fn schedule_state(&self) -> DailyScheduleState {
        let guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
        guard.schedule_state((self.now_wall_fn)())
    }

    pub fn update_daily_schedule(&self, schedule: DailySchedule) -> DailyScheduleState {
        let (effects, state) = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let now_wall = (self.now_wall_fn)();
            let effects = guard.update_daily_schedule(schedule, Instant::now(), now_wall);
            let state = guard.schedule_state(now_wall);
            (effects, state)
        };
        self.notify.notify_one();
        self.handler.handle_effects(effects);
        state
    }

    pub fn set_daily_schedule_paused(&self, paused: bool) -> DailyScheduleState {
        let (effects, state) = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let now_wall = (self.now_wall_fn)();
            let effects = guard.set_daily_schedule_paused(paused, Instant::now(), now_wall);
            let state = guard.schedule_state(now_wall);
            (effects, state)
        };
        self.notify.notify_one();
        self.handler.handle_effects(effects);
        state
    }

    pub fn skip_daily_schedule_today(&self) -> (DailySchedule, DailyScheduleState) {
        let (schedule, effects, state) = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let now_wall = (self.now_wall_fn)();
            let (schedule, effects) = guard.skip_daily_schedule_today(Instant::now(), now_wall);
            let state = guard.schedule_state(now_wall);
            (schedule, effects, state)
        };
        self.notify.notify_one();
        self.handler.handle_effects(effects);
        (schedule, state)
    }

    pub fn apply_quick_duration(
        &self,
        profile: TimerProfile,
        start_immediately: bool,
    ) -> TimerSnapshot {
        let (effects, snap) = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            let now_mono = Instant::now();
            let now_wall = (self.now_wall_fn)();
            let effects =
                guard.apply_quick_duration(profile, start_immediately, now_mono, now_wall);
            let snap = guard.snapshot(now_mono, now_wall);
            (effects, snap)
        };
        self.notify.notify_one();
        self.handler.handle_effects(effects);
        snap
    }

    pub fn reconcile_schedule(&self) {
        let effects = {
            let mut guard = self.core.lock().unwrap_or_else(|e| e.into_inner());
            guard.reconcile_schedule(Instant::now(), (self.now_wall_fn)())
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
            let snap = guard.snapshot(Instant::now(), (self.now_wall_fn)());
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

    struct DynamicOffsetClock {
        offset_minutes: std::sync::atomic::AtomicI32,
    }

    impl ScheduleClock for DynamicOffsetClock {
        fn local_date(&self, now_wall_ms: u64) -> chrono::NaiveDate {
            let secs = self
                .offset_minutes
                .load(std::sync::atomic::Ordering::Relaxed)
                * 60;
            let tz = chrono::FixedOffset::east_opt(secs).expect("offset");
            crate::schedule::local_date_for_tz(&tz, now_wall_ms)
        }

        fn local_minutes_to_epoch_ms(&self, date: chrono::NaiveDate, minutes_of_day: u16) -> u64 {
            let secs = self
                .offset_minutes
                .load(std::sync::atomic::Ordering::Relaxed)
                * 60;
            let tz = chrono::FixedOffset::east_opt(secs).expect("offset");
            crate::schedule::resolve_local_minutes_for_tz(&tz, date, minutes_of_day)
        }
    }

    fn utc_epoch_ms(y: i32, m: u32, d: u32, hh: u32, mm: u32, ss: u32) -> u64 {
        chrono::NaiveDate::from_ymd_opt(y, m, d)
            .expect("date")
            .and_hms_opt(hh, mm, ss)
            .expect("hms")
            .and_utc()
            .timestamp_millis() as u64
    }

    fn work_schedule(enabled: bool) -> DailySchedule {
        DailySchedule {
            enabled,
            start_minutes_local: 10 * 60, // 10:00 AM
            end_minutes_local: 15 * 60,   // 3:00 PM
            interval_minutes: 15,
            days_of_week: vec![crate::models::ScheduleWeekday::Wed],
            skipped_date: None,
            paused: false,
        }
    }

    #[test]
    fn disabled_schedule_never_activates_and_selected_weekdays_gate_activation() {
        let t0 = Instant::now();
        // 2026-12-16 is Wednesday; 10:30 AM UTC
        let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });

        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(false),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            t0,
            wed_1030,
        );
        core.reconcile_schedule(t0, wed_1030);
        assert_eq!(core.snapshot(t0, wed_1030).status, TimerStatus::Idle);
        assert_eq!(
            core.schedule_state(wed_1030).runtime.status,
            ScheduleStatus::Disabled
        );

        // Enable on Monday-only while today is Wednesday -> Waiting (does not activate)
        let mut mon_only = work_schedule(true);
        mon_only.days_of_week = vec![crate::models::ScheduleWeekday::Mon];
        core.update_daily_schedule(mon_only, t0, wed_1030);
        assert_eq!(core.snapshot(t0, wed_1030).status, TimerStatus::Idle);
        assert_eq!(
            core.schedule_state(wed_1030).runtime.status,
            ScheduleStatus::Waiting
        );
    }

    #[test]
    fn schedule_cadence_activates_at_start_fires_every_15m_and_ends_at_3pm() {
        let mut mono = Instant::now();
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        // Start just before 10:00 AM on Wednesday 2026-12-16
        let wed_0959 = utc_epoch_ms(2026, 12, 16, 9, 59, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_0959,
        );
        core.reconcile_schedule(mono, wed_0959);
        assert_eq!(
            core.schedule_state(wed_0959).runtime.status,
            ScheduleStatus::Waiting
        );
        assert_eq!(core.snapshot(mono, wed_0959).status, TimerStatus::Idle);

        // 10:00 AM arrives: activates immediately WITHOUT firing alarm; first reminder is 10:15 AM
        mono += Duration::from_secs(60);
        let wed_1000 = utc_epoch_ms(2026, 12, 16, 10, 0, 0);
        let eff_start = core.tick(mono, wed_1000);
        assert!(
            !eff_start
                .iter()
                .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })),
            "should not fire immediate alarm at 10:00 AM"
        );
        let snap_1000 = core.snapshot(mono, wed_1000);
        assert_eq!(snap_1000.status, TimerStatus::Running);
        assert_eq!(snap_1000.session_source, SessionSource::Schedule);
        assert_eq!(snap_1000.remaining_ms, 15 * 60_000);
        assert_eq!(
            snap_1000.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 15, 0))
        );

        // Verify all reminders from 10:15 through 14:45 (19 reminders total), and NO reminder at 15:00
        let mut curr_wall = wed_1000 + 15 * 60_000;
        mono += Duration::from_secs(15 * 60);
        let mut fired_slots = Vec::new();
        for expected_idx in 1..=19_u64 {
            let slot_eff = core.tick(mono, curr_wall);
            assert!(
                slot_eff
                    .iter()
                    .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })),
                "expected reminder #{expected_idx} at wall={curr_wall}"
            );
            fired_slots.push(curr_wall);

            mono += Duration::from_secs(10);
            curr_wall += 10_000;
            let finish_eff = core.tick(mono, curr_wall);
            assert!(finish_eff
                .iter()
                .any(|e| matches!(e, EngineEffect::AlarmStopped)));

            if expected_idx < 19 {
                assert_eq!(core.snapshot(mono, curr_wall).status, TimerStatus::Running);
                mono += Duration::from_millis(15 * 60_000 - 10_000);
                curr_wall += 15 * 60_000 - 10_000;
            }
        }

        // Total 19 reminders: 10:15 .. 14:45
        assert_eq!(fired_slots.len(), 19);
        assert_eq!(
            *fired_slots.last().expect("last"),
            utc_epoch_ms(2026, 12, 16, 14, 45, 0)
        );
        // After 14:45:10 alarm ends, status stays Idle (does NOT queue a 15:00 reminder)
        assert_eq!(core.snapshot(mono, curr_wall).status, TimerStatus::Idle);

        // Advance past 15:00:00 (end time) -> NEVER fires alarm at/after 3:00 PM; schedule completes cleanly
        let step_to_3pm = utc_epoch_ms(2026, 12, 16, 15, 0, 0) - curr_wall;
        mono += Duration::from_millis(step_to_3pm);
        curr_wall = utc_epoch_ms(2026, 12, 16, 15, 0, 0);
        let eff_end = core.tick(mono, curr_wall);
        assert!(!eff_end
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(core.snapshot(mono, curr_wall).status, TimerStatus::Idle);
        assert_eq!(
            core.schedule_state(curr_wall).runtime.status,
            ScheduleStatus::CompletedToday
        );
    }

    #[test]
    fn schedule_pause_resume_and_skip_today_semantics() {
        let mut mono = Instant::now();
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1005,
        );
        core.reconcile_schedule(mono, wed_1005);
        assert_eq!(core.snapshot(mono, wed_1005).remaining_ms, 10 * 60_000);

        // Pause schedule -> stops schedule countdown and prevents 10:15 reminder
        core.set_daily_schedule_paused(true, mono, wed_1005);
        assert_eq!(core.snapshot(mono, wed_1005).status, TimerStatus::Idle);
        assert_eq!(
            core.schedule_state(wed_1005).runtime.status,
            ScheduleStatus::Paused
        );

        mono += Duration::from_secs(12 * 60);
        let wed_1017 = utc_epoch_ms(2026, 12, 16, 10, 17, 0);
        let paused_eff = core.tick(mono, wed_1017);
        assert!(!paused_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));

        // Resume at 10:17 -> skips 10:15 and schedules 10:30 (13m remaining)
        core.set_daily_schedule_paused(false, mono, wed_1017);
        let resumed_snap = core.snapshot(mono, wed_1017);
        assert_eq!(resumed_snap.status, TimerStatus::Running);
        assert_eq!(resumed_snap.remaining_ms, 13 * 60_000);

        // Skip today -> stops schedule session, sets SkippedToday without disabling schedule
        let (skipped_sched, _) = core.skip_daily_schedule_today(mono, wed_1017);
        assert!(skipped_sched.enabled);
        assert_eq!(skipped_sched.skipped_date.as_deref(), Some("2026-12-16"));
        assert_eq!(core.snapshot(mono, wed_1017).status, TimerStatus::Idle);
        assert_eq!(
            core.schedule_state(wed_1017).runtime.status,
            ScheduleStatus::SkippedToday
        );

        // Enable next week's Wednesday (2026-12-23 at 10:00 AM) -> skips_date no longer blocks future day
        let next_wed_1000 = utc_epoch_ms(2026, 12, 23, 10, 0, 0);
        mono += Duration::from_secs(60);
        core.tick(mono, next_wed_1000);
        assert_eq!(
            core.schedule_state(next_wed_1000).runtime.status,
            ScheduleStatus::Active
        );
        assert_eq!(
            core.snapshot(mono, next_wed_1000).status,
            TimerStatus::Running
        );
    }

    #[test]
    fn restart_and_sleep_wake_recover_without_alarm_bursts() {
        let mut mono = Instant::now();
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });

        // Restart INSIDE window (10:22 AM) -> recovers to next slot 10:30 AM (8m remaining), 0 alarm burst
        let wed_1022 = utc_epoch_ms(2026, 12, 16, 10, 22, 0);
        let mut core_in = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            wed_1022,
        );
        let start_eff = core_in.reconcile_schedule(mono, wed_1022);
        assert!(!start_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        let snap = core_in.snapshot(mono, wed_1022);
        assert_eq!(snap.status, TimerStatus::Running);
        assert_eq!(snap.remaining_ms, 8 * 60_000);

        // Simulate sleep jump across multiple slots (10:22 -> 11:05, mono moved 200ms) -> 11:15 AM (10m left), 0 bursts
        mono += Duration::from_millis(200);
        let wed_1105 = utc_epoch_ms(2026, 12, 16, 11, 5, 0);
        let wake_eff = core_in.tick(mono, wed_1105);
        assert!(!wake_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert!(!wake_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::MissedInterval(_))));
        assert_eq!(core_in.snapshot(mono, wed_1105).remaining_ms, 10 * 60_000);

        // Sleep past window end (11:05 -> 16:00) -> stops session cleanly, no burst
        mono += Duration::from_millis(200);
        let wed_1600 = utc_epoch_ms(2026, 12, 16, 16, 0, 0);
        let end_wake_eff = core_in.tick(mono, wed_1600);
        assert!(!end_wake_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(core_in.snapshot(mono, wed_1600).status, TimerStatus::Idle);
        assert_eq!(
            core_in.schedule_state(wed_1600).runtime.status,
            ScheduleStatus::CompletedToday
        );

        // Restart OUTSIDE window (16:00) -> does not activate
        let mut core_out = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1600,
        );
        core_out.reconcile_schedule(mono, wed_1600);
        assert_eq!(core_out.snapshot(mono, wed_1600).status, TimerStatus::Idle);
    }

    #[test]
    fn manual_session_takes_precedence_and_recovers_schedule_when_stopped() {
        let mut mono = Instant::now();
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        // Start manual 30m timer at 9:50 AM with schedule configured for 10:00 AM .. 3:00 PM
        let wed_0950 = utc_epoch_ms(2026, 12, 16, 9, 50, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_0950,
        );
        core.start(mono, wed_0950).expect("manual start");
        assert_eq!(
            core.snapshot(mono, wed_0950).session_source,
            SessionSource::Manual
        );

        // 10:05 AM arrives during active manual timer -> manual timer is NOT overwritten!
        mono += Duration::from_secs(15 * 60);
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        core.tick(mono, wed_1005);
        let snap_1005 = core.snapshot(mono, wed_1005);
        assert_eq!(snap_1005.status, TimerStatus::Running);
        assert_eq!(snap_1005.session_source, SessionSource::Manual);
        assert_eq!(snap_1005.remaining_ms, 15 * 60_000);
        assert!(core.schedule_state(wed_1005).runtime.manual_precedence);

        // Editing or disabling schedule must NOT interrupt active manual session!
        let mut updated_sched = work_schedule(true);
        updated_sched.interval_minutes = 10;
        core.update_daily_schedule(updated_sched.clone(), mono, wed_1005);
        assert_eq!(core.snapshot(mono, wed_1005).status, TimerStatus::Running);
        assert_eq!(
            core.snapshot(mono, wed_1005).session_source,
            SessionSource::Manual
        );
        assert_eq!(core.snapshot(mono, wed_1005).remaining_ms, 15 * 60_000);

        core.update_daily_schedule(work_schedule(false), mono, wed_1005);
        assert_eq!(core.snapshot(mono, wed_1005).status, TimerStatus::Running);
        assert_eq!(
            core.snapshot(mono, wed_1005).session_source,
            SessionSource::Manual
        );

        // Re-enable schedule (15m cadence), then STOP manual timer at 10:07 AM -> schedule remains enabled & resumes at 10:15 AM!
        core.update_daily_schedule(work_schedule(true), mono, wed_1005);
        mono += Duration::from_secs(2 * 60);
        let wed_1007 = utc_epoch_ms(2026, 12, 16, 10, 7, 0);
        core.stop(mono, wed_1007).expect("manual stop");

        let recovered_snap = core.snapshot(mono, wed_1007);
        assert_eq!(recovered_snap.session_source, SessionSource::Schedule);
        assert_eq!(recovered_snap.status, TimerStatus::Running);
        assert_eq!(recovered_snap.remaining_ms, 8 * 60_000);
        assert!(core.schedule_state(wed_1007).schedule.enabled);

        // Now disabling schedule stops ONLY the schedule-owned session
        core.update_daily_schedule(work_schedule(false), mono, wed_1007);
        let disabled_snap = core.snapshot(mono, wed_1007);
        assert_eq!(disabled_snap.status, TimerStatus::Idle);
        assert_eq!(disabled_snap.session_source, SessionSource::Manual);
    }

    #[test]
    fn timezone_shift_recalculates_schedule_window_safely() {
        let mut mono = Instant::now();
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0), // UTC+0
        });
        let wed_1105_utc = utc_epoch_ms(2026, 12, 16, 11, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true), // 10:00..15:00 local
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            wed_1105_utc,
        );
        core.reconcile_schedule(mono, wed_1105_utc);
        assert_eq!(
            core.snapshot(mono, wed_1105_utc).status,
            TimerStatus::Running
        );
        assert_eq!(core.snapshot(mono, wed_1105_utc).remaining_ms, 10 * 60_000);

        // System timezone jumps +4 hours -> local time is now 15:05 (past 15:00 end window!)
        clock
            .offset_minutes
            .store(4 * 60, std::sync::atomic::Ordering::Relaxed);
        mono += Duration::from_secs(1);
        let wed_1105_01 = wed_1105_utc + 1_000;
        let shift_eff = core.tick(mono, wed_1105_01);
        assert!(!shift_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(core.snapshot(mono, wed_1105_01).status, TimerStatus::Idle);
        assert_eq!(
            core.schedule_state(wed_1105_01).runtime.status,
            ScheduleStatus::CompletedToday
        );
    }

    #[test]
    fn monotonic_ahead_of_wall_clock_does_not_cancel_schedule_alarm_or_duplicate() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });

        // Case 1: Monotonic reaches 15m deadline when wall clock is 1ms behind (10:14:59.999)
        let mut mono = Instant::now();
        let wed_1000 = utc_epoch_ms(2026, 12, 16, 10, 0, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            wed_1000,
        );
        core.reconcile_schedule(mono, wed_1000);
        assert_eq!(
            core.snapshot(mono, wed_1000).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 15, 0))
        );

        // Monotonic elapsed full 900_000ms, while wall clock elapsed only 899_999ms
        mono += Duration::from_millis(900_000);
        let wed_1014_59_999 = utc_epoch_ms(2026, 12, 16, 10, 15, 0) - 1;
        let eff_early = core.tick(mono, wed_1014_59_999);
        assert_eq!(
            eff_early
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1,
            "alarm must fire when monotonic deadline is reached"
        );
        assert!(
            !eff_early
                .iter()
                .any(|e| matches!(e, EngineEffect::AlarmStopped)),
            "same-tick reconcile must NOT cancel newly started alarm"
        );
        let snap_alarm = core.snapshot(mono, wed_1014_59_999);
        assert_eq!(snap_alarm.status, TimerStatus::Alarm);
        assert_eq!(
            snap_alarm.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // 2ms later (10:15:00.001): must NOT emit duplicate AlarmStarted or cancel alarm
        mono += Duration::from_millis(2);
        let wed_1015_00_001 = utc_epoch_ms(2026, 12, 16, 10, 15, 0) + 1;
        let eff_after = core.tick(mono, wed_1015_00_001);
        assert!(!eff_after
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert!(!eff_after
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        assert_eq!(
            core.snapshot(mono, wed_1015_00_001).status,
            TimerStatus::Alarm
        );

        // 10s later: alarm stops cleanly and preserves 10:30:00 target
        mono += Duration::from_millis(10_000);
        let eff_stop = core.tick(mono, wed_1015_00_001 + 10_000);
        assert!(eff_stop
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        let snap_running = core.snapshot(mono, wed_1015_00_001 + 10_000);
        assert_eq!(snap_running.status, TimerStatus::Running);
        assert_eq!(
            snap_running.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Case 2: Exact wall clock match (10:30:00.000) & Case 3: Wall ahead (+5ms at 10:45:00.005)
        let rem_to_1030 = snap_running.remaining_ms;
        mono += Duration::from_millis(rem_to_1030);
        let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
        let eff_exact = core.tick(mono, wed_1030);
        assert_eq!(
            eff_exact
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1
        );
        assert_eq!(
            core.snapshot(mono, wed_1030).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 45, 0))
        );

        // Finish 10:30 alarm, then reach 10:45 with wall 5ms ahead (10:45:00.005)
        mono += Duration::from_secs(10);
        core.tick(mono, wed_1030 + 10_000);
        mono += Duration::from_secs(15 * 60 - 10);
        let wed_1045_ahead = utc_epoch_ms(2026, 12, 16, 10, 45, 0) + 5;
        let eff_ahead = core.tick(mono, wed_1045_ahead);
        assert_eq!(
            eff_ahead
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1
        );
        // Next reminder stays anchored at 11:00:00 (remaining = 15m - 5ms), avoiding drift
        let snap_ahead = core.snapshot(mono, wed_1045_ahead);
        assert_eq!(
            snap_ahead.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 11, 0, 0))
        );
        assert_eq!(snap_ahead.remaining_ms, 15 * 60_000 - 5);

        // Backward system-clock shift within the same logical occurrence keeps consumed slots suppressed
        mono += Duration::from_secs(1);
        let jumped_back = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let eff_back = core.tick(mono, jumped_back);
        assert!(!eff_back
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(
            core.snapshot(mono, jumped_back).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 11, 0, 0))
        );
    }

    #[test]
    fn skip_schedule_slot_persists_across_subsequent_ticks_and_sleep_wake_and_restart() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            wed_1005,
        );
        core.reconcile_schedule(mono, wed_1005);
        assert_eq!(
            core.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 15, 0))
        );

        // Skip at 10:05 -> advances permanently to 10:30 (25m remaining)
        core.skip(mono, wed_1005).expect("skip schedule");
        let after_skip = core.snapshot(mono, wed_1005);
        assert_eq!(after_skip.status, TimerStatus::Running);
        assert_eq!(after_skip.session_source, SessionSource::Schedule);
        assert_eq!(
            after_skip.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
        assert_eq!(after_skip.remaining_ms, 25 * 60_000);
        assert_eq!(
            core.schedule_state(wed_1005).runtime.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Subsequent ticks at 10:05:01 and 10:06:00 MUST NOT restore or fire 10:15
        for &wall_at_tick in &[wed_1005 + 1_000, wed_1005 + 60_000] {
            mono += Duration::from_secs(1);
            let tick_eff = core.tick(mono, wall_at_tick);
            assert!(
                !tick_eff
                    .iter()
                    .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })),
                "skipped 10:15 slot must not fire alarm at {wall_at_tick}"
            );
            assert_eq!(
                core.snapshot(mono, wall_at_tick).next_reminder_epoch_ms,
                Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
            );
        }

        // Sleep jump from 10:06:00 -> 10:07:00 before 10:15 keeps 10:15 skipped (next stays 10:30)
        mono += Duration::from_secs(1);
        let wed_1007 = utc_epoch_ms(2026, 12, 16, 10, 7, 0);
        let sleep_eff = core.tick(mono, wed_1007);
        assert!(!sleep_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(
            core.snapshot(mono, wed_1007).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Simulated restart at 10:07 restores consumed 10:15 slot cleanly without reverting to 10:15
        let persisted = core.to_persisted_session(mono, wed_1007);
        assert_eq!(
            persisted.consumed_schedule_slot_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 15, 0))
        );
        let mut restarted = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1007,
        );
        restarted.restore_from_session(&persisted, mono, wed_1007);
        assert_eq!(
            restarted.snapshot(mono, wed_1007).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Advancing past 10:14:59 and 10:15:00 MUST NOT fire the skipped 10:15 slot
        for &(delta_secs, wall_at_tick) in &[
            (7 * 60 + 59, utc_epoch_ms(2026, 12, 16, 10, 14, 59)),
            (1, utc_epoch_ms(2026, 12, 16, 10, 15, 0)),
        ] {
            mono += Duration::from_secs(delta_secs);
            let tick_eff = restarted.tick(mono, wall_at_tick);
            assert!(
                !tick_eff
                    .iter()
                    .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })),
                "skipped 10:15 slot must not fire alarm at {wall_at_tick}"
            );
            assert_eq!(
                restarted
                    .snapshot(mono, wall_at_tick)
                    .next_reminder_epoch_ms,
                Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
            );
        }

        // Advance to 10:30 alarm, then skip during active alarm -> advances to 10:45
        mono += Duration::from_millis(
            restarted
                .snapshot(mono, utc_epoch_ms(2026, 12, 16, 10, 15, 0))
                .remaining_ms,
        );
        let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
        let alarm_eff = restarted.tick(mono, wed_1030);
        assert!(alarm_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(
            restarted.snapshot(mono, wed_1030).status,
            TimerStatus::Alarm
        );

        let skip_alarm_eff = restarted.skip(mono, wed_1030 + 2_000).expect("skip alarm");
        assert!(skip_alarm_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        let snap_post_alarm_skip = restarted.snapshot(mono, wed_1030 + 2_000);
        assert_eq!(snap_post_alarm_skip.status, TimerStatus::Running);
        assert_eq!(
            snap_post_alarm_skip.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 45, 0))
        );
    }

    #[test]
    fn confirmed_quick_duration_and_manual_completion_recover_active_schedule() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, false), // non-repeating manual profile
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1005,
        );
        core.reconcile_schedule(mono, wed_1005);
        assert!(core.is_active());
        assert_eq!(
            core.snapshot(mono, wed_1005).session_source,
            SessionSource::Schedule
        );

        // Apply confirmed 5m (300s) manual quick duration atomically while schedule is active
        let mut quick_profile = sample_profile(300, 5, false);
        quick_profile.interval_seconds = 300;
        let quick_eff = core.apply_quick_duration(quick_profile, true, mono, wed_1005);
        assert!(!quick_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));

        let snap_manual = core.snapshot(mono, wed_1005);
        assert_eq!(snap_manual.status, TimerStatus::Running);
        assert_eq!(snap_manual.session_source, SessionSource::Manual);
        assert_eq!(snap_manual.interval_duration_ms, 300_000);
        assert!(core.schedule_state(wed_1005).schedule.enabled);
        assert!(core.schedule_state(wed_1005).runtime.manual_precedence);

        // Subsequent tick preserves manual session cleanly
        mono += Duration::from_secs(60);
        let wed_1006 = wed_1005 + 60_000;
        core.tick(mono, wed_1006);
        assert_eq!(
            core.snapshot(mono, wed_1006).session_source,
            SessionSource::Manual
        );
        assert_eq!(core.snapshot(mono, wed_1006).remaining_ms, 240_000);

        // Complete the 5m non-repeating manual timer naturally (4m run -> 5s alarm -> finish)
        mono += Duration::from_secs(240);
        let wed_1010 = wed_1006 + 240_000;
        let alarm_eff = core.tick(mono, wed_1010);
        assert!(alarm_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(
            core.snapshot(mono, wed_1010).session_source,
            SessionSource::Manual
        );

        mono += Duration::from_secs(5);
        let wed_1010_05 = wed_1010 + 5_000;
        let finish_eff = core.tick(mono, wed_1010_05);
        assert!(finish_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));

        // After manual completion at 10:10:05, schedule resumes automatically at 10:15:00
        let resumed_snap = core.snapshot(mono, wed_1010_05);
        assert_eq!(resumed_snap.session_source, SessionSource::Schedule);
        assert_eq!(resumed_snap.status, TimerStatus::Running);
        assert_eq!(
            resumed_snap.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 15, 0))
        );
    }

    #[test]
    fn backward_wall_clock_1ms_during_alarm_does_not_cancel_or_duplicate() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1000 = utc_epoch_ms(2026, 12, 16, 10, 0, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1000,
        );
        core.reconcile_schedule(mono, wed_1000);

        mono += Duration::from_secs(15 * 60);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        let alarm_eff = core.tick(mono, wed_1015);
        assert_eq!(
            alarm_eff
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1
        );
        assert_eq!(core.snapshot(mono, wed_1015).status, TimerStatus::Alarm);

        // Wall time steps back 1ms while the 10:15 alarm is still ringing
        mono += Duration::from_millis(50);
        let wed_1014_59_999 = wed_1015 - 1;
        let back_eff = core.tick(mono, wed_1014_59_999);
        assert!(
            !back_eff
                .iter()
                .any(|e| matches!(e, EngineEffect::AlarmStopped)),
            "1ms backward jump must not cancel the ringing alarm"
        );
        assert!(
            !back_eff
                .iter()
                .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })),
            "1ms backward jump must not trigger a duplicate alarm"
        );
        let snap_during = core.snapshot(mono, wed_1014_59_999);
        assert_eq!(snap_during.status, TimerStatus::Alarm);
        assert_eq!(
            snap_during.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Crossing 10:15:00 again while ringing emits zero duplicate alarms, then finishes at 10s
        mono += Duration::from_millis(50);
        let recross_eff = core.tick(mono, wed_1015 + 49);
        assert!(!recross_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));

        mono += Duration::from_millis(9_900);
        let end_alarm_eff = core.tick(mono, wed_1015 + 9_949);
        assert!(end_alarm_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        assert_eq!(
            core.snapshot(mono, wed_1015 + 9_949).status,
            TimerStatus::Running
        );
        assert_eq!(
            core.snapshot(mono, wed_1015 + 9_949).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
    }

    #[test]
    fn backward_wall_clock_after_alarm_finishes_does_not_refire_reminder() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1000 = utc_epoch_ms(2026, 12, 16, 10, 0, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1000,
        );
        core.reconcile_schedule(mono, wed_1000);

        // 10:15 fires and its 10s alarm finishes at 10:15:10
        mono += Duration::from_secs(15 * 60);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        core.tick(mono, wed_1015);
        mono += Duration::from_secs(10);
        let wed_1015_10 = wed_1015 + 10_000;
        let stop_eff = core.tick(mono, wed_1015_10);
        assert!(stop_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        assert_eq!(
            core.snapshot(mono, wed_1015_10).status,
            TimerStatus::Running
        );

        // Wall clock moves back 20 seconds to 10:14:50, then advances back past 10:15:00
        mono += Duration::from_secs(1);
        let wed_1014_50 = wed_1015 - 10_000;
        let back_eff = core.tick(mono, wed_1014_50);
        assert!(!back_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(
            core.snapshot(mono, wed_1014_50).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        for offset_secs in 1_u64..=15 {
            mono += Duration::from_secs(1);
            let t = wed_1014_50 + offset_secs * 1_000;
            let eff = core.tick(mono, t);
            assert!(
                !eff.iter()
                    .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })),
                "10:15 must not refire after backward jump (wall={t})"
            );
            assert_eq!(
                core.snapshot(mono, t).next_reminder_epoch_ms,
                Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
            );
        }
    }

    #[test]
    fn skipped_reminder_survives_small_backward_clock_shift() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1005,
        );
        core.reconcile_schedule(mono, wed_1005);
        core.skip(mono, wed_1005).expect("skip 10:15");
        assert_eq!(
            core.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Small backward shift (10s to 10:04:50) -> 10:15 stays skipped
        mono += Duration::from_secs(1);
        let wed_1004_50 = wed_1005 - 10_000;
        let back_eff = core.tick(mono, wed_1004_50);
        assert!(!back_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(
            core.snapshot(mono, wed_1004_50).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Monotonically advance 10m -> crosses 10:15 without firing; fires only at 10:30 (25m total)
        mono += Duration::from_secs(10 * 60);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        let at_1015 = core.tick(mono, wed_1015);
        assert!(!at_1015
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(
            core.snapshot(mono, wed_1015).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
    }

    #[test]
    fn skipped_reminder_survives_large_backward_clock_shift_within_occurrence() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1005,
        );
        core.reconcile_schedule(mono, wed_1005);
        core.skip(mono, wed_1005).expect("skip 10:15");
        assert_eq!(
            core.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Large backward shift to 09:05 (before 10:00 start window -> Waiting, same local date 2026-12-16)
        mono += Duration::from_secs(1);
        let wed_0905 = utc_epoch_ms(2026, 12, 16, 9, 5, 0);
        core.tick(mono, wed_0905);
        assert_eq!(
            core.schedule_state(wed_0905).runtime.status,
            ScheduleStatus::Waiting
        );
        assert_eq!(core.snapshot(mono, wed_0905).status, TimerStatus::Idle);

        // Clock moves forward back into 10:05 on the same occurrence -> 10:15 must STILL stay skipped!
        mono += Duration::from_secs(1);
        core.tick(mono, wed_1005);
        let reentered = core.snapshot(mono, wed_1005);
        assert_eq!(reentered.status, TimerStatus::Running);
        assert_eq!(
            reentered.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Skip 10:30 as well, then move wall clock back 15m from 10:20 to 10:05 -> both 10:15 & 10:30 stay skipped (next = 10:45)
        mono += Duration::from_secs(15 * 60);
        let wed_1020 = utc_epoch_ms(2026, 12, 16, 10, 20, 0);
        core.tick(mono, wed_1020);
        core.skip(mono, wed_1020).expect("skip 10:30");
        assert_eq!(
            core.snapshot(mono, wed_1020).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 45, 0))
        );

        mono += Duration::from_secs(1);
        core.tick(mono, wed_1005);
        assert_eq!(
            core.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 45, 0))
        );
        assert_eq!(
            core.schedule_state(wed_1005).runtime.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 45, 0))
        );
    }

    #[test]
    fn skipped_reminder_survives_manual_quick_duration_completing_before_slot() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, false),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1005,
        );
        core.reconcile_schedule(mono, wed_1005);

        // At 10:05 skip 10:15 -> next becomes 10:30
        core.skip(mono, wed_1005).expect("skip 10:15");
        assert_eq!(
            core.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // At 10:06 confirm 5m manual quick duration (5s alarm, non-repeating)
        mono += Duration::from_secs(60);
        let wed_1006 = utc_epoch_ms(2026, 12, 16, 10, 6, 0);
        core.apply_quick_duration(sample_profile(300, 5, false), true, mono, wed_1006);
        assert_eq!(
            core.snapshot(mono, wed_1006).session_source,
            SessionSource::Manual
        );

        // Manual session completes at 10:11:05 (before skipped 10:15 slot)
        mono += Duration::from_secs(300);
        let wed_1011 = utc_epoch_ms(2026, 12, 16, 10, 11, 0);
        let alarm_eff = core.tick(mono, wed_1011);
        assert!(alarm_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));

        mono += Duration::from_secs(5);
        let wed_1011_05 = wed_1011 + 5_000;
        let finish_eff = core.tick(mono, wed_1011_05);
        assert!(finish_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));

        // Schedule resumes targeting 10:30:00, NOT restoring skipped 10:15:00
        let recovered = core.snapshot(mono, wed_1011_05);
        assert_eq!(recovered.session_source, SessionSource::Schedule);
        assert_eq!(recovered.status, TimerStatus::Running);
        assert_eq!(
            recovered.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
        assert_eq!(recovered.remaining_ms, 18 * 60_000 + 55_000);

        // Crossing 10:15:00 fires zero alarms
        mono += Duration::from_secs(3 * 60 + 55);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        let at_1015 = core.tick(mono, wed_1015);
        assert!(!at_1015
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert_eq!(
            core.snapshot(mono, wed_1015).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
    }

    #[test]
    fn skipped_reminder_survives_restart_during_manual_quick_duration() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, false),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            wed_1005,
        );
        core.reconcile_schedule(mono, wed_1005);
        core.skip(mono, wed_1005).expect("skip 10:15");

        // At 10:06 start 5m manual quick duration; shut down at 10:07
        mono += Duration::from_secs(60);
        let wed_1006 = utc_epoch_ms(2026, 12, 16, 10, 6, 0);
        core.apply_quick_duration(sample_profile(300, 5, false), true, mono, wed_1006);

        mono += Duration::from_secs(60);
        let wed_1007 = utc_epoch_ms(2026, 12, 16, 10, 7, 0);
        core.tick(mono, wed_1007);
        let persisted = core.to_persisted_session(mono, wed_1007);
        assert_eq!(persisted.session_source, SessionSource::Manual);
        assert_eq!(
            persisted.consumed_schedule_slot_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 15, 0))
        );
        assert!(persisted.consumed_schedule_occurrence.is_some());

        // Sub-case A: App restarts with restore_session = true at 10:07, completes 5m manual at 10:11:05
        let mut restarted = TimerCore::new_with_clock(
            sample_profile(300, 5, false),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            wed_1007,
        );
        restarted.restore_from_session(&persisted, mono, wed_1007);
        assert_eq!(
            restarted.snapshot(mono, wed_1007).session_source,
            SessionSource::Manual
        );
        assert_eq!(
            restarted.snapshot(mono, wed_1007).status,
            TimerStatus::Running
        );

        mono += Duration::from_secs(4 * 60);
        let wed_1011 = utc_epoch_ms(2026, 12, 16, 10, 11, 0);
        restarted.tick(mono, wed_1011);
        mono += Duration::from_secs(5);
        let wed_1011_05 = wed_1011 + 5_000;
        restarted.tick(mono, wed_1011_05);

        let after_restart_manual = restarted.snapshot(mono, wed_1011_05);
        assert_eq!(after_restart_manual.session_source, SessionSource::Schedule);
        assert_eq!(
            after_restart_manual.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Sub-case B: App restarts at 10:07 with restore_session = false -> still keeps 10:15 skipped
        let mut no_restore = TimerCore::new_with_clock(
            sample_profile(300, 5, false),
            work_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1007,
        );
        no_restore.restore_consumed_schedule_state(&persisted, wed_1007);
        no_restore.reconcile_schedule(mono, wed_1007);
        assert_eq!(
            no_restore.snapshot(mono, wed_1007).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
    }

    #[test]
    fn next_daily_schedule_occurrence_fires_normally_despite_previous_day_consumed_slots() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1440 = utc_epoch_ms(2026, 12, 16, 14, 40, 0);
        let mut sched = work_schedule(true);
        sched.days_of_week = vec![
            crate::models::ScheduleWeekday::Wed,
            crate::models::ScheduleWeekday::Thu,
        ];
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            sched,
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1440,
        );
        core.reconcile_schedule(mono, wed_1440);
        assert_eq!(
            core.snapshot(mono, wed_1440).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 14, 45, 0))
        );

        // Consume Wednesday's final reminder (14:45) and complete Wednesday's window
        mono += Duration::from_secs(5 * 60);
        let wed_1445 = utc_epoch_ms(2026, 12, 16, 14, 45, 0);
        let wed_alarm = core.tick(mono, wed_1445);
        assert!(wed_alarm
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));

        mono += Duration::from_secs(15 * 60);
        let wed_1500 = utc_epoch_ms(2026, 12, 16, 15, 0, 0);
        core.tick(mono, wed_1500);
        assert_eq!(
            core.schedule_state(wed_1500).runtime.status,
            ScheduleStatus::CompletedToday
        );

        // Next day Thursday 2026-12-17 at 10:00:00 activates fresh occurrence with 10:15 reminder
        mono += Duration::from_secs(1);
        let thu_1000 = utc_epoch_ms(2026, 12, 17, 10, 0, 0);
        core.tick(mono, thu_1000);
        let thu_sched = core.schedule_state(thu_1000);
        assert_eq!(thu_sched.runtime.status, ScheduleStatus::Active);
        assert_eq!(
            thu_sched.runtime.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 17, 10, 15, 0))
        );
        let thu_snap = core.snapshot(mono, thu_1000);
        assert_eq!(thu_snap.session_source, SessionSource::Schedule);
        assert_eq!(thu_snap.status, TimerStatus::Running);
        assert_eq!(thu_snap.remaining_ms, 15 * 60_000);

        // 15m later on Thursday 10:15:00 -> fires normally!
        mono += Duration::from_secs(15 * 60);
        let thu_1015 = utc_epoch_ms(2026, 12, 17, 10, 15, 0);
        let thu_alarm = core.tick(mono, thu_1015);
        assert_eq!(
            thu_alarm
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1
        );
    }

    fn tue_wed_schedule(enabled: bool) -> DailySchedule {
        DailySchedule {
            enabled,
            start_minutes_local: 10 * 60,
            end_minutes_local: 15 * 60,
            interval_minutes: 15,
            days_of_week: vec![
                crate::models::ScheduleWeekday::Tue,
                crate::models::ScheduleWeekday::Wed,
                crate::models::ScheduleWeekday::Thu,
            ],
            skipped_date: None,
            paused: false,
        }
    }

    #[test]
    fn cross_midnight_rollback_after_alarm_finishes_does_not_refire_wed_1015_and_fires_1030() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1000 = utc_epoch_ms(2026, 12, 16, 10, 0, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            tue_wed_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1000,
        );
        core.reconcile_schedule(mono, wed_1000);

        // Wed 10:15 fires and completes its 10s alarm cleanly
        mono += Duration::from_secs(15 * 60);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        let alarm_eff = core.tick(mono, wed_1015);
        assert_eq!(
            alarm_eff
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1
        );
        mono += Duration::from_secs(10);
        let wed_1015_10 = wed_1015 + 10_000;
        assert!(core
            .tick(mono, wed_1015_10)
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));

        // Clock moves backwards across midnight to Tuesday 10:05
        mono += Duration::from_secs(5);
        let tue_1005 = utc_epoch_ms(2026, 12, 15, 10, 5, 0);
        core.tick(mono, tue_1005);
        assert_eq!(
            core.snapshot(mono, tue_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 15, 10, 15, 0))
        );

        // Even if Tuesday 10:15 also fires on Tuesday, Wednesday's consumed 10:15 stays intact
        mono += Duration::from_secs(10 * 60);
        let tue_1015 = utc_epoch_ms(2026, 12, 15, 10, 15, 0);
        core.tick(mono, tue_1015);
        mono += Duration::from_secs(10);
        core.tick(mono, tue_1015 + 10_000);

        // Clock returns forward to Wednesday 10:05 (before 10:15)
        mono += Duration::from_secs(1);
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        core.tick(mono, wed_1005);
        let resumed_wed = core.snapshot(mono, wed_1005);
        assert_eq!(resumed_wed.status, TimerStatus::Running);
        assert_eq!(
            resumed_wed.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
        assert_eq!(resumed_wed.remaining_ms, 25 * 60_000);

        // Crossing Wed 10:15 does NOT refire; Wed 10:30 fires normally
        mono += Duration::from_secs(10 * 60);
        let at_wed_1015 = core.tick(mono, wed_1015);
        assert!(!at_wed_1015
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));

        mono += Duration::from_secs(15 * 60);
        let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
        let at_wed_1030 = core.tick(mono, wed_1030);
        assert_eq!(
            at_wed_1030
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1
        );
    }

    #[test]
    fn cross_midnight_rollback_during_active_alarm_preserves_alarm_until_monotonic_completion() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1000 = utc_epoch_ms(2026, 12, 16, 10, 0, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            tue_wed_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1000,
        );
        core.reconcile_schedule(mono, wed_1000);

        // Trigger Wed 10:15 active alarm (10s monotonic duration)
        mono += Duration::from_secs(15 * 60);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        core.tick(mono, wed_1015);
        assert_eq!(core.snapshot(mono, wed_1015).status, TimerStatus::Alarm);

        // 2s into alarm, wall clock jumps back to Tuesday 14:00 -> active alarm must NOT cancel or be replaced
        mono += Duration::from_secs(2);
        let tue_1400 = utc_epoch_ms(2026, 12, 15, 14, 0, 0);
        let back_during_alarm = core.tick(mono, tue_1400);
        assert!(!back_during_alarm
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        assert!(!back_during_alarm
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        let snap_mid_alarm = core.snapshot(mono, tue_1400);
        assert_eq!(snap_mid_alarm.status, TimerStatus::Alarm);
        assert_eq!(snap_mid_alarm.alarm_remaining_ms, 8_000);

        // 8s later monotonic alarm deadline expires -> stops alarm and recalculates using Tuesday local time (14:15)
        mono += Duration::from_secs(8);
        let tue_1400_08 = tue_1400 + 8_000;
        let finish_eff = core.tick(mono, tue_1400_08);
        assert!(finish_eff
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        let after_finish = core.snapshot(mono, tue_1400_08);
        assert_eq!(after_finish.status, TimerStatus::Running);
        assert_eq!(
            after_finish.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 15, 14, 15, 0))
        );

        // Move back forward to Wednesday 10:05 -> Wed 10:15 remains consumed, targets Wed 10:30
        mono += Duration::from_secs(1);
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        core.tick(mono, wed_1005);
        assert_eq!(
            core.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
    }

    #[test]
    fn skipped_wed_1015_survives_rollback_to_tuesday_restart_on_tuesday_and_manual_interruption() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 5, false),
            tue_wed_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            wed_1005,
        );
        core.reconcile_schedule(mono, wed_1005);

        // Skip Wed 10:15 -> targets Wed 10:30
        core.skip(mono, wed_1005).expect("skip wed 10:15");
        assert_eq!(
            core.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Roll back to Tuesday 10:05 in memory, then return to Wednesday 10:05 -> stays skipped (10:30)
        mono += Duration::from_secs(1);
        let tue_1005 = utc_epoch_ms(2026, 12, 15, 10, 5, 0);
        core.tick(mono, tue_1005);
        assert_eq!(
            core.snapshot(mono, tue_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 15, 10, 15, 0))
        );

        // Interrupt with a manual quick-duration timer while on Tuesday and complete it on Tuesday
        mono += Duration::from_secs(10);
        core.apply_quick_duration(sample_profile(300, 5, false), true, mono, tue_1005 + 10_000);
        assert_eq!(
            core.snapshot(mono, tue_1005 + 10_000).session_source,
            SessionSource::Manual
        );

        // Simulate app restart WHILE still on Tuesday (both restore_session = true and false)
        mono += Duration::from_secs(60);
        let tue_1006_10 = tue_1005 + 70_000;
        let persisted_on_tue = core.to_persisted_session(mono, tue_1006_10);
        assert!(persisted_on_tue
            .consumed_schedule_history
            .iter()
            .any(|e| e.occurrence.local_date == "2026-12-16"
                && e.consumed_through_slot_ms == utc_epoch_ms(2026, 12, 16, 10, 15, 0)));

        let mut restarted = TimerCore::new_with_clock(
            sample_profile(300, 5, false),
            tue_wed_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            tue_1006_10,
        );
        restarted.restore_from_session(&persisted_on_tue, mono, tue_1006_10);
        // Complete the manual timer on Tuesday (remaining 4m + 5s alarm)
        mono += Duration::from_secs(4 * 60);
        restarted.tick(mono, tue_1006_10 + 240_000);
        mono += Duration::from_secs(5);
        restarted.tick(mono, tue_1006_10 + 245_000);
        assert_eq!(
            restarted
                .snapshot(mono, tue_1006_10 + 245_000)
                .session_source,
            SessionSource::Schedule
        );

        // Move clock back to Wednesday 10:05 after restart + manual completion on Tuesday -> 10:15 STILL skipped!
        mono += Duration::from_secs(1);
        restarted.tick(mono, wed_1005);
        assert_eq!(
            restarted.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );

        // Crossing Wed 10:15 fires zero alarms; Wed 10:30 fires normally
        mono += Duration::from_secs(10 * 60);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        assert!(!core
            .tick(mono, wed_1015)
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));
        assert!(!restarted
            .tick(mono, wed_1015)
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStarted { .. })));

        mono += Duration::from_secs(15 * 60);
        let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
        assert_eq!(
            restarted
                .tick(mono, wed_1030)
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1
        );

        // Also check restore_session = false startup on Tuesday retains Wednesday's consumed slot
        let mut no_restore = TimerCore::new_with_clock(
            sample_profile(300, 5, false),
            tue_wed_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            tue_1006_10,
        );
        no_restore.restore_consumed_schedule_state(&persisted_on_tue, tue_1006_10);
        no_restore.reconcile_schedule(mono, tue_1006_10);
        mono += Duration::from_secs(1);
        no_restore.tick(mono, wed_1005);
        assert_eq!(
            no_restore.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 10, 30, 0))
        );
    }

    #[test]
    fn timezone_shift_across_local_midnight_and_restore_preserves_consumed_and_active_alarm() {
        // UTC+4 -> 06:00Z is Wed 10:00 local, 06:15Z is Wed 10:15 local
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(4 * 60),
        });
        let mut mono = Instant::now();
        let utc_0600 = utc_epoch_ms(2026, 12, 16, 6, 0, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            tue_wed_schedule(true),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            utc_0600,
        );
        core.reconcile_schedule(mono, utc_0600);
        assert_eq!(
            core.snapshot(mono, utc_0600).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 6, 15, 0))
        );

        // Skip Wed 10:15 local (06:15Z), then switch timezone to UTC-12 (06:01Z becomes Tue 18:01 local -> CompletedToday)
        core.skip(mono, utc_0600).expect("skip 10:15 local");
        assert_eq!(
            core.snapshot(mono, utc_0600).next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 6, 30, 0))
        );

        clock
            .offset_minutes
            .store(-12 * 60, std::sync::atomic::Ordering::Relaxed);
        mono += Duration::from_secs(60);
        let utc_0601 = utc_epoch_ms(2026, 12, 16, 6, 1, 0);
        core.tick(mono, utc_0601);
        assert_eq!(
            core.schedule_state(utc_0601).runtime.status,
            ScheduleStatus::CompletedToday
        );

        // Restore original UTC+4 timezone at 06:02Z (Wed 10:02 local) -> 06:15Z stays skipped, targets 06:30Z
        clock
            .offset_minutes
            .store(4 * 60, std::sync::atomic::Ordering::Relaxed);
        mono += Duration::from_secs(60);
        let utc_0602 = utc_epoch_ms(2026, 12, 16, 6, 2, 0);
        core.tick(mono, utc_0602);
        let restored = core.snapshot(mono, utc_0602);
        assert_eq!(restored.status, TimerStatus::Running);
        assert_eq!(
            restored.next_reminder_epoch_ms,
            Some(utc_epoch_ms(2026, 12, 16, 6, 30, 0))
        );
    }

    #[test]
    fn history_retention_pruning_and_config_changes_behave_safely() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let all_days = DailySchedule {
            enabled: true,
            start_minutes_local: 10 * 60,
            end_minutes_local: 15 * 60,
            interval_minutes: 15,
            days_of_week: vec![
                crate::models::ScheduleWeekday::Mon,
                crate::models::ScheduleWeekday::Tue,
                crate::models::ScheduleWeekday::Wed,
                crate::models::ScheduleWeekday::Thu,
                crate::models::ScheduleWeekday::Fri,
                crate::models::ScheduleWeekday::Sat,
                crate::models::ScheduleWeekday::Sun,
            ],
            skipped_date: None,
            paused: false,
        };
        let day1_1000 = utc_epoch_ms(2026, 11, 10, 10, 0, 0);
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            all_days.clone(),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            day1_1000,
        );

        // Consume 10:15 on 25 consecutive days -> bounded by retention (14 days) and MAX_CONSUMED_SCHEDULE_HISTORY_ENTRIES (32)
        let mut last_day_1005 = day1_1000;
        for day_offset in 0..25_u64 {
            let day_1000 = day1_1000 + day_offset * 24 * 60 * 60 * 1000;
            let day_1005 = day_1000 + 5 * 60_000;
            mono += Duration::from_secs(10);
            core.tick(mono, day_1005);
            core.skip(mono, day_1005).expect("skip 10:15 on day");
            last_day_1005 = day_1005;
        }
        assert!(
            core.schedule_consumed_history.len()
                <= crate::models::MAX_CONSUMED_SCHEDULE_HISTORY_ENTRIES
        );
        assert_eq!(core.schedule_consumed_history.len(), 15); // today + past 14 days

        // Rolling back 1 day from the latest day keeps latest day's consumed 10:15 protected
        let prev_day_1005 = last_day_1005 - 24 * 60 * 60 * 1000;
        mono += Duration::from_secs(1);
        core.tick(mono, prev_day_1005);
        mono += Duration::from_secs(1);
        core.tick(mono, last_day_1005);
        assert_eq!(
            core.snapshot(mono, last_day_1005).next_reminder_epoch_ms,
            Some(last_day_1005 + 25 * 60_000) // 10:30, NOT 10:15
        );

        // Editing schedule configuration purges unrelated old-config entries so new/edited config never inherits them
        let mut edited = all_days.clone();
        edited.interval_minutes = 20;
        core.update_daily_schedule(edited, mono, last_day_1005);
        assert!(core.schedule_consumed_history.is_empty());
        assert_eq!(
            core.snapshot(mono, last_day_1005).next_reminder_epoch_ms,
            Some(last_day_1005 + 15 * 60_000) // 10:20 under 20m interval
        );

        // Even reverting back to 15m computes fresh future slots rather than inheriting cleared history
        core.update_daily_schedule(all_days, mono, last_day_1005);
        assert_eq!(
            core.snapshot(mono, last_day_1005).next_reminder_epoch_ms,
            Some(last_day_1005 + 10 * 60_000) // fresh 10:15 under edited config
        );
    }

    #[test]
    fn reset_to_defaults_history_clear_and_normal_edit_preservation() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1000 = utc_epoch_ms(2026, 12, 16, 10, 0, 0);
        let default_enabled = DailySchedule {
            enabled: true,
            ..DailySchedule::default()
        };
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            default_enabled.clone(),
            true,
            SleepWakePolicy::NotifyOnce,
            clock.clone(),
            mono,
            wed_1000,
        );
        core.reconcile_schedule(mono, wed_1000);

        // Fire Wed 10:15 reminder on the default daily schedule (10:00..15:00, 15m)
        mono += Duration::from_secs(15 * 60);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        assert_eq!(
            core.tick(mono, wed_1015)
                .iter()
                .filter(|e| matches!(e, EngineEffect::AlarmStarted { .. }))
                .count(),
            1
        );
        mono += Duration::from_secs(10);
        core.tick(mono, wed_1015 + 10_000);
        assert_eq!(core.schedule_consumed_history.len(), 1);

        // Normal schedule edit keeping start/end/interval (adding Sat) preserves valid history
        let mut added_sat = default_enabled.clone();
        added_sat
            .days_of_week
            .push(crate::models::ScheduleWeekday::Sat);
        core.update_daily_schedule(added_sat, mono, wed_1015 + 10_000);
        assert_eq!(core.schedule_consumed_history.len(), 1);

        // Dedicated clear_consumed_schedule_history + resetting to DailySchedule::default clears history
        core.clear_consumed_schedule_history();
        core.update_daily_schedule(DailySchedule::default(), mono, wed_1015 + 10_000);
        assert!(core.schedule_consumed_history.is_empty());

        // Re-enabling default schedule at Wed 10:05 starts clean (next = 10:15, not 10:30)
        mono += Duration::from_secs(1);
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        core.update_daily_schedule(default_enabled.clone(), mono, wed_1005);
        assert!(core.schedule_consumed_history.is_empty());
        assert_eq!(
            core.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(wed_1015)
        );

        // Restarting with cleared session stays clean
        let cleared_session = core.to_persisted_session(mono, wed_1005);
        assert!(cleared_session.consumed_schedule_history.is_empty());
        let mut restarted = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            default_enabled,
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1005,
        );
        restarted.restore_from_session(&cleared_session, mono, wed_1005);
        assert!(restarted.schedule_consumed_history.is_empty());
        assert_eq!(
            restarted.snapshot(mono, wed_1005).next_reminder_epoch_ms,
            Some(wed_1015)
        );
    }

    #[test]
    fn atomic_reset_to_defaults_bumps_epoch_and_tags_effects() {
        let clock = Arc::new(DynamicOffsetClock {
            offset_minutes: std::sync::atomic::AtomicI32::new(0),
        });
        let mut mono = Instant::now();
        let wed_1000 = utc_epoch_ms(2026, 12, 16, 10, 0, 0);
        let default_enabled = DailySchedule {
            enabled: true,
            ..DailySchedule::default()
        };
        let mut core = TimerCore::new_with_clock(
            sample_profile(1800, 10, true),
            default_enabled.clone(),
            true,
            SleepWakePolicy::NotifyOnce,
            clock,
            mono,
            wed_1000,
        );
        core.reconcile_schedule(mono, wed_1000);
        assert_eq!(core.reset_epoch(), 0);

        // Pausing a running schedule-owned countdown emits DailyScheduleSynced with reset_epoch == 0.
        let pause_effects = core
            .pause(mono, wed_1000 + 60_000)
            .expect("pause running schedule");
        assert!(pause_effects
            .iter()
            .any(|e| matches!(e, EngineEffect::DailyScheduleSynced { reset_epoch: 0, .. })));
        core.set_daily_schedule_paused(false, mono, wed_1000 + 60_000);

        // Trigger alarm at Wed 10:15 -> PersistSession carries reset_epoch == 0.
        mono += Duration::from_secs(15 * 60);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        let pre_effects = core.tick(mono, wed_1015);
        assert!(pre_effects
            .iter()
            .any(|e| matches!(e, EngineEffect::PersistSession { reset_epoch: 0, .. })));
        assert_eq!(core.status, TimerStatus::Alarm);

        // Single atomic TimerCore::reset_to_defaults adopts epoch 1, clears history, stops alarm, and restores Idle/Manual.
        let reset_profile = sample_profile(900, 5, false);
        let reset_effects = core.reset_to_defaults(
            1,
            reset_profile.clone(),
            true,
            false,
            SleepWakePolicy::RestartFresh,
            mono,
            wed_1015,
        );
        assert_eq!(core.reset_epoch(), 1);
        assert_eq!(core.to_persisted_session(mono, wed_1015).reset_epoch, 1);
        assert!(core.schedule_consumed_history.is_empty());
        assert!(!core.schedule.enabled);
        assert_eq!(core.status, TimerStatus::Idle);
        assert_eq!(core.session_source, SessionSource::Manual);
        assert_eq!(core.profile.id, reset_profile.id);
        assert_eq!(core.interval_duration_ms, 900_000);
        assert!(reset_effects
            .iter()
            .any(|e| matches!(e, EngineEffect::AlarmStopped)));
        assert!(!reset_effects
            .iter()
            .any(|e| matches!(e, EngineEffect::PersistSession { .. })));

        // Post-reset mutations emit effects tagged with reset_epoch == 1.
        let start_effects = core.start(mono, wed_1015).expect("post-reset start");
        assert!(start_effects
            .iter()
            .any(|e| matches!(e, EngineEffect::PersistSession { reset_epoch: 1, .. })));
    }
}
