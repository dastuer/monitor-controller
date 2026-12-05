import type { AppLanguage } from "../types/display";

export interface Messages {
  app: {
    loading: string;
    noDisplays: string;
  };
  header: {
    back: string;
    displaysFallback: string;
    restoreButton: string;
    restoreTitle: string;
    linkEnabledTitle: string;
    linkDisabledTitle: string;
    refreshTitle: string;
    backToPanelTitle: string;
    preferencesTitle: string;
  };
  display: {
    primaryBadge: string;
    brightnessLabel: string;
    volumeLabel: string;
    volumeUnavailable: string;
  };
  settings: {
    languageSection: string;
    languageLabel: string;
    brightnessSection: string;
    splitPointLabel: string;
    splitPointHint: string;
    minVisibilityLabel: string;
    excludeCaptureLabel: string;
    excludeCaptureDesc: string;
    emergencyRestoreButton: string;
    audioSection: string;
    noDisplaysDetected: string;
    activeEnginePrefix: string;
    activeEngineNone: string;
    engineModeLabel: string;
    engineAuto: string;
    engineDdc: string;
    engineDdcUnavailable: string;
    engineWasapi: string;
    wasapiEndpointLabel: string;
    autoMatchEndpoint: string;
    currentTag: string;
    hdmiTag: string;
    systemTag: string;
    systemSection: string;
    autostartLabel: string;
    autostartDesc: string;
    osdLabel: string;
    osdDesc: string;
    hotkeysToggleLabel: string;
    hotkeysToggleDesc: string;
    hotkeysSection: string;
    hotkeyPressPrompt: string;
    hotkeyUnregistered: string;
    hotkeyBrightnessUp: string;
    hotkeyBrightnessDown: string;
    hotkeyVolumeUp: string;
    hotkeyVolumeDown: string;
    hotkeyVolumeMute: string;
    hotkeyEmergencyRestore: string;
  };
}

export const MESSAGES: Record<AppLanguage, Messages> = {
  "zh-CN": {
    app: {
      loading: "正在读取显示器状态…",
      noDisplays: "未检测到活动显示器，点击右上角刷新重试。",
    },
    header: {
      back: "返回",
      displaysFallback: "显示器",
      restoreButton: "恢复",
      restoreTitle: "恢复安全亮度并清除软件调暗",
      linkEnabledTitle: "已开启多屏亮度联动",
      linkDisabledTitle: "开启多屏亮度联动",
      refreshTitle: "刷新显示器与音频",
      backToPanelTitle: "返回控制面板",
      preferencesTitle: "偏好设置",
    },
    display: {
      primaryBadge: "主屏",
      brightnessLabel: "亮度",
      volumeLabel: "音量",
      volumeUnavailable: "不可用",
    },
    settings: {
      languageSection: "界面语言",
      languageLabel: "显示语言",
      brightnessSection: "亮度曲线与软件调暗",
      splitPointLabel: "硬件 / 软件分界点",
      splitPointHint:
        "右侧调节硬件背光，左侧通过 GPU LUT 与 DWM 色彩矩阵全域调暗（覆盖任务栏、输入法、托盘与预览窗）。",
      minVisibilityLabel: "最低安全可见度",
      excludeCaptureLabel: "降级遮罩排除截屏捕获",
      excludeCaptureDesc:
        "常规软件调暗走 GPU LUT 天然不暗截图；仅跨屏差异深调暗降级时生效",
      emergencyRestoreButton: "恢复安全亮度并清除软件调暗",
      audioSection: "HDMI 音量引擎与音频端点",
      noDisplaysDetected: "未检测到显示器",
      activeEnginePrefix: "当前：",
      activeEngineNone: "未连接",
      engineModeLabel: "引擎模式",
      engineAuto: "自动",
      engineDdc: "DDC",
      engineDdcUnavailable: "DDC(无)",
      engineWasapi: "WASAPI",
      wasapiEndpointLabel: "WASAPI 音频端点",
      autoMatchEndpoint: "自动匹配 HDMI / Display 音频",
      currentTag: "当前",
      hdmiTag: "HDMI",
      systemTag: "系统",
      systemSection: "系统集成",
      autostartLabel: "开机自动启动",
      autostartDesc: "登录 Windows 后静默驻留系统托盘",
      osdLabel: "快捷键 OSD 浮窗提示",
      osdDesc: "控制面板隐藏时在屏幕底部显示迷你提示条",
      hotkeysToggleLabel: "全局快捷键",
      hotkeysToggleDesc: "随时调节鼠标所在显示器的亮度与音量",
      hotkeysSection: "快捷键绑定（点击后按下组合键）",
      hotkeyPressPrompt: "按下组合键...",
      hotkeyUnregistered: "未注册",
      hotkeyBrightnessUp: "亮度增加 (+5%)",
      hotkeyBrightnessDown: "亮度降低 (-5%)",
      hotkeyVolumeUp: "音量增加 (+5%)",
      hotkeyVolumeDown: "音量降低 (-5%)",
      hotkeyVolumeMute: "静音切换",
      hotkeyEmergencyRestore: "防黑屏恢复",
    },
  },
  en: {
    app: {
      loading: "Reading display states…",
      noDisplays: "No active displays detected. Click refresh to retry.",
    },
    header: {
      back: "Back",
      displaysFallback: "Displays",
      restoreButton: "Restore",
      restoreTitle: "Restore safe brightness and clear software dimming",
      linkEnabledTitle: "Brightness link enabled across displays",
      linkDisabledTitle: "Link brightness across all displays",
      refreshTitle: "Refresh displays & audio",
      backToPanelTitle: "Back to control panel",
      preferencesTitle: "Preferences",
    },
    display: {
      primaryBadge: "Primary",
      brightnessLabel: "Brightness",
      volumeLabel: "Volume",
      volumeUnavailable: "Unavailable",
    },
    settings: {
      languageSection: "Language",
      languageLabel: "Interface Language",
      brightnessSection: "Brightness Curve & Software Dimming",
      splitPointLabel: "Hardware / Software Split Point",
      splitPointHint:
        "Right controls hardware backlight; left applies full-screen GPU LUT & DWM dimming (covers taskbar, IME, tray & previews).",
      minVisibilityLabel: "Minimum Safe Visibility",
      excludeCaptureLabel: "Exclude Fallback Overlay from Capture",
      excludeCaptureDesc:
        "GPU LUT dimming never darkens screenshots; applies only to asymmetric multi-monitor deep-dim fallback",
      emergencyRestoreButton: "Restore Safe Brightness & Clear Dimming",
      audioSection: "HDMI Volume Engine & Audio Endpoints",
      noDisplaysDetected: "No displays detected",
      activeEnginePrefix: "Active: ",
      activeEngineNone: "Disconnected",
      engineModeLabel: "Engine Mode",
      engineAuto: "Auto",
      engineDdc: "DDC",
      engineDdcUnavailable: "DDC (N/A)",
      engineWasapi: "WASAPI",
      wasapiEndpointLabel: "WASAPI Audio Endpoint",
      autoMatchEndpoint: "Auto-match HDMI / Display Audio",
      currentTag: "Active",
      hdmiTag: "HDMI",
      systemTag: "System",
      systemSection: "System Integration",
      autostartLabel: "Launch at Startup",
      autostartDesc: "Start silently in the Windows system tray on login",
      osdLabel: "Hotkey OSD Toast",
      osdDesc: "Show a compact bottom overlay when adjusting via hotkeys",
      hotkeysToggleLabel: "Global Hotkeys",
      hotkeysToggleDesc: "Adjust brightness & volume on the display under your cursor",
      hotkeysSection: "Shortcut Bindings (click and press keys)",
      hotkeyPressPrompt: "Press shortcut...",
      hotkeyUnregistered: "Not registered",
      hotkeyBrightnessUp: "Brightness Up (+5%)",
      hotkeyBrightnessDown: "Brightness Down (-5%)",
      hotkeyVolumeUp: "Volume Up (+5%)",
      hotkeyVolumeDown: "Volume Down (-5%)",
      hotkeyVolumeMute: "Mute Toggle",
      hotkeyEmergencyRestore: "Emergency Restore",
    },
  },
};

export function resolveLanguage(language?: string | null): AppLanguage {
  return language === "en" ? "en" : "zh-CN";
}

export function getMessages(language?: string | null): Messages {
  return MESSAGES[resolveLanguage(language)];
}
