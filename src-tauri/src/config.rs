use crate::models::AppConfig;
use std::fs;
use std::path::PathBuf;

pub fn config_file_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("MonitorController").join("config.json")
}

pub fn load_config() -> AppConfig {
    let path = config_file_path();
    let Ok(raw) = fs::read_to_string(&path) else {
        let mut cfg = AppConfig::default();
        cfg.settings.sanitize();
        return cfg;
    };

    match serde_json::from_str::<AppConfig>(&raw) {
        Ok(mut cfg) => {
            cfg.settings.sanitize();
            cfg
        }
        Err(err) => {
            log::warn!("Failed to parse config at {:?}: {err}; using defaults", path);
            let mut cfg = AppConfig::default();
            cfg.settings.sanitize();
            cfg
        }
    }
}

pub fn save_config(config: &AppConfig) -> Result<(), String> {
    let path = config_file_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create config dir: {e}"))?;
    }
    let json = serde_json::to_string_pretty(config)
        .map_err(|e| format!("serialize config: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("write temp config: {e}"))?;
    fs::rename(&tmp, &path).map_err(|e| format!("replace config: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AppLanguage;

    #[test]
    fn roundtrips_config_and_sanitizes_bounds() {
        let mut cfg = AppConfig::default();
        cfg.settings.language = AppLanguage::En;
        cfg.settings.split_point = 5.0; // out of bounds -> should clamp to 10.0
        cfg.settings.min_visibility_percent = 2.0; // should clamp to 8.0
        cfg.settings.sanitize();

        assert_eq!(cfg.settings.split_point, 10.0);
        assert_eq!(cfg.settings.min_visibility_percent, 8.0);

        let raw = serde_json::to_string(&cfg).unwrap();
        let parsed: AppConfig = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed.settings.language, AppLanguage::En);
        assert_eq!(parsed.settings.split_point, 10.0);
        assert_eq!(parsed.settings.hotkeys.emergency_restore, "Ctrl+Alt+Shift+B");
    }

    #[test]
    fn defaults_language_when_missing_in_legacy_config() {
        let legacy = r#"{
            "settings": {
                "splitPoint": 30.0,
                "minVisibilityPercent": 10.0,
                "linkBrightness": false,
                "excludeOverlayFromCapture": true,
                "autostart": false,
                "showOsd": true
            },
            "displays": {}
        }"#;
        let parsed: AppConfig = serde_json::from_str(legacy).unwrap();
        assert_eq!(parsed.settings.language, AppLanguage::ZhCn);
    }
}
