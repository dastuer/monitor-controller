use crate::models::{ActiveVolumeEngine, AppLanguage};

pub struct TrayStrings {
    pub show: &'static str,
    pub refresh: &'static str,
    pub restore: &'static str,
    pub autostart: &'static str,
    pub settings: &'static str,
    pub quit: &'static str,
    pub tooltip: &'static str,
}

pub fn tray_strings(lang: AppLanguage) -> TrayStrings {
    match lang {
        AppLanguage::ZhCn => TrayStrings {
            show: "打开控制面板",
            refresh: "刷新显示器与音频",
            restore: "紧急恢复可见亮度",
            autostart: "开机自启动",
            settings: "偏好设置",
            quit: "退出",
            tooltip: "Monitor Controller — 点击调节亮度与 HDMI 音量",
        },
        AppLanguage::En => TrayStrings {
            show: "Open Control Panel",
            refresh: "Refresh Displays & Audio",
            restore: "Emergency Brightness Restore",
            autostart: "Launch at Startup",
            settings: "Preferences",
            quit: "Quit",
            tooltip: "Monitor Controller — Click to adjust brightness & HDMI volume",
        },
    }
}

pub fn status_probing(lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::ZhCn => "正在探测硬件能力…",
        AppLanguage::En => "Probing hardware capabilities…",
    }
}

pub fn status_software_only(lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::ZhCn => "硬件不支持 DDC/CI，使用纯软件调暗",
        AppLanguage::En => "DDC/CI unsupported, using software dimming only",
    }
}

pub fn status_wmi_internal(lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::ZhCn => "内置面板 WMI 硬件 + 软件调暗",
        AppLanguage::En => "Built-in WMI hardware + software dimming",
    }
}

pub fn osd_all_displays(lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::ZhCn => "所有显示器",
        AppLanguage::En => "All Displays",
    }
}

pub fn osd_restore_subtitle(lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::ZhCn => "已清除软件调暗并恢复安全亮度",
        AppLanguage::En => "Software dimming cleared & safe brightness restored",
    }
}

pub fn osd_brightness_subtitle(
    lang: AppLanguage,
    hardware_supported: bool,
    hardware_brightness: u8,
    software_dim_percent: f64,
) -> String {
    match lang {
        AppLanguage::ZhCn => {
            if hardware_supported {
                if software_dim_percent > 0.5 {
                    format!("硬件 0% · 软件调暗 {:.0}%", software_dim_percent)
                } else {
                    format!("硬件背光 {}%", hardware_brightness)
                }
            } else {
                format!("软件调暗 {:.0}%", software_dim_percent)
            }
        }
        AppLanguage::En => {
            if hardware_supported {
                if software_dim_percent > 0.5 {
                    format!("Hardware 0% · Software Dim {:.0}%", software_dim_percent)
                } else {
                    format!("Hardware Backlight {}%", hardware_brightness)
                }
            } else {
                format!("Software Dim {:.0}%", software_dim_percent)
            }
        }
    }
}

pub fn osd_volume_engine(lang: AppLanguage, engine: ActiveVolumeEngine) -> &'static str {
    match (lang, engine) {
        (AppLanguage::ZhCn, ActiveVolumeEngine::Ddc) => "DDC/CI 硬件音量",
        (AppLanguage::ZhCn, ActiveVolumeEngine::Wasapi) => "WASAPI 数字音频",
        (AppLanguage::ZhCn, ActiveVolumeEngine::None) => "音频",
        (AppLanguage::En, ActiveVolumeEngine::Ddc) => "DDC/CI Hardware Volume",
        (AppLanguage::En, ActiveVolumeEngine::Wasapi) => "WASAPI Digital Audio",
        (AppLanguage::En, ActiveVolumeEngine::None) => "Audio",
    }
}

pub fn osd_mute_subtitle(lang: AppLanguage, muted: bool) -> &'static str {
    match (lang, muted) {
        (AppLanguage::ZhCn, true) => "已静音",
        (AppLanguage::ZhCn, false) => "已取消静音",
        (AppLanguage::En, true) => "Muted",
        (AppLanguage::En, false) => "Unmuted",
    }
}

pub fn hotkey_label(lang: AppLanguage, action: &str) -> &'static str {
    match (lang, action) {
        (AppLanguage::ZhCn, "brightnessUp") => "亮度增加",
        (AppLanguage::ZhCn, "brightnessDown") => "亮度降低",
        (AppLanguage::ZhCn, "volumeUp") => "HDMI 音量增加",
        (AppLanguage::ZhCn, "volumeDown") => "HDMI 音量降低",
        (AppLanguage::ZhCn, "volumeMute") => "HDMI 静音切换",
        (AppLanguage::ZhCn, "emergencyRestore") => "紧急恢复可见亮度",
        (AppLanguage::En, "brightnessUp") => "Brightness Up",
        (AppLanguage::En, "brightnessDown") => "Brightness Down",
        (AppLanguage::En, "volumeUp") => "HDMI Volume Up",
        (AppLanguage::En, "volumeDown") => "HDMI Volume Down",
        (AppLanguage::En, "volumeMute") => "HDMI Mute Toggle",
        (AppLanguage::En, "emergencyRestore") => "Emergency Brightness Restore",
        _ => "",
    }
}

pub fn hotkey_disabled_error(lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::ZhCn => "全局快捷键已禁用",
        AppLanguage::En => "Global hotkeys disabled",
    }
}

pub fn hotkey_unset_error(lang: AppLanguage) -> &'static str {
    match lang {
        AppLanguage::ZhCn => "未设置",
        AppLanguage::En => "Not set",
    }
}
