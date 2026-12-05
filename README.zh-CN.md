# Monitor Controller

[English](README.md) | **简体中文**

一款参考 macOS **BetterDisplay** 设计的轻量级 Windows 11 系统托盘显示器控制器，基于 **Tauri v2**、**Rust (Win32)** 与 **React** 构建。

点击任务栏托盘图标，即可在托盘正上方的极简毛玻璃浮窗中统一调节 **HDMI 显示器音量** 与 **硬件 + 软件连续亮度**。

---

## 核心特性

### 1. 单进度条统一控制硬件 + 软件亮度
- **两段式连续滑块**（内置可配置分界点，默认 `30%`，靠近分界点自动磁吸停靠）：
  - **右侧硬件区**：通过 DDC/CI（`VCP 0x10` / `GetMonitorBrightness`）或笔记本内屏 WMI（`WmiMonitorBrightness`）无损调节显示器**硬件背光（`0%–100%`）**，软件零干预，完整保留原生画质与 HDR 色彩。
  - **左侧软件调暗区**：硬件背光锁定 `0%`，继续平滑向更暗过渡，并内置可配置的**最低安全可见度下限**（默认 `10%`，防止误操作黑屏）。
- **三层无闪烁软件调暗引擎**：
  1. **按显示器独立的 GPU Output LUT**（`SetDeviceGammaRamp`）：从显示管线底层全域调暗，原生覆盖应用弹窗自身、Windows 任务栏、隐藏托盘图标面板、任务栏预览窗与输入法候选框，且不暗截屏。
  2. **DWM 全屏色彩矩阵**（`Magnification.dll` / `MagSetFullscreenColorEffect`）：在深度调暗（>50%）或 HDR / 不支持 Gamma LUT 的显示器上由 DWM 合成器原子级生效，零闪烁。
  3. **分层点击穿透遮罩降级**（默认 `WDA_EXCLUDEFROMCAPTURE`）：仅在多屏差异化深度调暗时用于补足单屏残余暗度。
- **息屏唤醒自动恢复**：监听 Windows 电源状态（`GUID_CONSOLE_DISPLAY_STATE`、`GUID_MONITOR_POWER_ON`）与设备拓扑变更（`WM_DISPLAYCHANGE`、`WM_DEVICECHANGE`），显示器从休眠/待机唤醒后自动退避重探 DDC/CI，恢复硬件亮度与分界线。

### 2. DDC/CI + WASAPI 双引擎 HDMI 显示器音量控制
- **双引擎智能路由**：
  - 优先通过 **DDC/CI（`VCP 0x62` / `VCP 0x8D`）** 直接调节显示器内置功放硬件音量与静音。
  - 若显示器固件不支持 DDC 音量指令，则自动回退到 **Windows Core Audio (WASAPI)** 并匹配对应的 HDMI / DisplayPort 数字音频输出端点（`DigitalAudioDisplayDevice`），支持与系统音量双向实时同步。
- **按显示器独立配置**：可在「偏好设置」中为每台显示器自由切换 `自动` / `DDC` / `WASAPI` 模式，或手动绑定指定音频输出端点。

### 3. BetterDisplay 风格系统托盘体验
- **DPI 自适应高对比度暗色弹窗**：左键点击托盘图标在正上方弹出 Windows 11 原生圆角深邃暗色面板，切换桌面分辨率与系统缩放自动适配不错位；纤薄胶囊滑块搭配音量归零红色静音图标，失焦或按 `Esc` 自动收起；右键托盘图标提供常用快捷操作。
- **多显示器识别与亮度联动**：通过 `QueryDisplayConfig` 读取真实 EDID 显示器型号与物理接口（`HDMI`、`DisplayPort`、`USB-C / DP`、`Built-in`），支持一键开启多屏亮度联动。
- **全局快捷键、OSD 浮窗与防黑屏恢复**：随时调节鼠标所在显示器的亮度与音量；弹窗隐藏时在屏幕底部弹出迷你 OSD 提示条。
- **中英双语界面**：可在「偏好设置」中一键切换 **中文 / English**，前端面板、系统托盘右键菜单、悬停提示、OSD 浮窗与快捷键状态实时同步切换。
- **开机自启与配置持久化**：支持写入 Windows 登录自启项，配置保存在 `%APPDATA%\MonitorController\config.json`。

---

## 默认全局快捷键

所有快捷键均可在「偏好设置」中自定义或关闭：

| 功能 | 默认快捷键 |
| --- | --- |
| 亮度增加（`+5%`） | `Ctrl+Alt+Up` |
| 亮度降低（`-5%`） | `Ctrl+Alt+Down` |
| HDMI 音量增加（`+5%`） | `Ctrl+Alt+Right` |
| HDMI 音量降低（`-5%`） | `Ctrl+Alt+Left` |
| HDMI 静音切换 | `Ctrl+Alt+M` |
| 防黑屏紧急恢复 | `Ctrl+Alt+Shift+B` |

> **安全保障**：按下 `Ctrl+Alt+Shift+B`（或在托盘右键菜单点击「紧急恢复可见亮度」）可立即清除全部软件调暗并将所有显示器恢复至安全可见亮度；程序退出或异常终止时也会自动还原 GPU Gamma LUT，绝不残留暗屏。

---

## 安装使用

### 下载安装包（推荐）
1. 前往 [**Releases**](https://github.com/dastuer/monitor-controller/releases/latest) 下载最新的 Windows 安装包（`Monitor-Controller_0.1.1_x64-setup.exe`）。
2. 双击运行安装，程序会自动驻留于 Windows 系统托盘。
3. 左键点击托盘图标即可调节亮度与音量；右键可打开偏好设置、刷新设备或一键恢复亮度。

> **运行环境**：Windows 11 (x64)，依赖 Microsoft Edge WebView2 Runtime（Windows 11 默认内置）。如需对外接显示器调节硬件亮度/音量，请确认显示器 OSD 菜单中已开启 **DDC/CI**。

---

## 从源码构建

### 环境要求
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/)（stable MSVC 工具链）
- Visual Studio Build Tools 与 Windows 10/11 SDK

### 运行测试
```bash
# 安装前端依赖
npm install

# 前端单元测试与构建校验
npm test
npm run build

# Rust 单元测试与 Win32 实机冒烟测试
cd src-tauri
cargo test
```

### 开发运行与打包安装包
```bash
# 开发模式启动
npm run tauri dev

# 构建 NSIS 安装包
npx tauri build --bundles nsis
```

构建完成后安装包位于：
`src-tauri/target/release/bundle/nsis/Monitor Controller_0.1.1_x64-setup.exe`

---

## 技术栈
- **桌面框架**：[Tauri v2](https://v2.tauri.app/)（`tauri`、`tauri-plugin-global-shortcut`、`tauri-plugin-single-instance`）
- **后端引擎**：Rust + `windows` crate（`dxva2`、`DisplayConfig`、`WASAPI`、`GDI GammaRamp`、`Magnification.dll`、`DwmSetWindowAttribute`、`WMI`）
- **前端界面**：React 19、TypeScript、Vite 6、Tailwind CSS v4、`lucide-react`

---

## 开源协议

本项目基于 [MIT License](LICENSE) 开源。
