use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};
use tempfile::tempdir;
use timey_lib::models::{DailySchedule, PersistedAppData, TimerSnapshot, TimerStatus};
use timey_lib::{configure_invoke_handler, init_managed_state, init_managed_state_with_clock};

fn invoke_cmd<T: serde::de::DeserializeOwned>(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
) -> T {
    invoke_cmd_with_args(webview, cmd, serde_json::json!({}))
}

fn try_invoke_cmd_with_args<T: serde::de::DeserializeOwned>(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    args: serde_json::Value,
) -> Result<T, String> {
    let url_str = if cfg!(any(windows, target_os = "android")) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    let response = tauri::test::get_ipc_response(
        webview,
        tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url_str.parse().expect("valid test url"),
            body: tauri::ipc::InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_string(),
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    response.deserialize().map_err(|e| format!("{e:?}"))
}

fn invoke_cmd_with_args<T: serde::de::DeserializeOwned>(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
    args: serde_json::Value,
) -> T {
    try_invoke_cmd_with_args(webview, cmd, args)
        .unwrap_or_else(|e| panic!("command '{}' failed: {}", cmd, e))
}

fn utc_epoch_ms(y: i32, m: u32, d: u32, hh: u32, mm: u32, ss: u32) -> u64 {
    chrono::NaiveDate::from_ymd_opt(y, m, d)
        .expect("date")
        .and_hms_opt(hh, mm, ss)
        .expect("hms")
        .and_utc()
        .timestamp_millis() as u64
}

fn create_mock_app() -> tauri::App<tauri::test::MockRuntime> {
    configure_invoke_handler(tauri::test::mock_builder())
        .build(tauri::generate_context!())
        .expect("mock build")
}

fn build_mock_app(dir: &std::path::Path) -> tauri::App<tauri::test::MockRuntime> {
    let app = create_mock_app();
    init_managed_state(&app, dir.to_path_buf()).expect("init managed state");
    app
}

fn build_mock_app_with_utc_clock(
    dir: &std::path::Path,
    wall_ms: Arc<AtomicU64>,
) -> tauri::App<tauri::test::MockRuntime> {
    let app = create_mock_app();
    let schedule_clock = Arc::new(timey_lib::schedule::TzScheduleClock(
        chrono::FixedOffset::east_opt(0).expect("utc offset"),
    ));
    let wall_fn: timey_lib::timer::WallClockFn = Arc::new(move || wall_ms.load(Ordering::Acquire));
    init_managed_state_with_clock(&app, dir.to_path_buf(), schedule_clock, wall_fn)
        .expect("init managed state with deterministic clock");
    app
}

#[test]
fn managed_state_is_available_to_all_timer_commands_upon_window_creation() {
    let dir = tempdir().expect("tempdir");
    let app = build_mock_app(dir.path());

    let webview = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .build()
        .expect("build mock webview");

    let initial: TimerSnapshot = invoke_cmd(&webview, "get_timer_state");
    assert_eq!(initial.status, TimerStatus::Idle);

    let app_data: PersistedAppData = invoke_cmd(&webview, "get_app_data");
    assert_eq!(app_data.active_profile_id, initial.active_profile_id);

    let started: TimerSnapshot = invoke_cmd(&webview, "timer_start");
    assert_eq!(started.status, TimerStatus::Running);

    let paused: TimerSnapshot = invoke_cmd(&webview, "timer_pause");
    assert_eq!(paused.status, TimerStatus::Paused);

    let resumed: TimerSnapshot = invoke_cmd(&webview, "timer_resume");
    assert_eq!(resumed.status, TimerStatus::Running);

    let skipped: TimerSnapshot = invoke_cmd(&webview, "timer_skip");
    assert_eq!(skipped.status, TimerStatus::Running);
    assert_eq!(skipped.cycle_count, 1);

    let restarted: TimerSnapshot = invoke_cmd(&webview, "timer_restart");
    assert_eq!(restarted.status, TimerStatus::Running);

    let stopped: TimerSnapshot = invoke_cmd(&webview, "timer_stop");
    assert_eq!(stopped.status, TimerStatus::Stopped);

    let reset: TimerSnapshot = invoke_cmd(&webview, "timer_reset");
    assert_eq!(reset.status, TimerStatus::Idle);
    assert_eq!(reset.cycle_count, 0);
}

#[test]
fn hidden_floating_window_receives_fresh_state_when_shown() {
    use std::sync::{Arc, Mutex};
    use tauri::{Listener, Manager};

    let dir = tempdir().expect("tempdir");
    // Pin clock deterministically to Wednesday 2026-12-16 10:05:00 UTC (independent of host clock/timezone)
    let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
    let clock_ms = Arc::new(AtomicU64::new(wed_1005));
    let app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));

    let main_win = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .visible(true)
        .build()
        .expect("build main mock webview");
    let floating_win =
        tauri::WebviewWindowBuilder::new(&app, "floating", tauri::WebviewUrl::default())
            .visible(false)
            .build()
            .expect("build hidden floating mock webview");

    let floating_events: Arc<Mutex<Vec<TimerSnapshot>>> = Arc::new(Mutex::new(Vec::new()));
    let captured = Arc::clone(&floating_events);
    floating_win.listen("timer:state", move |event| {
        if let Ok(snap) = serde_json::from_str::<TimerSnapshot>(event.payload()) {
            captured.lock().expect("lock").push(snap);
        }
    });

    // Start timer while floating window is hidden; hidden floating window receives 0 tick events
    let _: TimerSnapshot = invoke_cmd(&main_win, "timer_start");
    assert_eq!(
        floating_events.lock().expect("lock").len(),
        0,
        "hidden floating window should not receive timer:state updates"
    );

    // Show floating window -> receives fresh running snapshot directly
    let visible: bool = invoke_cmd(&main_win, "toggle_floating_window");
    assert!(visible);
    let received = floating_events.lock().expect("lock");
    assert!(
        !received.is_empty(),
        "newly shown floating window should receive fresh timer:state"
    );
    assert_eq!(received.last().expect("last").status, TimerStatus::Running);
    drop(received);

    // Record dragged position cleanly via AppState and verify persistence
    let state = app.state::<timey_lib::state::AppState>();
    state.record_floating_position(320, 180);
    let data = state.get_app_data();
    assert_eq!(
        data.settings.floating_position.map(|p| (p.x, p.y)),
        Some((320, 180))
    );

    // Daily schedule IPC commands work cleanly over managed AppState without duplicate emissions
    let schedule_events: Arc<Mutex<Vec<timey_lib::models::DailyScheduleState>>> =
        Arc::new(Mutex::new(Vec::new()));
    let sched_captured = Arc::clone(&schedule_events);
    main_win.listen("schedule:state", move |event| {
        if let Ok(s) =
            serde_json::from_str::<timey_lib::models::DailyScheduleState>(event.payload())
        {
            sched_captured.lock().expect("lock").push(s);
        }
    });

    let initial_sched: timey_lib::models::DailyScheduleState =
        invoke_cmd(&main_win, "get_schedule_state");
    assert!(!initial_sched.schedule.enabled);
    assert_eq!(
        initial_sched.runtime.status,
        timey_lib::models::ScheduleStatus::Disabled
    );

    // Reject invalid schedule over IPC (end <= start)
    let mut bad_schedule = initial_sched.schedule.clone();
    bad_schedule.enabled = true;
    bad_schedule.start_minutes_local = 1000;
    bad_schedule.end_minutes_local = 600;
    let invalid_res: Result<timey_lib::models::DailyScheduleState, String> =
        try_invoke_cmd_with_args(
            &main_win,
            "update_daily_schedule",
            serde_json::json!({ "schedule": bad_schedule }),
        );
    assert!(invalid_res.is_err());

    // Reset timer to idle, enable an all-day all-weekday active schedule, and verify single emission
    let _: TimerSnapshot = invoke_cmd(&main_win, "timer_reset");
    schedule_events.lock().expect("lock").clear();

    let all_days_active = timey_lib::models::DailySchedule {
        enabled: true,
        start_minutes_local: 0,
        end_minutes_local: 23 * 60 + 59,
        interval_minutes: 15,
        days_of_week: vec![
            timey_lib::models::ScheduleWeekday::Mon,
            timey_lib::models::ScheduleWeekday::Tue,
            timey_lib::models::ScheduleWeekday::Wed,
            timey_lib::models::ScheduleWeekday::Thu,
            timey_lib::models::ScheduleWeekday::Fri,
            timey_lib::models::ScheduleWeekday::Sat,
            timey_lib::models::ScheduleWeekday::Sun,
        ],
        skipped_date: None,
        paused: false,
    };
    let updated_sched: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "update_daily_schedule",
        serde_json::json!({ "schedule": all_days_active }),
    );
    assert!(updated_sched.schedule.enabled);
    assert_eq!(
        schedule_events.lock().expect("lock").len(),
        1,
        "single schedule mutation should emit schedule:state once to visible main window"
    );

    // Pause and resume over real IPC
    let paused_sched: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "set_daily_schedule_paused",
        serde_json::json!({ "paused": true }),
    );
    assert_eq!(
        paused_sched.runtime.status,
        timey_lib::models::ScheduleStatus::Paused
    );
    let resumed_sched: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "set_daily_schedule_paused",
        serde_json::json!({ "paused": false }),
    );
    assert_eq!(
        resumed_sched.runtime.status,
        timey_lib::models::ScheduleStatus::Active
    );

    // Unconfirmed quick duration is blocked while active; confirmed atomically switches to Manual Running
    let unconfirmed: timey_lib::models::SwitchProfileResult = invoke_cmd_with_args(
        &main_win,
        "apply_quick_duration",
        serde_json::json!({ "intervalSeconds": 2700, "force": false }),
    );
    assert!(!unconfirmed.switched);
    assert!(unconfirmed.requires_confirmation);

    let confirmed: timey_lib::models::SwitchProfileResult = invoke_cmd_with_args(
        &main_win,
        "apply_quick_duration",
        serde_json::json!({ "intervalSeconds": 2700, "force": true }),
    );
    assert!(confirmed.switched);
    assert_eq!(confirmed.timer.status, TimerStatus::Running);
    assert_eq!(confirmed.timer.interval_duration_ms, 2_700_000);
    assert_eq!(
        confirmed.timer.session_source,
        timey_lib::models::SessionSource::Manual
    );
    assert!(confirmed.app_data.daily_schedule.enabled);

    // Skip today & disable over real IPC
    let skipped_sched: timey_lib::models::DailyScheduleState =
        invoke_cmd(&main_win, "skip_daily_schedule_today");
    assert_eq!(
        skipped_sched.runtime.status,
        timey_lib::models::ScheduleStatus::SkippedToday
    );
    let disabled_sched: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "set_daily_schedule_enabled",
        serde_json::json!({ "enabled": false }),
    );
    assert!(!disabled_sched.schedule.enabled);
    // Manual timer started earlier remains running cleanly after schedule skip & disable
    let snap_after_disable: TimerSnapshot = invoke_cmd(&main_win, "get_timer_state");
    assert_eq!(snap_after_disable.status, TimerStatus::Running);

    // Verify restore_previous_session_if_enabled keeps schedule recovery even when restore_session == false
    let mut restored_data = state.get_app_data();
    restored_data.settings.restore_session = false;
    restored_data.daily_schedule = all_days_active;
    state
        .persistence
        .save_app_data(&restored_data)
        .expect("save data");
    let sched_session = timey_lib::models::PersistedTimerSession {
        status: TimerStatus::Running,
        active_profile_id: "deep-work".to_string(),
        interval_duration_ms: 15 * 60_000,
        remaining_ms: 300_000,
        cycle_count: 1,
        saved_at_epoch_ms: wed_1005,
        session_source: timey_lib::models::SessionSource::Schedule,
        consumed_schedule_slot_ms: None,
        consumed_schedule_occurrence: None,
        consumed_schedule_history: Vec::new(),
        reset_epoch: 0,
    };
    state
        .persistence
        .save_session(&sched_session)
        .expect("save schedule session");
    let _ = state.timer.stop();
    let _: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "update_daily_schedule",
        serde_json::json!({ "schedule": restored_data.daily_schedule }),
    );
    state.restore_previous_session_if_enabled();
    let after_restore = state.get_schedule_state();
    assert_eq!(
        after_restore.runtime.status,
        timey_lib::models::ScheduleStatus::Active
    );
}

#[test]
fn reset_to_defaults_clears_consumed_schedule_history_in_memory_and_on_disk() {
    use tauri::Manager;

    let dir = tempdir().expect("tempdir");
    let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
    let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
    let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
    let clock_ms = Arc::new(AtomicU64::new(wed_1005));

    let app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
    let main_win = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .visible(true)
        .build()
        .expect("build main mock webview");

    // 1. Enable the default daily schedule (10:00..15:00, every 15m, Mon..Fri)
    let default_enabled = DailySchedule {
        enabled: true,
        ..DailySchedule::default()
    };
    let active_sched: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "update_daily_schedule",
        serde_json::json!({ "schedule": default_enabled }),
    );
    assert_eq!(active_sched.runtime.next_reminder_epoch_ms, Some(wed_1015));

    // 2. Consume the 10:15 reminder (advancing next reminder to 10:30)
    let skipped: TimerSnapshot = invoke_cmd(&main_win, "timer_skip");
    assert_eq!(skipped.next_reminder_epoch_ms, Some(wed_1030));

    let state = app.state::<timey_lib::state::AppState>();
    assert_eq!(
        state
            .timer
            .current_session()
            .consumed_schedule_history
            .len(),
        1
    );
    assert_eq!(
        state
            .persistence
            .load_session()
            .expect("session saved on skip")
            .consumed_schedule_history
            .len(),
        1
    );

    // 3. Call reset_to_defaults -> 4. memory empty -> 5. disk session cleared
    let reset_data: PersistedAppData = invoke_cmd(&main_win, "reset_to_defaults");
    assert!(!reset_data.daily_schedule.enabled);
    assert!(state
        .timer
        .current_session()
        .consumed_schedule_history
        .is_empty());
    assert!(state.persistence.load_session().is_none());

    // 6. Re-enable the default schedule in the same running app -> 7. 10:15 is NOT inherited
    let re_enabled: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "set_daily_schedule_enabled",
        serde_json::json!({ "enabled": true }),
    );
    assert_eq!(re_enabled.runtime.next_reminder_epoch_ms, Some(wed_1015));
    assert!(state
        .timer
        .current_session()
        .consumed_schedule_history
        .is_empty());

    // 8. Restart the app and verify the cleared state remains cleared
    state.save_current_state_on_exit();
    drop(main_win);
    drop(app);

    let restarted_app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
    let restarted_win =
        tauri::WebviewWindowBuilder::new(&restarted_app, "main", tauri::WebviewUrl::default())
            .visible(true)
            .build()
            .expect("build restarted main webview");
    let restarted_sched: timey_lib::models::DailyScheduleState =
        invoke_cmd(&restarted_win, "get_schedule_state");
    assert_eq!(
        restarted_sched.runtime.next_reminder_epoch_ms,
        Some(wed_1015)
    );
    assert!(restarted_app
        .state::<timey_lib::state::AppState>()
        .timer
        .current_session()
        .consumed_schedule_history
        .is_empty());
}

#[test]
fn delayed_stale_persist_session_effect_cannot_restore_history_after_reset() {
    use std::sync::Barrier;
    use tauri::Manager;

    let dir = tempdir().expect("tempdir");
    let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
    let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
    let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
    let clock_ms = Arc::new(AtomicU64::new(wed_1005));

    let app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
    let main_win = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .visible(true)
        .build()
        .expect("build main mock webview");

    // 1. Enable default schedule and consume 10:15 so consumed history is populated.
    let default_enabled = DailySchedule {
        enabled: true,
        ..DailySchedule::default()
    };
    let _: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "update_daily_schedule",
        serde_json::json!({ "schedule": default_enabled }),
    );
    let skipped: TimerSnapshot = invoke_cmd(&main_win, "timer_skip");
    assert_eq!(skipped.next_reminder_epoch_ms, Some(wed_1030));

    // 2. Capture pre-reset PersistSession + DailyScheduleSynced payloads and pause before persistence.
    let (stale_session, stale_epoch) = {
        let state = app.state::<timey_lib::state::AppState>();
        state.timer.current_session_with_epoch()
    };
    assert_eq!(stale_epoch, 0);
    assert_eq!(stale_session.consumed_schedule_history.len(), 1);
    let stale_synced_schedule = DailySchedule {
        enabled: true,
        paused: true,
        ..DailySchedule::default()
    };

    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let entered_worker = Arc::clone(&entered);
    let release_worker = Arc::clone(&release);
    let app_for_worker = app.handle().clone();

    let delayed_worker = std::thread::spawn(move || {
        entered_worker.wait();
        release_worker.wait();
        let state = app_for_worker.state::<timey_lib::state::AppState>();
        let session_res = state.persist_session_if_current(&stale_session, stale_epoch);
        let schedule_res = state.sync_daily_schedule_if_current(
            &app_for_worker,
            stale_synced_schedule,
            stale_epoch,
        );
        (session_res, schedule_res)
    });

    // Wait until the delayed persistence worker is poised right before writing.
    entered.wait();

    // 3. Run full reset_to_defaults while the stale worker is paused.
    let reset_data: PersistedAppData = invoke_cmd(&main_win, "reset_to_defaults");
    assert!(!reset_data.daily_schedule.enabled);

    // 4. Resume the delayed stale effects and assert both are rejected cleanly.
    release.wait();
    let (session_write_res, schedule_write_res) = delayed_worker.join().expect("worker join");
    assert!(
        !session_write_res.expect("stale persist_session call ok"),
        "stale PersistSession must be rejected after reset"
    );
    assert!(
        !schedule_write_res.expect("stale sync_daily_schedule call ok"),
        "stale DailyScheduleSynced must be rejected after reset"
    );

    // 5. Assert session.json remains deleted and in-memory state stays clean.
    {
        let state = app.state::<timey_lib::state::AppState>();
        assert!(state.persistence.load_session().is_none());
        assert!(state
            .timer
            .current_session()
            .consumed_schedule_history
            .is_empty());
        assert!(!state.get_app_data().daily_schedule.enabled);
    }

    // 6. Restart from the same directory and confirm old consumed history is NOT restored.
    drop(main_win);
    drop(app);

    let restarted_app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
    let restarted_win =
        tauri::WebviewWindowBuilder::new(&restarted_app, "main", tauri::WebviewUrl::default())
            .visible(true)
            .build()
            .expect("build restarted main webview");
    assert!(restarted_app
        .state::<timey_lib::state::AppState>()
        .timer
        .current_session()
        .consumed_schedule_history
        .is_empty());
    let re_enabled: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &restarted_win,
        "set_daily_schedule_enabled",
        serde_json::json!({ "enabled": true }),
    );
    assert_eq!(re_enabled.runtime.next_reminder_epoch_ms, Some(wed_1015));
}

#[test]
fn concurrent_scheduler_tick_at_reminder_boundary_during_reset_stays_clean() {
    use std::sync::Barrier;
    use tauri::Manager;

    for iter in 0..25 {
        let dir = tempdir().expect("tempdir");
        let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
        let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
        let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
        let clock_ms = Arc::new(AtomicU64::new(wed_1005));

        let app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
        let main_win = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
            .visible(true)
            .build()
            .expect("build main mock webview");

        let default_enabled = DailySchedule {
            enabled: true,
            ..DailySchedule::default()
        };
        let _: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
            &main_win,
            "update_daily_schedule",
            serde_json::json!({ "schedule": default_enabled }),
        );
        let skipped: TimerSnapshot = invoke_cmd(&main_win, "timer_skip");
        assert_eq!(skipped.next_reminder_epoch_ms, Some(wed_1030));

        // Move clock onto the 10:30 boundary so a tick concurrently reconciles/fires a reminder.
        clock_ms.store(wed_1030, Ordering::Release);

        let barrier = Arc::new(Barrier::new(2));
        let barrier_tick = Arc::clone(&barrier);
        let app_tick = app.handle().clone();
        let tick_handle = std::thread::spawn(move || {
            let state = app_tick.state::<timey_lib::state::AppState>();
            barrier_tick.wait();
            state.timer.process_tick();
        });

        barrier.wait();
        let reset_data: PersistedAppData = invoke_cmd(&main_win, "reset_to_defaults");
        tick_handle.join().expect("tick thread join");

        assert!(!reset_data.daily_schedule.enabled, "iter {iter}");
        let state = app.state::<timey_lib::state::AppState>();
        assert!(
            state
                .timer
                .current_session()
                .consumed_schedule_history
                .is_empty(),
            "iter {iter}: consumed history survived concurrent reset"
        );
        assert!(
            state.persistence.load_session().is_none(),
            "iter {iter}: session.json reappeared after concurrent reset"
        );

        // Also check clean persistence across restart on boundary iterations.
        if iter == 0 || iter == 24 {
            clock_ms.store(wed_1005, Ordering::Release);
            drop(main_win);
            drop(app);
            let restarted_app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
            let restarted_win = tauri::WebviewWindowBuilder::new(
                &restarted_app,
                "main",
                tauri::WebviewUrl::default(),
            )
            .visible(true)
            .build()
            .expect("build restarted main webview");
            let re_enabled: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
                &restarted_win,
                "set_daily_schedule_enabled",
                serde_json::json!({ "enabled": true }),
            );
            assert_eq!(re_enabled.runtime.next_reminder_epoch_ms, Some(wed_1015));
        }
    }
}

#[test]
fn normal_session_persistence_and_same_config_edits_behave_correctly() {
    use tauri::Manager;

    let dir = tempdir().expect("tempdir");
    let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
    let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
    let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
    let clock_ms = Arc::new(AtomicU64::new(wed_1005));

    let app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
    let main_win = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .visible(true)
        .build()
        .expect("build main mock webview");

    // Test C: normal persistence writes valid sessions before and after reset.
    let default_enabled = DailySchedule {
        enabled: true,
        ..DailySchedule::default()
    };
    let _: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "update_daily_schedule",
        serde_json::json!({ "schedule": default_enabled }),
    );
    let _: TimerSnapshot = invoke_cmd(&main_win, "timer_skip");
    {
        let state = app.state::<timey_lib::state::AppState>();
        let loaded = state
            .persistence
            .load_session()
            .expect("session persisted on skip");
        assert_eq!(loaded.consumed_schedule_history.len(), 1);
    }

    let _: PersistedAppData = invoke_cmd(&main_win, "reset_to_defaults");
    assert!(app
        .state::<timey_lib::state::AppState>()
        .persistence
        .load_session()
        .is_none());

    // Re-enable post-reset and skip 10:15 again -> new reset_epoch must persist normally.
    let re_enabled: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "set_daily_schedule_enabled",
        serde_json::json!({ "enabled": true }),
    );
    assert_eq!(re_enabled.runtime.next_reminder_epoch_ms, Some(wed_1015));
    let after_re_skip: TimerSnapshot = invoke_cmd(&main_win, "timer_skip");
    assert_eq!(after_re_skip.next_reminder_epoch_ms, Some(wed_1030));
    {
        let state = app.state::<timey_lib::state::AppState>();
        let loaded = state
            .persistence
            .load_session()
            .expect("post-reset session persisted cleanly");
        assert_eq!(loaded.consumed_schedule_history.len(), 1);
        assert_eq!(
            loaded.consumed_schedule_history[0].consumed_through_slot_ms,
            wed_1015
        );
    }

    // Test D: same-configuration schedule edit (updating days_of_week while keeping start/end/interval) preserves history.
    let same_config_edit = DailySchedule {
        enabled: true,
        days_of_week: vec![timey_lib::models::ScheduleWeekday::Wed],
        ..DailySchedule::default()
    };
    let edited_state: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "update_daily_schedule",
        serde_json::json!({ "schedule": same_config_edit }),
    );
    assert_eq!(edited_state.runtime.next_reminder_epoch_ms, Some(wed_1030));
    assert_eq!(
        app.state::<timey_lib::state::AppState>()
            .timer
            .current_session()
            .consumed_schedule_history
            .len(),
        1
    );
}

#[derive(Debug)]
struct InjectablePersistenceFaults {
    fail_save_app_data: std::sync::atomic::AtomicBool,
    fail_clear_session: std::sync::atomic::AtomicBool,
}

impl timey_lib::persistence::PersistenceFaultHook for InjectablePersistenceFaults {
    fn before_save_app_data(&self) -> timey_lib::error::AppResult<()> {
        if self.fail_save_app_data.load(Ordering::Acquire) {
            return Err(timey_lib::error::AppError::Persistence(
                "injected save_app_data failure".into(),
            ));
        }
        Ok(())
    }

    fn before_clear_session(&self) -> timey_lib::error::AppResult<()> {
        if self.fail_clear_session.load(Ordering::Acquire) {
            return Err(timey_lib::error::AppError::Persistence(
                "injected clear_session failure".into(),
            ));
        }
        Ok(())
    }
}

fn build_mock_app_with_persistence_and_utc_clock(
    persistence: timey_lib::persistence::PersistenceStore,
    wall_ms: Arc<AtomicU64>,
) -> tauri::App<tauri::test::MockRuntime> {
    let app = create_mock_app();
    let schedule_clock = Arc::new(timey_lib::schedule::TzScheduleClock(
        chrono::FixedOffset::east_opt(0).expect("utc offset"),
    ));
    let wall_fn: timey_lib::timer::WallClockFn = Arc::new(move || wall_ms.load(Ordering::Acquire));
    timey_lib::init_managed_state_with_persistence_and_clock(
        &app,
        persistence,
        schedule_clock,
        wall_fn,
    )
    .expect("init managed state with injectable persistence and clock");
    app
}

#[test]
fn crash_safe_reset_epoch_legacy_restore_clear_failure_and_save_failure() {
    use std::sync::atomic::AtomicBool;
    use tauri::{Listener, Manager};

    let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
    let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
    let wed_1030 = utc_epoch_ms(2026, 12, 16, 10, 30, 0);
    let clock_ms = Arc::new(AtomicU64::new(wed_1005));

    // A. Legacy app_data.json and session.json without epoch fields default to 0 and restore normally.
    {
        let dir = tempdir().expect("tempdir legacy");
        let mut legacy_app = PersistedAppData {
            active_profile_id: "movement".to_string(),
            ..PersistedAppData::default()
        };
        legacy_app.settings.onboarding_completed = true;
        let mut legacy_app_val = serde_json::to_value(&legacy_app).expect("serialize legacy app");
        legacy_app_val
            .as_object_mut()
            .expect("app obj")
            .remove("sessionResetEpoch");
        let legacy_session_json = format!(
            r#"{{
                "status": "paused",
                "activeProfileId": "movement",
                "intervalDurationMs": 2700000,
                "remainingMs": 450000,
                "cycleCount": 4,
                "savedAtEpochMs": {wed_1005},
                "sessionSource": "manual",
                "consumedScheduleHistory": [{{
                    "occurrence": {{
                        "localDate": "2026-12-16",
                        "startMinutesLocal": 600,
                        "endMinutesLocal": 900,
                        "intervalMinutes": 15,
                        "windowEndEpochMs": null
                    }},
                    "consumedThroughSlotMs": {wed_1015},
                    "updatedAtEpochMs": {wed_1005}
                }}]
            }}"#
        );
        std::fs::write(
            dir.path().join("app_data.json"),
            serde_json::to_string_pretty(&legacy_app_val).expect("legacy json"),
        )
        .expect("write legacy app_data");
        std::fs::write(dir.path().join("session.json"), legacy_session_json)
            .expect("write legacy session");

        let app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
        let state = app.state::<timey_lib::state::AppState>();
        let snap = state.timer.snapshot();
        assert_eq!(snap.status, TimerStatus::Paused);
        assert_eq!(snap.active_profile_id, "movement");
        assert_eq!(snap.cycle_count, 4);
        assert_eq!(
            state
                .timer
                .current_session()
                .consumed_schedule_history
                .len(),
            1
        );
        assert_eq!(state.get_app_data().session_reset_epoch, 0);
        assert_eq!(state.timer.current_session().reset_epoch, 0);
    }

    // B + C + D + E + F: Reset epoch durability under save failure, clear failure + crash, and post-reset restart.
    let dir = tempdir().expect("tempdir durable");
    let faults = Arc::new(InjectablePersistenceFaults {
        fail_save_app_data: AtomicBool::new(false),
        fail_clear_session: AtomicBool::new(false),
    });
    let persistence = timey_lib::persistence::PersistenceStore::new(dir.path().to_path_buf())
        .expect("store")
        .with_fault_hook(faults.clone());
    let app = build_mock_app_with_persistence_and_utc_clock(persistence, Arc::clone(&clock_ms));
    let main_win = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .visible(true)
        .build()
        .expect("build main mock webview");

    // Configure non-default profile + enable daily schedule + skip 10:15 + run manual session.
    let _: timey_lib::models::SwitchProfileResult = invoke_cmd_with_args(
        &main_win,
        "switch_profile",
        serde_json::json!({ "profileId": "movement", "force": true }),
    );
    let default_enabled = DailySchedule {
        enabled: true,
        ..DailySchedule::default()
    };
    let _: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &main_win,
        "update_daily_schedule",
        serde_json::json!({ "schedule": default_enabled }),
    );
    let skipped: TimerSnapshot = invoke_cmd(&main_win, "timer_skip");
    assert_eq!(skipped.next_reminder_epoch_ms, Some(wed_1030));

    // Switch to manual paused session with active cycle count & consumed history on disk (epoch 0).
    let _: timey_lib::models::SwitchProfileResult = invoke_cmd_with_args(
        &main_win,
        "apply_quick_duration",
        serde_json::json!({ "intervalSeconds": 300, "force": true }),
    );
    let _: TimerSnapshot = invoke_cmd(&main_win, "timer_pause");
    let (pre_reset_session, pre_reset_epoch) = app
        .state::<timey_lib::state::AppState>()
        .timer
        .current_session_with_epoch();
    assert_eq!(pre_reset_epoch, 0);
    assert_eq!(pre_reset_session.reset_epoch, 0);
    assert_eq!(pre_reset_session.consumed_schedule_history.len(), 1);
    let stale_synced_schedule = DailySchedule {
        enabled: true,
        paused: true,
        ..DailySchedule::default()
    };

    // F. App-data write failure inside reset_to_defaults leaves RAM, TimerCore, epoch, and session.json intact.
    faults.fail_save_app_data.store(true, Ordering::Release);
    let failed_save_res: Result<PersistedAppData, String> =
        try_invoke_cmd_with_args(&main_win, "reset_to_defaults", serde_json::json!({}));
    assert!(
        failed_save_res.is_err(),
        "reset must fail when app_data write fails"
    );
    faults.fail_save_app_data.store(false, Ordering::Release);
    {
        let state = app.state::<timey_lib::state::AppState>();
        assert_eq!(state.get_app_data().session_reset_epoch, 0);
        assert_eq!(state.get_app_data().active_profile_id, "movement");
        assert!(state.get_app_data().daily_schedule.enabled);
        let snap = state.timer.snapshot();
        assert_eq!(snap.status, TimerStatus::Paused);
        assert_eq!(snap.active_profile_id, "movement");
        assert_eq!(
            state
                .persistence
                .load_session()
                .expect("session intact")
                .reset_epoch,
            0
        );
    }

    // C (part 1). Clear-session failure after saving defaults still propagates error,
    // advances durable app_data.session_reset_epoch to 1, runs reset UI/OS sync once, and leaves stale epoch-0 session.json on disk.
    let reset_timer_events: Arc<std::sync::Mutex<Vec<TimerSnapshot>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let reset_timer_capture = Arc::clone(&reset_timer_events);
    let _reset_timer_unlisten = main_win.listen("timer:state", move |event| {
        if let Ok(snap) = serde_json::from_str::<TimerSnapshot>(event.payload()) {
            reset_timer_capture.lock().expect("lock").push(snap);
        }
    });
    let reset_schedule_events: Arc<std::sync::Mutex<Vec<timey_lib::models::DailyScheduleState>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let reset_sched_capture = Arc::clone(&reset_schedule_events);
    let _reset_sched_unlisten = main_win.listen("schedule:state", move |event| {
        if let Ok(s) =
            serde_json::from_str::<timey_lib::models::DailyScheduleState>(event.payload())
        {
            reset_sched_capture.lock().expect("lock").push(s);
        }
    });
    let reset_data_events: Arc<std::sync::Mutex<Vec<PersistedAppData>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let reset_data_capture = Arc::clone(&reset_data_events);
    let _reset_data_unlisten = app.listen("app:data-updated", move |event| {
        if let Ok(d) = serde_json::from_str::<PersistedAppData>(event.payload()) {
            reset_data_capture.lock().expect("lock").push(d);
        }
    });

    faults.fail_clear_session.store(true, Ordering::Release);
    let failed_clear_res: Result<PersistedAppData, String> =
        try_invoke_cmd_with_args(&main_win, "reset_to_defaults", serde_json::json!({}));
    assert!(
        matches!(
            failed_clear_res,
            Err(ref msg) if msg.contains("injected clear_session failure")
        ),
        "reset must propagate original clear_session error: {failed_clear_res:?}"
    );
    {
        app.unlisten(_reset_data_unlisten);
        main_win.unlisten(_reset_timer_unlisten);
        main_win.unlisten(_reset_sched_unlisten);

        let timer_ev = reset_timer_events.lock().expect("lock");
        assert_eq!(
            timer_ev.len(),
            1,
            "expected exactly 1 reset timer:state event"
        );
        assert_eq!(timer_ev[0].status, TimerStatus::Idle);
        assert_eq!(timer_ev[0].active_profile_id, "deep-work");
        assert_eq!(timer_ev[0].cycle_count, 0);

        let sched_ev = reset_schedule_events.lock().expect("lock");
        assert_eq!(
            sched_ev.len(),
            1,
            "expected exactly 1 reset schedule:state event"
        );
        assert!(!sched_ev[0].schedule.enabled);
        assert_eq!(
            sched_ev[0].runtime.status,
            timey_lib::models::ScheduleStatus::Disabled
        );

        let data_ev = reset_data_events.lock().expect("lock");
        assert_eq!(
            data_ev.len(),
            1,
            "expected exactly 1 reset app:data-updated event"
        );
        assert_eq!(data_ev[0].session_reset_epoch, 1);
        assert_eq!(data_ev[0].active_profile_id, "deep-work");
        assert!(!data_ev[0].daily_schedule.enabled);
    }
    {
        let state = app.state::<timey_lib::state::AppState>();
        assert_eq!(state.get_app_data().session_reset_epoch, 1);
        assert_eq!(
            state.persistence.load_app_data().session_reset_epoch,
            1,
            "app_data.json must durably record epoch 1 even if clear_session fails"
        );
        let surviving_session = state
            .persistence
            .load_session()
            .expect("stale session.json still exists on disk");
        assert_eq!(surviving_session.reset_epoch, 0);
        assert_eq!(surviving_session.active_profile_id, "movement");
        assert_eq!(surviving_session.consumed_schedule_history.len(), 1);

        // E. Delayed stale effect at epoch 0 cannot overwrite or adopt epoch 1.
        assert!(!state
            .persist_session_if_current(&pre_reset_session, 0)
            .expect("stale persist check ok"));
        assert!(!state
            .persist_session_if_current(&pre_reset_session, 1)
            .expect("mismatched struct epoch rejected"));
        assert!(!state
            .sync_daily_schedule_if_current(app.handle(), stale_synced_schedule, 0)
            .expect("stale sync check ok"));
    }

    // Simulate immediate crash without calling save_current_state_on_exit().
    drop(main_win);
    drop(app);

    // B + C (part 2). Restart while startup clear_session ALSO keeps failing:
    // stale epoch-0 session must be ignored without altering profile, cycle_count, status, or history,
    // and startup continues safely without panicking.
    let restart1_persistence =
        timey_lib::persistence::PersistenceStore::new(dir.path().to_path_buf())
            .expect("store restart1")
            .with_fault_hook(faults.clone());
    let restart1_app =
        build_mock_app_with_persistence_and_utc_clock(restart1_persistence, Arc::clone(&clock_ms));
    {
        let state = restart1_app.state::<timey_lib::state::AppState>();
        let data = state.get_app_data();
        assert_eq!(data.session_reset_epoch, 1);
        assert_eq!(data.active_profile_id, "deep-work");
        assert!(!data.daily_schedule.enabled);
        let snap = state.timer.snapshot();
        assert_eq!(snap.status, TimerStatus::Idle);
        assert_eq!(snap.active_profile_id, "deep-work");
        assert_eq!(snap.cycle_count, 0);
        assert!(state
            .timer
            .current_session()
            .consumed_schedule_history
            .is_empty());
        assert_eq!(state.timer.current_session().reset_epoch, 1);
    }
    drop(restart1_app);

    // C (part 3). Next restart with clear_session succeeding self-heals by removing stale epoch-0 session.json.
    faults.fail_clear_session.store(false, Ordering::Release);
    let restart2_app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
    let restart2_win =
        tauri::WebviewWindowBuilder::new(&restart2_app, "main", tauri::WebviewUrl::default())
            .visible(true)
            .build()
            .expect("build restart2 main webview");
    {
        let state = restart2_app.state::<timey_lib::state::AppState>();
        assert!(state.persistence.load_session().is_none());
        assert_eq!(state.get_app_data().session_reset_epoch, 1);
        assert_eq!(state.timer.snapshot().status, TimerStatus::Idle);
        assert_eq!(state.timer.snapshot().cycle_count, 0);
        assert!(state
            .timer
            .current_session()
            .consumed_schedule_history
            .is_empty());
    }

    // D. Post-reset activity is stamped with epoch 1 and restores normally across restart.
    let re_enabled: timey_lib::models::DailyScheduleState = invoke_cmd_with_args(
        &restart2_win,
        "set_daily_schedule_enabled",
        serde_json::json!({ "enabled": true }),
    );
    assert_eq!(re_enabled.runtime.next_reminder_epoch_ms, Some(wed_1015));
    let _: TimerSnapshot = invoke_cmd(&restart2_win, "timer_skip");
    let _: timey_lib::models::SwitchProfileResult = invoke_cmd_with_args(
        &restart2_win,
        "apply_quick_duration",
        serde_json::json!({ "intervalSeconds": 300, "force": true }),
    );
    let _: TimerSnapshot = invoke_cmd(&restart2_win, "timer_pause");
    {
        let state = restart2_app.state::<timey_lib::state::AppState>();
        let saved = state
            .persistence
            .load_session()
            .expect("post-reset session saved");
        assert_eq!(saved.reset_epoch, 1);
        assert_eq!(saved.consumed_schedule_history.len(), 1);
    }
    drop(restart2_win);
    drop(restart2_app);

    let restart3_app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
    {
        let state = restart3_app.state::<timey_lib::state::AppState>();
        let snap = state.timer.snapshot();
        assert_eq!(snap.status, TimerStatus::Paused);
        assert_eq!(
            state
                .timer
                .current_session()
                .consumed_schedule_history
                .len(),
            1
        );
        assert_eq!(state.timer.current_session().reset_epoch, 1);
    }
}

#[test]
fn reset_to_defaults_fails_safely_when_epoch_exhausted() {
    use tauri::{Listener, Manager};

    let dir = tempdir().expect("tempdir exhausted");
    let wed_1005 = utc_epoch_ms(2026, 12, 16, 10, 5, 0);
    let wed_1015 = utc_epoch_ms(2026, 12, 16, 10, 15, 0);
    let clock_ms = Arc::new(AtomicU64::new(wed_1005));

    let store =
        timey_lib::persistence::PersistenceStore::new(dir.path().to_path_buf()).expect("store");
    let mut app_data = PersistedAppData {
        active_profile_id: "movement".to_string(),
        daily_schedule: DailySchedule {
            enabled: true,
            ..DailySchedule::default()
        },
        session_reset_epoch: u64::MAX,
        ..PersistedAppData::default()
    };
    app_data.settings.onboarding_completed = true;
    store
        .save_app_data(&app_data)
        .expect("save exhausted app_data");

    let app = build_mock_app_with_utc_clock(dir.path(), Arc::clone(&clock_ms));
    let main_win = tauri::WebviewWindowBuilder::new(&app, "main", tauri::WebviewUrl::default())
        .visible(true)
        .build()
        .expect("build main mock webview");

    // Populate real runtime state + session.json stamped at u64::MAX via commands.
    let skipped: TimerSnapshot = invoke_cmd(&main_win, "timer_skip");
    assert_eq!(skipped.next_reminder_epoch_ms, Some(wed_1015 + 15 * 60_000));
    let _: timey_lib::models::SwitchProfileResult = invoke_cmd_with_args(
        &main_win,
        "apply_quick_duration",
        serde_json::json!({ "intervalSeconds": 2700, "force": true }),
    );
    let paused: TimerSnapshot = invoke_cmd(&main_win, "timer_pause");
    assert_eq!(paused.status, TimerStatus::Paused);

    let session_before_reset = {
        let state = app.state::<timey_lib::state::AppState>();
        assert_eq!(state.get_app_data().session_reset_epoch, u64::MAX);
        let snap = state.timer.snapshot();
        assert_eq!(snap.status, TimerStatus::Paused);
        assert_eq!(snap.active_profile_id, "movement");
        assert_eq!(snap.cycle_count, 1);
        let s = state
            .persistence
            .load_session()
            .expect("session saved before reset");
        assert_eq!(s.reset_epoch, u64::MAX);
        assert_eq!(s.consumed_schedule_history.len(), 1);
        s
    };

    let timer_events: Arc<std::sync::Mutex<Vec<TimerSnapshot>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let timer_capture = Arc::clone(&timer_events);
    let _timer_unlisten = main_win.listen("timer:state", move |event| {
        if let Ok(snap) = serde_json::from_str::<TimerSnapshot>(event.payload()) {
            timer_capture.lock().expect("lock").push(snap);
        }
    });
    let data_events: Arc<std::sync::Mutex<Vec<PersistedAppData>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let data_capture = Arc::clone(&data_events);
    let _data_unlisten = app.listen("app:data-updated", move |event| {
        if let Ok(d) = serde_json::from_str::<PersistedAppData>(event.payload()) {
            data_capture.lock().expect("lock").push(d);
        }
    });

    let err_res: Result<PersistedAppData, String> =
        try_invoke_cmd_with_args(&main_win, "reset_to_defaults", serde_json::json!({}));
    assert!(
        matches!(err_res, Err(ref msg) if msg.contains("exhausted")),
        "reset must fail with epoch exhaustion error: {err_res:?}"
    );

    // No side effects, disk changes, or in-memory state mutations may occur.
    assert!(timer_events.lock().expect("lock").is_empty());
    assert!(data_events.lock().expect("lock").is_empty());

    let state = app.state::<timey_lib::state::AppState>();
    let current_data = state.get_app_data();
    assert_eq!(current_data.session_reset_epoch, u64::MAX);
    assert_eq!(current_data.active_profile_id, "movement");
    assert!(current_data.daily_schedule.enabled);
    assert_eq!(
        state.persistence.load_app_data().session_reset_epoch,
        u64::MAX
    );

    let snap = state.timer.snapshot();
    assert_eq!(snap.status, TimerStatus::Paused);
    assert_eq!(snap.active_profile_id, "movement");
    assert_eq!(snap.cycle_count, 1);
    let mem_session = state.timer.current_session();
    assert_eq!(mem_session.reset_epoch, u64::MAX);
    assert_eq!(mem_session.consumed_schedule_history.len(), 1);
    assert_eq!(state.persistence.load_session(), Some(session_before_reset));
}
