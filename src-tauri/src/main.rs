#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    timey_lib::run_app(tauri::generate_context!());
}
