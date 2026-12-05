use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Physical video interface reported by Windows DisplayConfig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionKind {
    Hdmi,
    DisplayPort,
    UsbC,
    Internal,
    Dvi,
    Vga,
    Virtual,
    Other,
}

impl ConnectionKind {
    pub fn label(self) -> &'static str {
        match self {
            ConnectionKind::Hdmi => "HDMI",
            ConnectionKind::DisplayPort => "DisplayPort",
            ConnectionKind::UsbC => "USB-C / DP",
            ConnectionKind::Internal => "Built-in",
            ConnectionKind::Dvi => "DVI",
            ConnectionKind::Vga => "VGA",
            ConnectionKind::Virtual => "Virtual",
            ConnectionKind::Other => "Display",
        }
    }
}

/// Screen-space bounding rectangle in virtual desktop physical pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl MonitorRect {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub fn contains_point(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

/// User-selectable strategy for controlling monitor audio volume.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VolumeEngineMode {
    #[default]
    Auto,
    DdcOnly,
    WasapiOnly,
}

/// Effective volume engine currently driving a monitor's volume slider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ActiveVolumeEngine {
    Ddc,
    Wasapi,
    #[default]
    None,
}

/// Underlying mechanism used for the hardware brightness segment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BrightnessControlSource {
    Ddc,
    WmiInternal,
    #[default]
    SoftwareOnly,
}

/// Metadata for an active Windows WASAPI render audio endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioEndpointInfo {
    pub id: String,
    pub friendly_name: String,
    pub device_desc: String,
    pub is_hdmi_display_audio: bool,
    pub is_default: bool,
    pub volume: u8,
    pub muted: bool,
}

/// Complete live state for a single connected display sent to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DisplayState {
    pub id: String,
    pub gdi_name: String,
    pub name: String,
    pub manufacturer: String,
    pub connection: ConnectionKind,
    pub connection_label: String,
    pub is_primary: bool,
    pub rect: MonitorRect,
    pub brightness_source: BrightnessControlSource,
    pub hardware_brightness_supported: bool,
    pub unified_brightness: f64,
    pub hardware_brightness: u8,
    pub software_dim_percent: f64,
    pub overlay_alpha: u8,
    pub ddc_volume_supported: bool,
    pub ddc_mute_supported: bool,
    pub volume_engine_mode: VolumeEngineMode,
    pub active_volume_engine: ActiveVolumeEngine,
    pub bound_audio_endpoint_id: Option<String>,
    pub matched_audio_endpoint_name: Option<String>,
    pub volume: u8,
    pub muted: bool,
    pub volume_supported: bool,
    pub status_note: Option<String>,
}

/// Persisted per-display user settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PerDisplayConfig {
    pub unified_brightness: Option<f64>,
    pub last_hardware_brightness: Option<u8>,
    #[serde(default)]
    pub volume_engine_mode: VolumeEngineMode,
    pub bound_audio_endpoint_id: Option<String>,
    pub last_ddc_volume: Option<u8>,
}

/// Global shortcut bindings persisted in config.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub brightness_up: String,
    pub brightness_down: String,
    pub volume_up: String,
    pub volume_down: String,
    pub volume_mute: String,
    pub emergency_restore: String,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            brightness_up: "Ctrl+Alt+Up".to_string(),
            brightness_down: "Ctrl+Alt+Down".to_string(),
            volume_up: "Ctrl+Alt+Right".to_string(),
            volume_down: "Ctrl+Alt+Left".to_string(),
            volume_mute: "Ctrl+Alt+M".to_string(),
            emergency_restore: "Ctrl+Alt+Shift+B".to_string(),
        }
    }
}

/// Supported UI & system tray languages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppLanguage {
    #[default]
    #[serde(rename = "zh-CN")]
    ZhCn,
    #[serde(rename = "en")]
    En,
}

/// Application-wide settings persisted to disk and editable in the Settings view.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    #[serde(default)]
    pub language: AppLanguage,
    pub split_point: f64,
    pub min_visibility_percent: f64,
    pub link_brightness: bool,
    pub exclude_overlay_from_capture: bool,
    pub autostart: bool,
    pub show_osd: bool,
    #[serde(default)]
    pub hotkeys: HotkeyConfig,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: AppLanguage::ZhCn,
            split_point: 30.0,
            min_visibility_percent: 10.0,
            link_brightness: false,
            exclude_overlay_from_capture: true,
            autostart: false,
            show_osd: true,
            hotkeys: HotkeyConfig::default(),
        }
    }
}

impl AppSettings {
    /// Clamp user-configurable numeric values to safe operating bounds.
    pub fn sanitize(&mut self) {
        if !self.split_point.is_finite() {
            self.split_point = 30.0;
        }
        self.split_point = self.split_point.clamp(10.0, 60.0);

        if !self.min_visibility_percent.is_finite() {
            self.min_visibility_percent = 10.0;
        }
        self.min_visibility_percent = self.min_visibility_percent.clamp(8.0, 50.0);
    }
}

/// Root configuration file model saved as JSON.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    #[serde(default)]
    pub settings: AppSettings,
    #[serde(default)]
    pub displays: HashMap<String, PerDisplayConfig>,
}

/// Snapshot pushed to the frontend whenever displays, audio, or settings change.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ControllerSnapshot {
    pub displays: Vec<DisplayState>,
    pub audio_endpoints: Vec<AudioEndpointInfo>,
    pub settings: AppSettings,
    pub hotkey_statuses: Vec<HotkeyStatus>,
}

/// Payload emitted to the lightweight OSD toast window when global hotkeys trigger.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OsdPayload {
    pub kind: String,
    pub display_name: String,
    pub value: f64,
    pub muted: bool,
    pub subtitle: String,
}

/// Registration status for an individual global shortcut.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyStatus {
    pub action: String,
    pub label: String,
    pub shortcut: String,
    pub registered: bool,
    pub error: Option<String>,
}
