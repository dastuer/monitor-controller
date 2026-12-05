use crate::controller::AppController;
use crate::hotkeys;
use crate::models::{AppSettings, ControllerSnapshot, VolumeEngineMode};
use std::sync::Arc;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn get_snapshot(ctrl: State<'_, Arc<AppController>>) -> Result<ControllerSnapshot, String> {
    let c = Arc::clone(&ctrl);
    tauri::async_runtime::spawn_blocking(move || c.snapshot())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn refresh_displays(ctrl: State<'_, Arc<AppController>>) -> Result<ControllerSnapshot, String> {
    let c = Arc::clone(&ctrl);
    tauri::async_runtime::spawn_blocking(move || {
        c.refresh_monitors();
        c.snapshot()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_brightness(
    ctrl: State<'_, Arc<AppController>>,
    display_id: String,
    unified: f64,
) -> Result<(), String> {
    let c = Arc::clone(&ctrl);
    tauri::async_runtime::spawn_blocking(move || {
        c.set_brightness(&display_id, unified, false);
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_volume(
    ctrl: State<'_, Arc<AppController>>,
    display_id: String,
    volume: u8,
) -> Result<(), String> {
    let c = Arc::clone(&ctrl);
    tauri::async_runtime::spawn_blocking(move || {
        c.set_volume(&display_id, volume);
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_mute(
    ctrl: State<'_, Arc<AppController>>,
    display_id: String,
    muted: bool,
) -> Result<(), String> {
    let c = Arc::clone(&ctrl);
    tauri::async_runtime::spawn_blocking(move || {
        c.set_mute(&display_id, muted);
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_volume_engine(
    ctrl: State<'_, Arc<AppController>>,
    display_id: String,
    mode: VolumeEngineMode,
    bound_audio_endpoint_id: Option<String>,
) -> Result<(), String> {
    let c = Arc::clone(&ctrl);
    tauri::async_runtime::spawn_blocking(move || {
        c.set_volume_engine(&display_id, mode, bound_audio_endpoint_id);
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    ctrl: State<'_, Arc<AppController>>,
    settings: AppSettings,
) -> Result<ControllerSnapshot, String> {
    let c = Arc::clone(&ctrl);
    tauri::async_runtime::spawn_blocking(move || {
        let applied = c.update_settings(settings);
        crate::sync_tray_ui(&app, applied.language, applied.autostart);
        let statuses = hotkeys::apply_hotkeys(&app, &applied.hotkeys, applied.language);
        c.set_hotkey_statuses(statuses);
        c.snapshot()
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn emergency_restore_brightness(ctrl: State<'_, Arc<AppController>>) -> Result<(), String> {
    let c = Arc::clone(&ctrl);
    tauri::async_runtime::spawn_blocking(move || {
        c.emergency_restore_brightness();
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn hide_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = tauri::Manager::get_webview_window(&app, "main") {
        let _ = win.hide();
    }
    Ok(())
}

#[tauri::command]
pub fn set_popover_pinned(pinned: bool) {
    crate::set_popover_pinned_state(pinned);
}

#[tauri::command]
pub fn resize_popover(app: AppHandle, height: f64) {
    crate::resize_popover_height(&app, height);
}
