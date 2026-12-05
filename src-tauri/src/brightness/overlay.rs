use crate::models::MonitorRect;
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::thread::{self, JoinHandle};
use windows::core::{BOOL, PCSTR, PCWSTR};
use windows::Win32::Foundation::{COLORREF, FreeLibrary, HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateDCW, CreateSolidBrush, DeleteDC, EndPaint, FillRect, GetStockObject, HBRUSH,
    HDC, PAINTSTRUCT, BLACK_BRUSH,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer,
    PostMessageW, PostQuitMessage, RegisterClassW, SetLayeredWindowAttributes, SetTimer,
    SetWindowDisplayAffinity, SetWindowPos, ShowWindow, TranslateMessage, CS_HREDRAW, CS_VREDRAW,
    HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA, MSG, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNA,
    WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WM_APP, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_NCHITTEST,
    WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const OVERLAY_CLASS: &str = "MonitorControllerDimOverlay\0";
const WM_APP_PROCESS_CMD: u32 = WM_APP + 10;
const ZORDER_TIMER_ID: usize = 101;
const ZORDER_TICK_MS: u32 = 250;
const GAMMA_GUARD_TIMER_ID: usize = 102;
const GAMMA_GUARD_TICK_MS: u32 = 2000;

/// Safe minimum scale inside Windows's stock `SetDeviceGammaRamp` delta limit (<= 0x8000)
/// when `HKLM\...\ICM\GdiIcmGammaRange` is not elevated.
const STOCK_GAMMA_SAFE_FLOOR: f64 = 0.505;
const MIN_TRANSMITTANCE: f64 = 0.08;

#[link(name = "gdi32")]
extern "system" {
    fn GetDeviceGammaRamp(hdc: HDC, lp_ramp: *mut core::ffi::c_void) -> BOOL;
    fn SetDeviceGammaRamp(hdc: HDC, lp_ramp: *const core::ffi::c_void) -> BOOL;
}

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct GammaRamp {
    red: [u16; 256],
    green: [u16; 256],
    blue: [u16; 256],
}

impl GammaRamp {
    fn identity() -> Self {
        let mut ramp = Self {
            red: [0; 256],
            green: [0; 256],
            blue: [0; 256],
        };
        for i in 0..256 {
            let v = ((i as u32 * 65535 + 127) / 255) as u16;
            ramp.red[i] = v;
            ramp.green[i] = v;
            ramp.blue[i] = v;
        }
        ramp
    }

    /// Reject already-dimmed ramps left behind by an abrupt prior termination so we never treat
    /// a dimmed LUT as the un-dimmed baseline.
    fn is_plausible_baseline(&self) -> bool {
        self.red[255] >= 54000
            && self.green[255] >= 54000
            && self.blue[255] >= 54000
            && self.red[128] >= 24000
            && self.green[128] >= 24000
            && self.blue[128] >= 24000
    }

    fn scaled(&self, scale: f64) -> Self {
        let s = scale.clamp(MIN_TRANSMITTANCE, 1.0);
        let mut out = *self;
        for i in 0..256 {
            out.red[i] = ((self.red[i] as f64) * s).round().clamp(0.0, 65535.0) as u16;
            out.green[i] = ((self.green[i] as f64) * s).round().clamp(0.0, 65535.0) as u16;
            out.blue[i] = ((self.blue[i] as f64) * s).round().clamp(0.0, 65535.0) as u16;
        }
        out
    }
}

/// Global registry of touched GDI displays and their saved baselines so panic hooks can restore
/// hardware LUTs even if the controller thread exits unexpectedly.
static TOUCHED_BASELINES: OnceLock<Mutex<HashMap<String, GammaRamp>>> = OnceLock::new();

fn touched_baselines() -> &'static Mutex<HashMap<String, GammaRamp>> {
    TOUCHED_BASELINES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Best-effort synchronous restoration of all modified display gamma ramps (safe for panic hooks).
pub fn emergency_restore_gamma_ramps() {
    let entries: Vec<(String, GammaRamp)> = touched_baselines()
        .lock()
        .drain()
        .collect();
    for (gdi_name, baseline) in entries {
        unsafe {
            let _ = write_gamma_ramp(&gdi_name, &baseline);
        }
    }
}

unsafe fn open_display_dc(gdi_name: &str) -> Option<HDC> {
    if gdi_name.is_empty() {
        return None;
    }
    let driver: Vec<u16> = "DISPLAY\0".encode_utf16().collect();
    let device: Vec<u16> = gdi_name.encode_utf16().chain(std::iter::once(0)).collect();
    let hdc = CreateDCW(
        PCWSTR(driver.as_ptr()),
        PCWSTR(device.as_ptr()),
        PCWSTR::null(),
        None,
    );
    if hdc.0.is_null() {
        None
    } else {
        Some(hdc)
    }
}

unsafe fn read_gamma_ramp(gdi_name: &str) -> Option<GammaRamp> {
    let hdc = open_display_dc(gdi_name)?;
    let mut ramp = GammaRamp::identity();
    let ok = GetDeviceGammaRamp(hdc, &mut ramp as *mut _ as *mut core::ffi::c_void).as_bool();
    let _ = DeleteDC(hdc);
    if ok {
        Some(ramp)
    } else {
        None
    }
}

unsafe fn write_gamma_ramp(gdi_name: &str, ramp: &GammaRamp) -> bool {
    let Some(hdc) = open_display_dc(gdi_name) else {
        return false;
    };
    let ok = SetDeviceGammaRamp(hdc, ramp as *const _ as *const core::ffi::c_void).as_bool();
    let _ = DeleteDC(hdc);
    ok
}

/// Tier 1: Per-monitor GPU display scanout LUT dimming (`SetDeviceGammaRamp`).
/// Dims 100% of pixels on that monitor (app popover, tray, taskbar, previews, IME, cursor)
/// with zero Z-order flicker and zero impact on screenshots.
struct GammaLutEngine {
    baselines: HashMap<String, GammaRamp>,
    active: HashMap<String, (f64, GammaRamp)>,
    floor_capped: HashSet<String>,
}

impl GammaLutEngine {
    fn new() -> Self {
        Self {
            baselines: HashMap::new(),
            active: HashMap::new(),
            floor_capped: HashSet::new(),
        }
    }

    fn has_active(&self) -> bool {
        !self.active.is_empty()
    }

    /// Apply per-monitor GPU LUT dimming and return the actual transmittance achieved (`(0, 1]`).
    unsafe fn apply_monitor(&mut self, gdi_name: &str, desired_transmittance: f64) -> f64 {
        if gdi_name.is_empty() {
            return 1.0;
        }

        if desired_transmittance >= 0.999 {
            self.restore_monitor(gdi_name);
            return 1.0;
        }

        let baseline = *self.baselines.entry(gdi_name.to_string()).or_insert_with(|| {
            match read_gamma_ramp(gdi_name) {
                Some(r) if r.is_plausible_baseline() => r,
                _ => GammaRamp::identity(),
            }
        });

        let mut candidates: Vec<f64> = Vec::with_capacity(3);
        if desired_transmittance >= STOCK_GAMMA_SAFE_FLOOR || !self.floor_capped.contains(gdi_name)
        {
            candidates.push(desired_transmittance);
        }
        if desired_transmittance < STOCK_GAMMA_SAFE_FLOOR {
            candidates.push(STOCK_GAMMA_SAFE_FLOOR);
            candidates.push(0.52);
        }

        for candidate in candidates {
            if let Some((prev_scale, _)) = self.active.get(gdi_name) {
                if (*prev_scale - candidate).abs() < 0.0005 {
                    return *prev_scale;
                }
            }

            let ramp = baseline.scaled(candidate);
            if write_gamma_ramp(gdi_name, &ramp) {
                self.active.insert(gdi_name.to_string(), (candidate, ramp));
                touched_baselines()
                    .lock()
                    .insert(gdi_name.to_string(), baseline);
                return candidate;
            } else if candidate < STOCK_GAMMA_SAFE_FLOOR {
                self.floor_capped.insert(gdi_name.to_string());
            }
        }

        // Driver rejected gamma LUT completely (e.g. HDR / virtual display).
        self.restore_monitor(gdi_name);
        1.0
    }

    unsafe fn restore_monitor(&mut self, gdi_name: &str) {
        if self.active.remove(gdi_name).is_some() {
            let baseline = self
                .baselines
                .get(gdi_name)
                .copied()
                .unwrap_or_else(GammaRamp::identity);
            let _ = write_gamma_ramp(gdi_name, &baseline);
            touched_baselines().lock().remove(gdi_name);
        }
    }

    unsafe fn retain_monitors(&mut self, active_gdi_names: &HashSet<&str>) {
        let stale: Vec<String> = self
            .active
            .keys()
            .filter(|k| !active_gdi_names.contains(k.as_str()))
            .cloned()
            .collect();
        for gdi in stale {
            self.restore_monitor(&gdi);
        }
    }

    unsafe fn verify_and_reapply(&mut self) {
        for (gdi_name, (_, expected)) in &self.active {
            if let Some(current) = read_gamma_ramp(gdi_name) {
                if current.red[255].abs_diff(expected.red[255]) > 1024
                    || current.green[255].abs_diff(expected.green[255]) > 1024
                    || current.blue[255].abs_diff(expected.blue[255]) > 1024
                {
                    let _ = write_gamma_ramp(gdi_name, expected);
                }
            }
        }
    }

    unsafe fn restore_all(&mut self) {
        let names: Vec<String> = self.active.keys().cloned().collect();
        for gdi in names {
            self.restore_monitor(&gdi);
        }
        self.floor_capped.clear();
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct MagColorEffect {
    transform: [f32; 25],
}

impl MagColorEffect {
    fn scale(s: f32) -> Self {
        Self {
            transform: [
                s, 0.0, 0.0, 0.0, 0.0,
                0.0, s, 0.0, 0.0, 0.0,
                0.0, 0.0, s, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
                0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        }
    }

    fn identity() -> Self {
        Self::scale(1.0)
    }
}

type MagInitializeFn = unsafe extern "system" fn() -> BOOL;
type MagUninitializeFn = unsafe extern "system" fn() -> BOOL;
type MagSetFullscreenColorEffectFn = unsafe extern "system" fn(*const MagColorEffect) -> BOOL;

/// Tier 2: DWM Fullscreen Color Matrix (`Magnification.dll`).
/// Applies atomically inside DWM composition across all surfaces (app popover, taskbar, tray,
/// hidden tray overflow flyout, taskbar thumbnail previews, IME) with zero Z-order flicker.
struct MagnificationEngine {
    module: Option<HMODULE>,
    init_fn: Option<MagInitializeFn>,
    uninit_fn: Option<MagUninitializeFn>,
    set_effect_fn: Option<MagSetFullscreenColorEffectFn>,
    load_attempted: bool,
    initialized: bool,
    applied_scale: f32,
}

impl MagnificationEngine {
    fn new() -> Self {
        Self {
            module: None,
            init_fn: None,
            uninit_fn: None,
            set_effect_fn: None,
            load_attempted: false,
            initialized: false,
            applied_scale: 1.0,
        }
    }

    unsafe fn ensure_loaded(&mut self) -> bool {
        if self.set_effect_fn.is_some() {
            return true;
        }
        if self.load_attempted {
            return false;
        }
        self.load_attempted = true;

        let dll_name: Vec<u16> = "Magnification.dll\0".encode_utf16().collect();
        let Ok(module) = LoadLibraryW(PCWSTR(dll_name.as_ptr())) else {
            return false;
        };

        let p_init = GetProcAddress(module, PCSTR(b"MagInitialize\0".as_ptr()));
        let p_uninit = GetProcAddress(module, PCSTR(b"MagUninitialize\0".as_ptr()));
        let p_set = GetProcAddress(module, PCSTR(b"MagSetFullscreenColorEffect\0".as_ptr()));

        match (p_init, p_uninit, p_set) {
            (Some(fi), Some(fu), Some(fs)) => {
                self.module = Some(module);
                self.init_fn = Some(std::mem::transmute::<_, MagInitializeFn>(fi));
                self.uninit_fn = Some(std::mem::transmute::<_, MagUninitializeFn>(fu));
                self.set_effect_fn =
                    Some(std::mem::transmute::<_, MagSetFullscreenColorEffectFn>(fs));
                true
            }
            _ => {
                let _ = FreeLibrary(module);
                false
            }
        }
    }

    unsafe fn apply_scale(&mut self, scale: f64) -> f64 {
        let clamped = scale.clamp(MIN_TRANSMITTANCE, 1.0) as f32;
        if clamped >= 0.999 {
            self.restore_and_uninit();
            return 1.0;
        }

        if !self.ensure_loaded() {
            return 1.0;
        }

        if !self.initialized {
            let Some(init_fn) = self.init_fn else {
                return 1.0;
            };
            if !init_fn().as_bool() {
                return 1.0;
            }
            self.initialized = true;
            self.applied_scale = 1.0;
        }

        if (self.applied_scale - clamped).abs() < 0.0005 {
            return self.applied_scale as f64;
        }

        if let Some(set_fn) = self.set_effect_fn {
            let effect = MagColorEffect::scale(clamped);
            if set_fn(&effect).as_bool() {
                self.applied_scale = clamped;
                return clamped as f64;
            }
        }

        1.0
    }

    unsafe fn restore_and_uninit(&mut self) {
        if self.initialized {
            if let Some(set_fn) = self.set_effect_fn {
                if (self.applied_scale - 1.0).abs() > 0.0005 {
                    let id = MagColorEffect::identity();
                    let _ = set_fn(&id);
                }
            }
            if let Some(uninit_fn) = self.uninit_fn {
                let _ = uninit_fn();
            }
            self.initialized = false;
            self.applied_scale = 1.0;
        }
    }

    unsafe fn shutdown(&mut self) {
        self.restore_and_uninit();
        if let Some(module) = self.module.take() {
            let _ = FreeLibrary(module);
        }
        self.init_fn = None;
        self.uninit_fn = None;
        self.set_effect_fn = None;
    }
}

#[derive(Debug, Clone)]
pub struct OverlayTarget {
    pub monitor_id: String,
    pub gdi_name: String,
    pub rect: MonitorRect,
    pub alpha: u8,
}

#[derive(Debug)]
enum OverlayCommand {
    Sync {
        targets: Vec<OverlayTarget>,
        exclude_from_capture: bool,
    },
    ClearAll,
    Shutdown,
}

#[derive(Debug, Clone)]
struct OverlayEntry {
    hwnd: isize,
    rect: MonitorRect,
    alpha: u8,
    exclude_from_capture: bool,
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let brush = CreateSolidBrush(COLORREF(0));
            let _ = FillRect(hdc, &ps.rcPaint, brush);
            let _ = windows::Win32::Graphics::Gdi::DeleteObject(brush.into());
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Convert legacy overlay alpha `[0..=230]` to target display transmittance `[0.08..=1.0]`.
pub fn transmittance_from_alpha(alpha: u8) -> f64 {
    if alpha == 0 {
        return 1.0;
    }
    (1.0 - (alpha as f64 / 255.0)).clamp(MIN_TRANSMITTANCE, 1.0)
}

/// Compute the desktop-wide DWM Magnification scale and per-monitor residual fallback overlay
/// alphas given each monitor's residual transmittance after per-monitor GPU LUT dimming.
pub fn compute_mag_and_residuals(residuals_after_gamma: &[f64]) -> (f64, Vec<u8>) {
    if residuals_after_gamma.is_empty() {
        return (1.0, Vec::new());
    }
    // Use the brightest monitor's residual transmittance so Magnification never over-dims
    // a brighter monitor on multi-display setups.
    let mag_scale = residuals_after_gamma
        .iter()
        .copied()
        .fold(0.0_f64, f64::max)
        .clamp(MIN_TRANSMITTANCE, 1.0);
    let effective_mag = if mag_scale >= 0.999 { 1.0 } else { mag_scale };

    let overlay_alphas = residuals_after_gamma
        .iter()
        .map(|&res| {
            let remaining = (res / effective_mag).clamp(MIN_TRANSMITTANCE, 1.0);
            if remaining >= 0.992 {
                0
            } else {
                ((1.0 - remaining) * 255.0).round().clamp(1.0, 230.0) as u8
            }
        })
        .collect();

    (effective_mag, overlay_alphas)
}

/// Coordinates 3-tier Windows software dimming on a dedicated GUI/STA thread:
/// 1. Per-monitor GPU Display LUT (`SetDeviceGammaRamp`) — covers everything including popover,
///    taskbar, tray, previews, and IME with zero flicker and screenshot-clean output.
/// 2. DWM Fullscreen Color Matrix (`MagSetFullscreenColorEffect`) — seamlessly extends dimming
///    from 50% down to 90% (or handles HDR monitors) atomically inside DWM with zero Z-order flash.
/// 3. Click-through layered overlay — only activated for rare asymmetric multi-monitor residuals.
pub struct OverlayManager {
    tx: Sender<OverlayCommand>,
    wake_hwnd: std::sync::Arc<std::sync::atomic::AtomicIsize>,
    join: Option<JoinHandle<()>>,
}

impl OverlayManager {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<OverlayCommand>();
        let wake_hwnd = std::sync::Arc::new(std::sync::atomic::AtomicIsize::new(0));
        let wake_clone = std::sync::Arc::clone(&wake_hwnd);

        let join = thread::spawn(move || unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_utf16: Vec<u16> = OVERLAY_CLASS.encode_utf16().collect();

            let black_brush = HBRUSH(GetStockObject(BLACK_BRUSH).0);
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(overlay_wnd_proc),
                hInstance: hinstance.into(),
                hbrBackground: black_brush,
                lpszClassName: PCWSTR(class_utf16.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let Ok(coord_hwnd) = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class_utf16.as_ptr()),
                PCWSTR(class_utf16.as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance.into()),
                None,
            ) else {
                return;
            };

            wake_clone.store(coord_hwnd.0 as isize, std::sync::atomic::Ordering::SeqCst);

            let mut gamma = GammaLutEngine::new();
            let mut mag = MagnificationEngine::new();
            let mut overlays: HashMap<String, OverlayEntry> = HashMap::new();
            let mut zorder_timer_active = false;
            let mut gamma_timer_active = false;

            let drain_commands = |gamma: &mut GammaLutEngine,
                                  mag: &mut MagnificationEngine,
                                  overlays: &mut HashMap<String, OverlayEntry>,
                                  zorder_timer_active: &mut bool,
                                  gamma_timer_active: &mut bool|
             -> bool {
                // Coalesce burst Sync commands during 60fps+ slider drags into the latest frame.
                let mut pending_sync: Option<(Vec<OverlayTarget>, bool)> = None;
                let mut clear_requested = false;
                let mut shutdown_requested = false;

                while let Ok(cmd) = rx.try_recv() {
                    match cmd {
                        OverlayCommand::Sync {
                            targets,
                            exclude_from_capture,
                        } => {
                            clear_requested = false;
                            pending_sync = Some((targets, exclude_from_capture));
                        }
                        OverlayCommand::ClearAll => {
                            pending_sync = None;
                            clear_requested = true;
                        }
                        OverlayCommand::Shutdown => {
                            shutdown_requested = true;
                            break;
                        }
                    }
                }

                if shutdown_requested {
                    return true;
                }

                if clear_requested {
                    gamma.restore_all();
                    mag.restore_and_uninit();
                    for entry in overlays.values_mut() {
                        entry.alpha = 0;
                        let hwnd = HWND(entry.hwnd as *mut core::ffi::c_void);
                        let _ = ShowWindow(hwnd, SW_HIDE);
                    }
                    update_timers(
                        coord_hwnd,
                        gamma,
                        overlays,
                        zorder_timer_active,
                        gamma_timer_active,
                    );
                } else if let Some((targets, exclude_from_capture)) = pending_sync {
                    apply_sync(
                        gamma,
                        mag,
                        overlays,
                        &targets,
                        exclude_from_capture,
                        &class_utf16,
                        hinstance.into(),
                    );
                    update_timers(
                        coord_hwnd,
                        gamma,
                        overlays,
                        zorder_timer_active,
                        gamma_timer_active,
                    );
                }

                false
            };

            if drain_commands(
                &mut gamma,
                &mut mag,
                &mut overlays,
                &mut zorder_timer_active,
                &mut gamma_timer_active,
            ) {
                destroy_all(&mut gamma, &mut mag, &mut overlays, coord_hwnd);
                return;
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                if msg.message == WM_APP_PROCESS_CMD {
                    if drain_commands(
                        &mut gamma,
                        &mut mag,
                        &mut overlays,
                        &mut zorder_timer_active,
                        &mut gamma_timer_active,
                    ) {
                        destroy_all(&mut gamma, &mut mag, &mut overlays, coord_hwnd);
                        break;
                    }
                    continue;
                }
                if msg.message == WM_TIMER && msg.wParam.0 == ZORDER_TIMER_ID {
                    maintain_zorder(&overlays);
                    continue;
                }
                if msg.message == WM_TIMER && msg.wParam.0 == GAMMA_GUARD_TIMER_ID {
                    gamma.verify_and_reapply();
                    continue;
                }
                if msg.message == WM_DESTROY && msg.hwnd == coord_hwnd {
                    PostQuitMessage(0);
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });

        Self {
            tx,
            wake_hwnd,
            join: Some(join),
        }
    }

    pub fn sync(
        &self,
        targets: Vec<OverlayTarget>,
        exclude_from_capture: bool,
        _exempt_hwnds: Vec<isize>,
    ) {
        let _ = self.tx.send(OverlayCommand::Sync {
            targets,
            exclude_from_capture,
        });
        self.wake();
    }

    /// Kept for API compatibility; under the GPU LUT + DWM color-matrix engine, the controller's
    /// own popover dims consistently with the rest of the desktop rather than glowing above it.
    pub fn update_exempt_hwnds(&self, _exempt_hwnds: Vec<isize>) {}

    pub fn clear_all(&self) {
        let _ = self.tx.send(OverlayCommand::ClearAll);
        self.wake();
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(OverlayCommand::Shutdown);
        self.wake();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }

    fn wake(&self) {
        let raw = self.wake_hwnd.load(std::sync::atomic::Ordering::SeqCst);
        if raw != 0 {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_PROCESS_CMD, WPARAM(0), LPARAM(0));
            }
        }
    }
}

impl Drop for OverlayManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}

unsafe fn apply_sync(
    gamma: &mut GammaLutEngine,
    mag: &mut MagnificationEngine,
    overlays: &mut HashMap<String, OverlayEntry>,
    targets: &[OverlayTarget],
    exclude_from_capture: bool,
    class_utf16: &[u16],
    hinstance: windows::Win32::Foundation::HINSTANCE,
) {
    let active_ids: HashSet<&str> = targets.iter().map(|t| t.monitor_id.as_str()).collect();
    overlays.retain(|id, entry| {
        if active_ids.contains(id.as_str()) {
            true
        } else {
            let hwnd = HWND(entry.hwnd as *mut core::ffi::c_void);
            let _ = DestroyWindow(hwnd);
            false
        }
    });

    let active_gdi: HashSet<&str> = targets
        .iter()
        .map(|t| t.gdi_name.as_str())
        .filter(|s| !s.is_empty())
        .collect();
    gamma.retain_monitors(&active_gdi);

    // Tier 1: Apply per-monitor GPU LUT dimming first.
    let mut residuals_after_gamma: Vec<f64> = Vec::with_capacity(targets.len());
    let mut any_real_monitor = false;
    for target in targets {
        let valid_rect = target.rect.width() > 0 && target.rect.height() > 0;
        if !target.gdi_name.is_empty() {
            any_real_monitor = true;
        }
        let desired_t = if valid_rect {
            transmittance_from_alpha(target.alpha)
        } else {
            1.0
        };
        let applied_gamma = gamma.apply_monitor(&target.gdi_name, desired_t);
        let residual = (desired_t / applied_gamma).clamp(MIN_TRANSMITTANCE, 1.0);
        residuals_after_gamma.push(residual);
    }

    // Tier 2: Apply desktop-wide DWM Magnification color matrix for shared residual dimming
    // (only when targeting real displays; synthetic empty-GDI targets test Tier 3 directly).
    let (desired_mag, _) = compute_mag_and_residuals(&residuals_after_gamma);
    let applied_mag = if any_real_monitor {
        mag.apply_scale(desired_mag)
    } else {
        mag.restore_and_uninit();
        1.0
    };

    // Tier 3: Only materialize click-through fallback overlay windows if a residual remains
    // (e.g., asymmetric multi-monitor deep dim >50% while another monitor stays at 100%).
    for (target, residual_after_gamma) in targets.iter().zip(residuals_after_gamma.iter()) {
        let remaining = (*residual_after_gamma / applied_mag).clamp(MIN_TRANSMITTANCE, 1.0);
        let fallback_alpha = if remaining >= 0.992
            || target.alpha == 0
            || target.rect.width() <= 0
            || target.rect.height() <= 0
        {
            0
        } else {
            ((1.0 - remaining) * 255.0).round().clamp(1.0, 230.0) as u8
        };

        if fallback_alpha == 0 {
            if let Some(existing) = overlays.get_mut(&target.monitor_id) {
                if existing.alpha != 0 {
                    existing.alpha = 0;
                    let hwnd = HWND(existing.hwnd as *mut core::ffi::c_void);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            }
            continue;
        }

        let entry = match overlays.get_mut(&target.monitor_id) {
            Some(e) => e,
            None => {
                let Ok(hwnd) = CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOPMOST
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE,
                    PCWSTR(class_utf16.as_ptr()),
                    PCWSTR(class_utf16.as_ptr()),
                    WS_POPUP,
                    target.rect.left,
                    target.rect.top,
                    target.rect.width(),
                    target.rect.height(),
                    None,
                    None,
                    Some(hinstance),
                    None,
                ) else {
                    continue;
                };

                let affinity = if exclude_from_capture {
                    WDA_EXCLUDEFROMCAPTURE
                } else {
                    WDA_NONE
                };
                let _ = SetWindowDisplayAffinity(hwnd, affinity);
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), fallback_alpha, LWA_ALPHA);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    target.rect.left,
                    target.rect.top,
                    target.rect.width(),
                    target.rect.height(),
                    SWP_NOACTIVATE,
                );
                let _ = ShowWindow(hwnd, SW_SHOWNA);

                overlays.insert(
                    target.monitor_id.clone(),
                    OverlayEntry {
                        hwnd: hwnd.0 as isize,
                        rect: target.rect,
                        alpha: fallback_alpha,
                        exclude_from_capture,
                    },
                );
                continue;
            }
        };

        let hwnd = HWND(entry.hwnd as *mut core::ffi::c_void);
        if entry.exclude_from_capture != exclude_from_capture {
            let affinity = if exclude_from_capture {
                WDA_EXCLUDEFROMCAPTURE
            } else {
                WDA_NONE
            };
            let _ = SetWindowDisplayAffinity(hwnd, affinity);
            entry.exclude_from_capture = exclude_from_capture;
        }

        let rect_changed = entry.rect != target.rect;
        let was_hidden = entry.alpha == 0;
        if entry.alpha != fallback_alpha {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), fallback_alpha, LWA_ALPHA);
            entry.alpha = fallback_alpha;
        }

        if rect_changed || was_hidden {
            entry.rect = target.rect;
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                target.rect.left,
                target.rect.top,
                target.rect.width(),
                target.rect.height(),
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
    }
}

unsafe fn maintain_zorder(overlays: &HashMap<String, OverlayEntry>) {
    for entry in overlays.values() {
        if entry.alpha > 0 {
            let hwnd = HWND(entry.hwnd as *mut core::ffi::c_void);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                entry.rect.left,
                entry.rect.top,
                entry.rect.width(),
                entry.rect.height(),
                SWP_NOACTIVATE,
            );
        }
    }
}

unsafe fn update_timers(
    coord_hwnd: HWND,
    gamma: &GammaLutEngine,
    overlays: &HashMap<String, OverlayEntry>,
    zorder_timer_active: &mut bool,
    gamma_timer_active: &mut bool,
) {
    let any_overlay = overlays.values().any(|e| e.alpha > 0);
    if any_overlay && !*zorder_timer_active {
        let _ = SetTimer(Some(coord_hwnd), ZORDER_TIMER_ID, ZORDER_TICK_MS, None);
        *zorder_timer_active = true;
    } else if !any_overlay && *zorder_timer_active {
        let _ = KillTimer(Some(coord_hwnd), ZORDER_TIMER_ID);
        *zorder_timer_active = false;
    }

    let any_gamma = gamma.has_active();
    if any_gamma && !*gamma_timer_active {
        let _ = SetTimer(
            Some(coord_hwnd),
            GAMMA_GUARD_TIMER_ID,
            GAMMA_GUARD_TICK_MS,
            None,
        );
        *gamma_timer_active = true;
    } else if !any_gamma && *gamma_timer_active {
        let _ = KillTimer(Some(coord_hwnd), GAMMA_GUARD_TIMER_ID);
        *gamma_timer_active = false;
    }
}

unsafe fn destroy_all(
    gamma: &mut GammaLutEngine,
    mag: &mut MagnificationEngine,
    overlays: &mut HashMap<String, OverlayEntry>,
    coord_hwnd: HWND,
) {
    let _ = KillTimer(Some(coord_hwnd), ZORDER_TIMER_ID);
    let _ = KillTimer(Some(coord_hwnd), GAMMA_GUARD_TIMER_ID);
    gamma.restore_all();
    mag.shutdown();
    for (_, entry) in overlays.drain() {
        let hwnd = HWND(entry.hwnd as *mut core::ffi::c_void);
        let _ = DestroyWindow(hwnd);
    }
    let _ = DestroyWindow(coord_hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_monitor_uses_zero_fallback_overlay_even_at_deep_dim() {
        // Simulates single monitor at 90% software dim (T=0.10): gamma hits 0.505 -> residual ~0.198
        let (mag, overlays) = compute_mag_and_residuals(&[0.10 / 0.505]);
        assert!((mag - (0.10 / 0.505)).abs() < 0.001);
        assert_eq!(overlays, vec![0]);
    }

    #[test]
    fn multi_monitor_linked_or_moderate_dim_uses_zero_overlay() {
        // Two monitors both at 65% transmittance handled fully by Tier 1 gamma (residual = 1.0)
        let (mag, overlays) = compute_mag_and_residuals(&[1.0, 1.0]);
        assert_eq!(mag, 1.0);
        assert_eq!(overlays, vec![0, 0]);

        // Two monitors both deeply dimmed to 20% (residual = 0.20 / 0.505)
        let r = 0.20 / 0.505;
        let (mag2, overlays2) = compute_mag_and_residuals(&[r, r]);
        assert!((mag2 - r).abs() < 0.001);
        assert_eq!(overlays2, vec![0, 0]);
    }

    #[test]
    fn asymmetric_multi_monitor_never_overdims_bright_monitor() {
        // Monitor 1 deeply dimmed (residual 0.40 after gamma), Monitor 2 untouched (residual 1.0)
        let (mag, overlays) = compute_mag_and_residuals(&[0.40, 1.0]);
        assert_eq!(mag, 1.0);
        assert!(overlays[0] > 140 && overlays[0] < 165);
        assert_eq!(overlays[1], 0);
    }

    #[test]
    fn baseline_plausibility_rejects_dimmed_ramp() {
        let id = GammaRamp::identity();
        assert!(id.is_plausible_baseline());
        assert!(!id.scaled(0.50).is_plausible_baseline());
    }
}
