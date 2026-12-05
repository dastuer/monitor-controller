# Monitor Controller

**English** | [简体中文](README.zh-CN.md)

A lightweight, **BetterDisplay-inspired** Windows 11 system tray monitor controller built with **Tauri v2**, **Rust (Win32)**, and **React**.

Control your **HDMI monitor audio volume** and **unified hardware + software brightness** from a clean, translucent tray popover right above your taskbar.

---

## Key Features

### 1. Unified Hardware + Software Brightness Slider
- **Two-segment continuous slider** with a subtle split tick (configurable, default `30%`):
  - **Right segment**: Losslessly adjusts the display's **hardware backlight (`0%–100%`)** via DDC/CI (`VCP 0x10` / `GetMonitorBrightness`) or WMI (`WmiMonitorBrightness`) for built-in laptop panels — zero software intervention, preserving native color & HDR.
  - **Left segment**: Locks hardware backlight at `0%` and smoothly dims further via software down to a configurable **minimum safe visibility floor** (default `10%`, preventing accidental pitch-black screens).
- **3-Tier Flicker-Free Software Dimming Engine**:
  1. **Per-monitor GPU Output LUT** (`SetDeviceGammaRamp`) — dims every pixel on that display atomically, including the app's own popover, Windows taskbar, hidden tray flyout, taskbar previews, and IME candidate windows, without darkening screenshots.
  2. **DWM Fullscreen Color Effect** (`Magnification.dll` / `MagSetFullscreenColorEffect`) — seamlessly extends dimming beyond 50% or handles HDR / non-LUT displays inside DWM with zero flicker.
  3. **Layered Click-Through Overlay Fallback** (`WDA_EXCLUDEFROMCAPTURE`) — automatically used only for per-monitor residual dimming in asymmetric multi-monitor deep-dimming setups.
- **Standby / Wake Recovery**: Automatically listens to Windows power state (`GUID_CONSOLE_DISPLAY_STATE`, `GUID_MONITOR_POWER_ON`) and device topology changes (`WM_DISPLAYCHANGE`, `WM_DEVICECHANGE`), re-probing DDC/CI with backoff retries so hardware brightness recovers cleanly after monitor sleep.

### 2. Dual-Engine HDMI Monitor Volume Control
- **DDC/CI + WASAPI Dual Engine**:
  - Prefers **DDC/CI (`VCP 0x62` / `VCP 0x8D`)** to adjust the monitor's built-in hardware speaker / headphone amplifier directly.
  - Automatically falls back to **Windows Core Audio (WASAPI)** matched to the monitor's HDMI / DisplayPort digital audio endpoint (`DigitalAudioDisplayDevice`) when DDC/CI volume is unsupported, with real-time bidirectional volume sync.
- **Per-display Engine & Endpoint Preferences**: Switch between `Auto`, `DDC`, and `WASAPI`, or bind a specific WASAPI endpoint per display in Preferences.

### 3. BetterDisplay-Style System Tray Experience
- **DPI-Aware High-Contrast Dark Popover**: Click the system tray icon to open a crisp Win11 rounded dark obsidian popover anchored right above the clicked tray icon — automatically adapts across resolution and DPI scaling changes, with sleek pill sliders, red muted volume indicator at `0%`, and auto-hide on blur or `Esc`.
- **Multi-Monitor Support & Brightness Linking**: Identifies real EDID monitor names and interfaces (`HDMI`, `DisplayPort`, `USB-C / DP`, `Built-in`), with one-click brightness linking across all connected displays.
- **Global Hotkeys, OSD Toast & Anti-Blackout Restore**: Adjust the display under your cursor from anywhere, with a compact bottom OSD indicator and instant panic/emergency restore.
- **Bilingual UI (Chinese / English)**: Switch between **中文** and **English** live in Preferences — updates the popover, system tray menu, tooltip, OSD toasts, and hotkey labels simultaneously.
- **Windows Autostart & JSON Config Persistence**: Settings and per-display bindings are stored in `%APPDATA%\MonitorController\config.json`.

---

## Default Global Hotkeys

All shortcuts can be customized or disabled in **Preferences**:

| Action | Default Shortcut |
| --- | --- |
| Brightness Up (`+5%`) | `Ctrl+Alt+Up` |
| Brightness Down (`-5%`) | `Ctrl+Alt+Down` |
| HDMI Volume Up (`+5%`) | `Ctrl+Alt+Right` |
| HDMI Volume Down (`-5%`) | `Ctrl+Alt+Left` |
| HDMI Mute Toggle | `Ctrl+Alt+M` |
| Emergency Brightness Restore | `Ctrl+Alt+Shift+B` |

> **Safety Note**: Pressing `Ctrl+Alt+Shift+B` (or choosing **Emergency Brightness Restore** from the tray right-click menu) immediately clears all software dimming and restores safe visible brightness across all displays. The app also restores GPU gamma ramps automatically on exit or crash.

---

## Installation

### Download Installer (Recommended)
1. Download the latest Windows installer (`Monitor-Controller_0.1.1_x64-setup.exe`) from [**Releases**](https://github.com/dastuer/monitor-controller/releases/latest).
2. Run the installer. Monitor Controller will start in the Windows system tray.
3. Click the tray icon to open the control panel, or right-click for quick actions and Preferences.

> **Requirements**: Windows 11 (x64) with Microsoft Edge WebView2 Runtime (pre-installed on Windows 11). To control hardware brightness/volume on external monitors, ensure **DDC/CI** is enabled in your monitor's OSD menu.

---

## Build from Source

### Prerequisites
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) (stable MSVC toolchain)
- Visual Studio Build Tools with Windows 10/11 SDK

### Development & Testing
```bash
# Install frontend dependencies
npm install

# Run frontend unit tests & typecheck
npm test
npm run build

# Run Rust unit tests & Win32 smoke test
cd src-tauri
cargo test
```

### Run Dev App / Build Installer
```bash
# Launch in development mode
npm run tauri dev

# Build production NSIS installer
npx tauri build --bundles nsis
```

The generated installer will be located at:
`src-tauri/target/release/bundle/nsis/Monitor Controller_0.1.1_x64-setup.exe`

---

## Tech Stack
- **Desktop Runtime**: [Tauri v2](https://v2.tauri.app/) (`tauri`, `tauri-plugin-global-shortcut`, `tauri-plugin-single-instance`)
- **Backend**: Rust + `windows` crate (`dxva2`, `DisplayConfig`, `WASAPI`, `GDI GammaRamp`, `Magnification.dll`, `DwmSetWindowAttribute`, `WMI`)
- **Frontend**: React 19, TypeScript, Vite 6, Tailwind CSS v4, `lucide-react`

---

## License

Licensed under the [MIT License](LICENSE).
