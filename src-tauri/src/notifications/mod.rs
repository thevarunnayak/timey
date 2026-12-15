use tauri::{AppHandle, Runtime};
use tauri_plugin_notification::NotificationExt;

use crate::models::AppSettings;

pub fn send_native_notification<R: Runtime>(
    app: &AppHandle<R>,
    settings: &AppSettings,
    title: &str,
    body: &str,
) {
    if !settings.notifications_enabled {
        return;
    }

    if let Err(err) = app.notification().builder().title(title).body(body).show() {
        log::warn!("Native notification could not be displayed: {}", err);
    }
}
