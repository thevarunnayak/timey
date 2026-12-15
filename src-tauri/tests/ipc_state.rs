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

#[test]
fn managed_state_is_available_to_all_timer_commands_upon_window_creation() {
    let dir = tempdir().expect("tempdir");
    let app = configure_invoke_handler(tauri::test::mock_builder())
        .build(tauri::generate_context!())
        .expect("mock build");

    init_managed_state(&app, dir.path().to_path_buf()).expect("init managed state");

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
