use crate::controller::AppController;
use crate::i18n;
use crate::models::{AppLanguage, HotkeyConfig, HotkeyStatus};
use std::sync::Arc;
use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

pub fn apply_hotkeys(app: &AppHandle, cfg: &HotkeyConfig, lang: AppLanguage) -> Vec<HotkeyStatus> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let entries = [
        ("brightnessUp", i18n::hotkey_label(lang, "brightnessUp"), &cfg.brightness_up),
        ("brightnessDown", i18n::hotkey_label(lang, "brightnessDown"), &cfg.brightness_down),
        ("volumeUp", i18n::hotkey_label(lang, "volumeUp"), &cfg.volume_up),
        ("volumeDown", i18n::hotkey_label(lang, "volumeDown"), &cfg.volume_down),
        ("volumeMute", i18n::hotkey_label(lang, "volumeMute"), &cfg.volume_mute),
        (
            "emergencyRestore",
            i18n::hotkey_label(lang, "emergencyRestore"),
            &cfg.emergency_restore,
        ),
    ];

    let mut statuses = Vec::with_capacity(entries.len());

    if !cfg.enabled {
        for (action, label, shortcut) in entries {
            statuses.push(HotkeyStatus {
                action: action.to_string(),
                label: label.to_string(),
                shortcut: shortcut.clone(),
                registered: false,
                error: Some(i18n::hotkey_disabled_error(lang).to_string()),
            });
        }
        return statuses;
    }

    for (action, label, shortcut) in entries {
        let trimmed = shortcut.trim();
        if trimmed.is_empty() {
            statuses.push(HotkeyStatus {
                action: action.to_string(),
                label: label.to_string(),
                shortcut: String::new(),
                registered: false,
                error: Some(i18n::hotkey_unset_error(lang).to_string()),
            });
            continue;
        }

        let action_name = action.to_string();
        let res = gs.on_shortcut(trimmed, move |app_handle, _shortcut, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            let Some(ctrl) = app_handle.try_state::<Arc<AppController>>() else {
                return;
            };
            let ctrl = Arc::clone(&ctrl);
            let act = action_name.clone();
            // Dispatch onto worker thread so I2C/COM operations never stall the event loop.
            std::thread::spawn(move || match act.as_str() {
                "brightnessUp" => ctrl.step_brightness(5.0),
                "brightnessDown" => ctrl.step_brightness(-5.0),
                "volumeUp" => ctrl.step_volume(5),
                "volumeDown" => ctrl.step_volume(-5),
                "volumeMute" => ctrl.toggle_target_mute(),
                "emergencyRestore" => ctrl.emergency_restore_brightness(),
                _ => {}
            });
        });

        match res {
            Ok(()) => statuses.push(HotkeyStatus {
                action: action.to_string(),
                label: label.to_string(),
                shortcut: trimmed.to_string(),
                registered: true,
                error: None,
            }),
            Err(err) => statuses.push(HotkeyStatus {
                action: action.to_string(),
                label: label.to_string(),
                shortcut: trimmed.to_string(),
                registered: false,
                error: Some(err.to_string()),
            }),
        }
    }

    statuses
}
