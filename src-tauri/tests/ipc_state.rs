use tempfile::tempdir;
use timey_lib::models::{PersistedAppData, TimerSnapshot, TimerStatus};
use timey_lib::{configure_invoke_handler, init_managed_state};

fn invoke_cmd<T: serde::de::DeserializeOwned>(
    webview: &tauri::WebviewWindow<tauri::test::MockRuntime>,
    cmd: &str,
) -> T {
    let url_str = if cfg!(any(windows, target_os = "android")) {
        "http://tauri.localhost"
    } else {
        "tauri://localhost"
    };
    tauri::test::get_ipc_response(
        webview,
        tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: url_str.parse().expect("valid test url"),
            body: tauri::ipc::InvokeBody::default(),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.to_string(),
        },
    )
    .unwrap_or_else(|e| panic!("command '{}' failed: {:?}", cmd, e))
    .deserialize()
    .unwrap_or_else(|e| panic!("deserialize '{}' failed: {:?}", cmd, e))
}

fn build_mock_app(dir: &std::path::Path) -> tauri::App<tauri::test::MockRuntime> {
    let app = configure_invoke_handler(tauri::test::mock_builder())
        .build(tauri::generate_context!())
        .expect("mock build");
    init_managed_state(&app, dir.to_path_buf()).expect("init managed state");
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
    let app = build_mock_app(dir.path());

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
}
