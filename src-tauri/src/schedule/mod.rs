use chrono::{
    Datelike, Duration as ChronoDuration, Local, LocalResult, NaiveDate, TimeZone, Weekday,
};

use crate::models::{DailySchedule, ScheduleStatus, ScheduleWeekday};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleEvaluation {
    pub status: ScheduleStatus,
    pub local_date: String,
    pub in_active_window: bool,
    pub window_start_epoch_ms: Option<u64>,
    pub window_end_epoch_ms: Option<u64>,
    pub next_reminder_epoch_ms: Option<u64>,
    pub has_following_reminder_after_next: bool,
    pub next_activation_epoch_ms: Option<u64>,
    pub skipped_today: bool,
}

pub trait ScheduleClock: Send + Sync {
    fn local_date(&self, now_wall_ms: u64) -> NaiveDate;
    fn local_minutes_to_epoch_ms(&self, date: NaiveDate, minutes_of_day: u16) -> u64;
}

#[derive(Debug, Default)]
pub struct SystemScheduleClock;

impl ScheduleClock for SystemScheduleClock {
    fn local_date(&self, now_wall_ms: u64) -> NaiveDate {
        local_date_for_tz(&Local, now_wall_ms)
    }

    fn local_minutes_to_epoch_ms(&self, date: NaiveDate, minutes_of_day: u16) -> u64 {
        resolve_local_minutes_for_tz(&Local, date, minutes_of_day)
    }
}

#[derive(Debug, Clone)]
pub struct TzScheduleClock<Tz>(pub Tz);

impl<Tz> ScheduleClock for TzScheduleClock<Tz>
where
    Tz: TimeZone + Send + Sync,
{
    fn local_date(&self, now_wall_ms: u64) -> NaiveDate {
        local_date_for_tz(&self.0, now_wall_ms)
    }

    fn local_minutes_to_epoch_ms(&self, date: NaiveDate, minutes_of_day: u16) -> u64 {
        resolve_local_minutes_for_tz(&self.0, date, minutes_of_day)
    }
}

pub fn local_date_for_tz<Tz: TimeZone>(tz: &Tz, now_wall_ms: u64) -> NaiveDate {
    let millis = i64::try_from(now_wall_ms).unwrap_or(i64::MAX);
    chrono::DateTime::from_timestamp_millis(millis)
        .map(|utc| utc.with_timezone(tz).date_naive())
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(1970, 1, 1).unwrap_or_default())
}

pub fn resolve_local_minutes_for_tz<Tz: TimeZone>(
    tz: &Tz,
    date: NaiveDate,
    minutes_of_day: u16,
) -> u64 {
    let clamped = minutes_of_day.min(24 * 60 - 1);
    let hour = u32::from(clamped / 60);
    let minute = u32::from(clamped % 60);
    let base_naive = date
        .and_hms_opt(hour, minute, 0)
        .unwrap_or_else(|| date.and_hms_opt(0, 0, 0).unwrap_or_default());

    match tz.from_local_datetime(&base_naive) {
        LocalResult::Single(dt) | LocalResult::Ambiguous(dt, _) => {
            u64::try_from(dt.timestamp_millis()).unwrap_or(0)
        }
        LocalResult::None => {
            // Local time fell inside a DST spring-forward gap: advance to the first valid instant after the gap.
            for offset_min in 1_i64..=180 {
                let candidate = base_naive + ChronoDuration::minutes(offset_min);
                match tz.from_local_datetime(&candidate) {
                    LocalResult::Single(dt) | LocalResult::Ambiguous(dt, _) => {
                        return u64::try_from(dt.timestamp_millis()).unwrap_or(0);
                    }
                    LocalResult::None => continue,
                }
            }
            0
        }
    }
}

pub fn weekday_from_chrono(weekday: Weekday) -> ScheduleWeekday {
    match weekday {
        Weekday::Mon => ScheduleWeekday::Mon,
        Weekday::Tue => ScheduleWeekday::Tue,
        Weekday::Wed => ScheduleWeekday::Wed,
        Weekday::Thu => ScheduleWeekday::Thu,
        Weekday::Fri => ScheduleWeekday::Fri,
        Weekday::Sat => ScheduleWeekday::Sat,
        Weekday::Sun => ScheduleWeekday::Sun,
    }
}

fn format_naive_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn find_next_activation_epoch_ms(
    schedule: &DailySchedule,
    clock: &dyn ScheduleClock,
    today: NaiveDate,
    now_wall_ms: u64,
) -> Option<u64> {
    if !schedule.enabled || schedule.days_of_week.is_empty() {
        return None;
    }

    for day_offset in 0_i64..=7 {
        let Some(candidate_date) = today.checked_add_signed(ChronoDuration::days(day_offset))
        else {
            continue;
        };
        let weekday = weekday_from_chrono(candidate_date.weekday());
        if !schedule.days_of_week.contains(&weekday) {
            continue;
        }
        let date_str = format_naive_date(candidate_date);
        if schedule.skipped_date.as_deref() == Some(date_str.as_str()) {
            continue;
        }
        let start_ms =
            clock.local_minutes_to_epoch_ms(candidate_date, schedule.start_minutes_local);
        if day_offset == 0 && now_wall_ms >= start_ms {
            continue;
        }
        return Some(start_ms);
    }

    None
}

pub fn evaluate_schedule(
    schedule: &DailySchedule,
    clock: &dyn ScheduleClock,
    now_wall_ms: u64,
) -> ScheduleEvaluation {
    let today = clock.local_date(now_wall_ms);
    let local_date = format_naive_date(today);
    let weekday = weekday_from_chrono(today.weekday());
    let skipped_today = schedule.skipped_date.as_deref() == Some(local_date.as_str());

    if !schedule.enabled {
        return ScheduleEvaluation {
            status: ScheduleStatus::Disabled,
            local_date,
            in_active_window: false,
            window_start_epoch_ms: None,
            window_end_epoch_ms: None,
            next_reminder_epoch_ms: None,
            has_following_reminder_after_next: false,
            next_activation_epoch_ms: None,
            skipped_today,
        };
    }

    let next_activation = find_next_activation_epoch_ms(schedule, clock, today, now_wall_ms);

    if skipped_today {
        return ScheduleEvaluation {
            status: ScheduleStatus::SkippedToday,
            local_date,
            in_active_window: false,
            window_start_epoch_ms: None,
            window_end_epoch_ms: None,
            next_reminder_epoch_ms: None,
            has_following_reminder_after_next: false,
            next_activation_epoch_ms: next_activation,
            skipped_today: true,
        };
    }

    if !schedule.days_of_week.contains(&weekday) {
        return ScheduleEvaluation {
            status: ScheduleStatus::Waiting,
            local_date,
            in_active_window: false,
            window_start_epoch_ms: None,
            window_end_epoch_ms: None,
            next_reminder_epoch_ms: None,
            has_following_reminder_after_next: false,
            next_activation_epoch_ms: next_activation,
            skipped_today: false,
        };
    }

    let win_start = clock.local_minutes_to_epoch_ms(today, schedule.start_minutes_local);
    let win_end = clock.local_minutes_to_epoch_ms(today, schedule.end_minutes_local);

    if now_wall_ms < win_start {
        return ScheduleEvaluation {
            status: ScheduleStatus::Waiting,
            local_date,
            in_active_window: false,
            window_start_epoch_ms: Some(win_start),
            window_end_epoch_ms: Some(win_end),
            next_reminder_epoch_ms: None,
            has_following_reminder_after_next: false,
            next_activation_epoch_ms: Some(win_start),
            skipped_today: false,
        };
    }

    if now_wall_ms >= win_end {
        return ScheduleEvaluation {
            status: ScheduleStatus::CompletedToday,
            local_date,
            in_active_window: false,
            window_start_epoch_ms: Some(win_start),
            window_end_epoch_ms: Some(win_end),
            next_reminder_epoch_ms: None,
            has_following_reminder_after_next: false,
            next_activation_epoch_ms: next_activation,
            skipped_today: false,
        };
    }

    if schedule.paused {
        return ScheduleEvaluation {
            status: ScheduleStatus::Paused,
            local_date,
            in_active_window: true,
            window_start_epoch_ms: Some(win_start),
            window_end_epoch_ms: Some(win_end),
            next_reminder_epoch_ms: None,
            has_following_reminder_after_next: false,
            next_activation_epoch_ms: None,
            skipped_today: false,
        };
    }

    let interval_ms = u64::from(schedule.interval_minutes.max(1)).saturating_mul(60_000);
    let elapsed_ms = now_wall_ms.saturating_sub(win_start);
    let next_slot_index = (elapsed_ms / interval_ms).saturating_add(1);
    let next_slot_ms = win_start.saturating_add(next_slot_index.saturating_mul(interval_ms));

    let (next_reminder_epoch_ms, has_following_reminder_after_next) = if next_slot_ms < win_end {
        let following = win_start
            .saturating_add((next_slot_index.saturating_add(1)).saturating_mul(interval_ms));
        (Some(next_slot_ms), following < win_end)
    } else {
        (None, false)
    };

    ScheduleEvaluation {
        status: ScheduleStatus::Active,
        local_date,
        in_active_window: true,
        window_start_epoch_ms: Some(win_start),
        window_end_epoch_ms: Some(win_end),
        next_reminder_epoch_ms,
        has_following_reminder_after_next,
        next_activation_epoch_ms: None,
        skipped_today: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::validate_and_normalize_schedule;
    use chrono::{FixedOffset, NaiveDateTime, Offset};

    fn utc_ms(y: i32, m: u32, d: u32, hh: u32, mm: u32, ss: u32) -> u64 {
        NaiveDate::from_ymd_opt(y, m, d)
            .expect("date")
            .and_hms_opt(hh, mm, ss)
            .expect("hms")
            .and_utc()
            .timestamp_millis() as u64
    }

    /// Deterministic DST test timezone:
    /// - Spring forward on 2026-03-08: 02:00 UTC-5 -> 03:00 UTC-4 (23-hour day; 02:00..03:00 skipped)
    /// - Fall back on 2026-11-01: 02:00 UTC-4 -> 01:00 UTC-5 (25-hour day; 01:00..02:00 occurs twice)
    #[derive(Debug, Clone, Copy)]
    struct MockDstTz;

    #[derive(Debug, Clone, Copy)]
    struct MockOffset(FixedOffset);

    impl Offset for MockOffset {
        fn fix(&self) -> FixedOffset {
            self.0
        }
    }

    impl std::fmt::Display for MockOffset {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            self.0.fmt(f)
        }
    }

    impl TimeZone for MockDstTz {
        type Offset = MockOffset;

        fn from_offset(offset: &Self::Offset) -> Self {
            let _ = offset;
            MockDstTz
        }

        fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<Self::Offset> {
            let spring = NaiveDate::from_ymd_opt(2026, 3, 8).expect("spring");
            let fall = NaiveDate::from_ymd_opt(2026, 11, 1).expect("fall");
            let offset_hours = if *local < spring || *local >= fall {
                -5
            } else {
                -4
            };
            LocalResult::Single(MockOffset(
                FixedOffset::east_opt(offset_hours * 3600).expect("offset"),
            ))
        }

        fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<Self::Offset> {
            let spring_gap_start = NaiveDate::from_ymd_opt(2026, 3, 8)
                .expect("d")
                .and_hms_opt(2, 0, 0)
                .expect("t");
            let spring_gap_end = NaiveDate::from_ymd_opt(2026, 3, 8)
                .expect("d")
                .and_hms_opt(3, 0, 0)
                .expect("t");
            let fall_ambig_start = NaiveDate::from_ymd_opt(2026, 11, 1)
                .expect("d")
                .and_hms_opt(1, 0, 0)
                .expect("t");
            let fall_ambig_end = NaiveDate::from_ymd_opt(2026, 11, 1)
                .expect("d")
                .and_hms_opt(2, 0, 0)
                .expect("t");
            let edt = MockOffset(FixedOffset::east_opt(-4 * 3600).expect("edt"));
            let est = MockOffset(FixedOffset::east_opt(-5 * 3600).expect("est"));

            if *local >= spring_gap_start && *local < spring_gap_end {
                LocalResult::None
            } else if *local >= fall_ambig_start && *local < fall_ambig_end {
                LocalResult::Ambiguous(edt, est)
            } else if *local < spring_gap_start || *local >= fall_ambig_end {
                LocalResult::Single(est)
            } else {
                LocalResult::Single(edt)
            }
        }

        fn offset_from_utc_date(&self, utc: &chrono::NaiveDate) -> Self::Offset {
            let _ = utc;
            MockOffset(FixedOffset::east_opt(-5 * 3600).expect("est"))
        }

        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> Self::Offset {
            let spring_utc = NaiveDate::from_ymd_opt(2026, 3, 8)
                .expect("d")
                .and_hms_opt(7, 0, 0) // 02:00 EST == 07:00 UTC
                .expect("t");
            let fall_utc = NaiveDate::from_ymd_opt(2026, 11, 1)
                .expect("d")
                .and_hms_opt(6, 0, 0) // 01:00 EST (second 1 AM) == 06:00 UTC
                .expect("t");
            if *utc >= spring_utc && *utc < fall_utc {
                MockOffset(FixedOffset::east_opt(-4 * 3600).expect("edt"))
            } else {
                MockOffset(FixedOffset::east_opt(-5 * 3600).expect("est"))
            }
        }
    }

    #[test]
    fn rejects_invalid_schedule_configurations() {
        let valid = DailySchedule::default();
        assert!(validate_and_normalize_schedule(valid.clone()).is_ok());

        let mut bad_end = valid.clone();
        bad_end.start_minutes_local = 900;
        bad_end.end_minutes_local = 600;
        assert!(validate_and_normalize_schedule(bad_end).is_err());

        let mut equal_bounds = valid.clone();
        equal_bounds.start_minutes_local = 600;
        equal_bounds.end_minutes_local = 600;
        assert!(validate_and_normalize_schedule(equal_bounds).is_err());

        let mut zero_interval = valid.clone();
        zero_interval.interval_minutes = 0;
        assert!(validate_and_normalize_schedule(zero_interval).is_err());

        let mut huge_interval = valid.clone();
        huge_interval.interval_minutes = 721;
        assert!(validate_and_normalize_schedule(huge_interval).is_err());

        let mut empty_days = valid.clone();
        empty_days.days_of_week = vec![];
        assert!(validate_and_normalize_schedule(empty_days).is_err());

        let mut bad_date = valid;
        bad_date.skipped_date = Some("not-a-date".to_string());
        assert!(validate_and_normalize_schedule(bad_date).is_err());
    }

    #[test]
    fn handles_dst_spring_forward_and_fall_back_without_duplicate_or_missing_slots() {
        let clock = TzScheduleClock(MockDstTz);
        let schedule = DailySchedule {
            enabled: true,
            start_minutes_local: 60, // 01:00
            end_minutes_local: 240,  // 04:00
            interval_minutes: 30,
            days_of_week: vec![ScheduleWeekday::Sun],
            skipped_date: None,
            paused: false,
        };

        // Spring forward (2026-03-08): 01:00 EST (06:00Z) to 04:00 EDT (08:00Z) = only 2 real hours
        let spring_start = utc_ms(2026, 3, 8, 6, 0, 0);
        let eval_spring = evaluate_schedule(&schedule, &clock, spring_start);
        assert_eq!(eval_spring.status, ScheduleStatus::Active);
        assert_eq!(
            eval_spring.window_end_epoch_ms,
            Some(utc_ms(2026, 3, 8, 8, 0, 0))
        );
        // Slots: 06:30Z, 07:00Z (03:00 EDT), 07:30Z -> next slot after 07:30Z would be 08:00Z (end), so no more after 07:30Z
        let eval_after_last_spring =
            evaluate_schedule(&schedule, &clock, utc_ms(2026, 3, 8, 7, 30, 0));
        assert_eq!(eval_after_last_spring.next_reminder_epoch_ms, None);

        // If schedule starts inside spring-forward gap (02:30 -> resolves cleanly to 03:00 EDT without panic)
        let gap_schedule = DailySchedule {
            start_minutes_local: 150, // 02:30 (skipped)
            end_minutes_local: 240,   // 04:00
            ..schedule.clone()
        };
        let gap_eval = evaluate_schedule(&gap_schedule, &clock, utc_ms(2026, 3, 8, 8, 0, 0));
        assert_eq!(gap_eval.status, ScheduleStatus::CompletedToday);

        // Fall back (2026-11-01): 01:00 EDT (05:00Z) to 04:00 EST (09:00Z) = 4 real hours!
        // Repeated local 01:30 occurs at 05:30Z AND 06:30Z, strictly monotonic in epoch ms without duplicates.
        let fall_first_1am = utc_ms(2026, 11, 1, 5, 0, 0);
        let eval_fall_start = evaluate_schedule(&schedule, &clock, fall_first_1am);
        assert_eq!(eval_fall_start.status, ScheduleStatus::Active);
        assert_eq!(
            eval_fall_start.window_end_epoch_ms,
            Some(utc_ms(2026, 11, 1, 9, 0, 0))
        );
        assert_eq!(
            eval_fall_start.next_reminder_epoch_ms,
            Some(fall_first_1am + 30 * 60_000)
        );
        // At 06:30Z (the second 01:30 AM local), next slot strictly advances to 07:00Z (never repeats 01:30!)
        let eval_second_0130 = evaluate_schedule(&schedule, &clock, utc_ms(2026, 11, 1, 6, 30, 0));
        assert_eq!(
            eval_second_0130.next_reminder_epoch_ms,
            Some(utc_ms(2026, 11, 1, 7, 0, 0))
        );
    }

    #[test]
    fn handles_short_window_when_interval_exceeds_window_duration() {
        let clock = TzScheduleClock(FixedOffset::east_opt(0).expect("utc"));
        let schedule = DailySchedule {
            enabled: true,
            start_minutes_local: 10 * 60,    // 10:00
            end_minutes_local: 10 * 60 + 10, // 10:10 (10m window)
            interval_minutes: 15,            // 15m interval > 10m window
            days_of_week: vec![ScheduleWeekday::Wed],
            skipped_date: None,
            paused: false,
        };
        let eval = evaluate_schedule(&schedule, &clock, utc_ms(2026, 12, 16, 10, 2, 0));
        assert_eq!(eval.status, ScheduleStatus::Active);
        assert!(eval.in_active_window);
        assert_eq!(eval.next_reminder_epoch_ms, None);
        assert!(!eval.has_following_reminder_after_next);
    }
}
