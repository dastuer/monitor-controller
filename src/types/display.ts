export type ConnectionKind =
  | "hdmi"
  | "displayPort"
  | "usbC"
  | "internal"
  | "dvi"
  | "vga"
  | "virtual"
  | "other";

export type AppLanguage = "zh-CN" | "en";

export type VolumeEngineMode = "auto" | "ddcOnly" | "wasapiOnly";
export type ActiveVolumeEngine = "ddc" | "wasapi" | "none";
export type BrightnessControlSource = "ddc" | "wmiInternal" | "softwareOnly";

export interface MonitorRect {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

export interface AudioEndpointInfo {
  id: string;
  friendlyName: string;
  deviceDesc: string;
  isHdmiDisplayAudio: boolean;
  isDefault: boolean;
  volume: number;
  muted: boolean;
}

export interface DisplayState {
  id: string;
  gdiName: string;
  name: string;
  manufacturer: string;
  connection: ConnectionKind;
  connectionLabel: string;
  isPrimary: boolean;
  rect: MonitorRect;
  brightnessSource: BrightnessControlSource;
  hardwareBrightnessSupported: boolean;
  unifiedBrightness: number;
  hardwareBrightness: number;
  softwareDimPercent: number;
  overlayAlpha: number;
  ddcVolumeSupported: boolean;
  ddcMuteSupported: boolean;
  volumeEngineMode: VolumeEngineMode;
  activeVolumeEngine: ActiveVolumeEngine;
  boundAudioEndpointId: string | null;
  matchedAudioEndpointName: string | null;
  volume: number;
  muted: boolean;
  volumeSupported: boolean;
  statusNote: string | null;
}

export interface HotkeyConfig {
  enabled: boolean;
  brightnessUp: string;
  brightnessDown: string;
  volumeUp: string;
  volumeDown: string;
  volumeMute: string;
  emergencyRestore: string;
}

export interface AppSettings {
  language: AppLanguage;
  splitPoint: number;
  minVisibilityPercent: number;
  linkBrightness: boolean;
  excludeOverlayFromCapture: boolean;
  autostart: boolean;
  showOsd: boolean;
  hotkeys: HotkeyConfig;
}

export interface HotkeyStatus {
  action: string;
  label: string;
  shortcut: string;
  registered: boolean;
  error: string | null;
}

export interface ControllerSnapshot {
  displays: DisplayState[];
  audioEndpoints: AudioEndpointInfo[];
  settings: AppSettings;
  hotkeyStatuses: HotkeyStatus[];
}

export interface OsdPayload {
  kind: "brightness" | "volume" | "restore";
  displayName: string;
  value: number;
  muted: boolean;
  subtitle: string;
}
