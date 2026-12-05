pub mod audio;
pub mod autostart;
pub mod brightness;
pub mod commands;
pub mod config;
pub mod controller;
pub mod hotkeys;
pub mod i18n;
pub mod models;
pub mod monitor;

use controller::AppController;
use models::{AppLanguage, MonitorRect};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::menu::{
    CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItem, MenuItemBuilder, PredefinedMenuItem,
};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Rect, RunEvent, Size,
    WebviewWindow, WindowEvent, Wry,
};

pub struct TrayMenuHandles {
    pub item_show: MenuItem<Wry>,
    pub item_refresh: MenuItem<Wry>,
    pub item_restore: MenuItem<Wry>,
    pub item_autostart: CheckMenuItem<Wry>,
    pub item_settings: MenuItem<Wry>,
    pub item_quit: MenuItem<Wry>,
}

pub fn sync_tray_ui(app: &AppHandle, lang: AppLanguage, autostart: bool) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let strings = i18n::tray_strings(lang);
        if let Some(handles) = app_handle.try_state::<TrayMenuHandles>() {
            let _ = handles.item_show.set_text(strings.show);
            let _ = handles.item_refresh.set_text(strings.refresh);
            let _ = handles.item_restore.set_text(strings.restore);
            let _ = handles.item_autostart.set_text(strings.autostart);
            let _ = handles.item_autostart.set_checked(autostart);
            let _ = handles.item_settings.set_text(strings.settings);
            let _ = handles.item_quit.set_text(strings.quit);
        }
        if let Some(tray) = app_handle.tray_by_id("main-tray") {
            let _ = tray.set_tooltip(Some(strings.tooltip));
        }
    });
}
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMSBT_NONE, DWMWA_BORDER_COLOR, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONULL,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

static LAST_BLUR_HIDE_MS: AtomicI64 = AtomicI64::new(0);
static PIN_OPEN: AtomicBool = AtomicBool::new(false);
static LAST_TRAY_RECT: Mutex<Option<Rect>> = Mutex::new(None);
static LAST_POPOVER_HEIGHT_LOGICAL: Mutex<f64> = Mutex::new(156.0);
static LAST_APPLIED_SCALE_MILLIS: AtomicU32 = AtomicU32::new(0);
static NEEDS_POST_SHOW_REFLOW: AtomicBool = AtomicBool::new(false);

const POPOVER_WIDTH_LOGICAL: f64 = 316.0;
const POPOVER_MIN_HEIGHT_LOGICAL: f64 = 112.0;
const POPOVER_MAX_HEIGHT_LOGICAL: f64 = 560.0;
const OSD_WIDTH_LOGICAL: f64 = 292.0;
const OSD_HEIGHT_LOGICAL: f64 = 88.0;
// Win32 COLORREF (0x00BBGGRR) for subtle crisp graphite rim #383f4a.
const POPOVER_BORDER_COLORREF: u32 = 0x004A3F38;

pub fn set_popover_pinned_state(pinned: bool) {
    PIN_OPEN.store(pinned, Ordering::SeqCst);
}

pub fn on_display_topology_changed(app: &AppHandle) {
    // Discard stale tray icon rect from previous resolution/scaling and force a full
    // WebView2 DPI/size reflow on the next show (or immediately if visible).
    *LAST_TRAY_RECT.lock() = None;
    LAST_APPLIED_SCALE_MILLIS.store(u32::MAX, Ordering::SeqCst);
    NEEDS_POST_SHOW_REFLOW.store(true, Ordering::SeqCst);

    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(osd) = app_handle.get_webview_window("osd") {
            apply_win11_popover_style(&osd);
            let _ = osd.set_zoom(1.0);
        }
        if let Some(main_win) = app_handle.get_webview_window("main") {
            apply_win11_popover_style(&main_win);
            let _ = main_win.set_zoom(1.0);
            if main_win.is_visible().unwrap_or(false) {
                let h = *LAST_POPOVER_HEIGHT_LOGICAL.lock();
                sync_popover_geometry(&main_win, None, h, true);
                let _ = main_win.emit("popover-shown", ());
            }
        }
    });
}

pub fn resize_popover_height(app: &AppHandle, logical_height: f64) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if !logical_height.is_finite() {
        return;
    }
    let clamped = logical_height
        .ceil()
        .clamp(POPOVER_MIN_HEIGHT_LOGICAL, POPOVER_MAX_HEIGHT_LOGICAL);
    *LAST_POPOVER_HEIGHT_LOGICAL.lock() = clamped;

    let rect = LAST_TRAY_RECT.lock().clone();
    sync_popover_geometry(&win, rect, clamped, false);
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn apply_win11_popover_style(win: &WebviewWindow) {
    if let Ok(hwnd_raw) = win.hwnd() {
        let hwnd = HWND(hwnd_raw.0);
        unsafe {
            let dark: i32 = 1;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let corner = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &corner as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&corner) as u32,
            );
            // Disable milky Win11 Acrylic backdrop so the deep dark obsidian surface stays
            // crisp and high-contrast on light and dark backgrounds alike.
            let backdrop = DWMSBT_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&backdrop) as u32,
            );
            let border = POPOVER_BORDER_COLORREF;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                &border as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&border) as u32,
            );
        }
    }
}

fn query_monitor_metrics(pt: POINT, fallback_scale: f64) -> Option<(MONITORINFO, f64)> {
    unsafe {
        let hm = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hm, &mut mi).as_bool() {
            return None;
        }
        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        let scale = if GetDpiForMonitor(hm, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
            && dpi_x >= 96
        {
            (dpi_x as f64 / 96.0).clamp(1.0, 4.0)
        } else {
            fallback_scale.clamp(1.0, 4.0)
        };
        Some((mi, scale))
    }
}

fn compute_anchor_position(
    work: windows::Win32::Foundation::RECT,
    mon: windows::Win32::Foundation::RECT,
    tray_bounds: Option<(i32, i32, i32, i32)>,
    win_w: i32,
    win_h: i32,
    margin: i32,
) -> (i32, i32) {
    let raw_x = match tray_bounds {
        Some((tx, _, tw, _)) => tx + tw / 2 - win_w / 2,
        None => work.right - win_w - margin,
    };
    let x = raw_x.clamp(work.left + margin, (work.right - win_w - margin).max(work.left));

    let y = if work.top > mon.top {
        // Top taskbar: sit directly below the tray icon.
        match tray_bounds {
            Some((_, ty, _, th)) if ty < work.top => (ty + th + margin).max(work.top + margin),
            _ => work.top + margin,
        }
    } else {
        // Default bottom taskbar (or side taskbar): sit directly above tray / work area bottom.
        match tray_bounds {
            Some((_, ty, _, _)) if ty >= work.bottom => (ty - win_h - margin)
                .min(work.bottom - win_h - margin)
                .max(work.top + margin),
            _ => (work.bottom - win_h - margin).max(work.top + margin),
        }
    };

    (x, y)
}

fn sync_popover_geometry(
    win: &WebviewWindow,
    tray_rect: Option<Rect>,
    logical_height: f64,
    force_reflow: bool,
) {
    let mut cursor_pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut cursor_pt);
    }

    let fallback_scale = win.scale_factor().unwrap_or(1.0);
    let cursor_scale = query_monitor_metrics(cursor_pt, fallback_scale)
        .map(|(_, s)| s)
        .unwrap_or(fallback_scale);

    // Validate tray_rect against active desktop geometry so stale coordinates from an old
    // resolution or DPI scale never pull the popover off-screen.
    let valid_tray_bounds = tray_rect.and_then(|rect| {
        let pos = rect.position.to_physical::<i32>(cursor_scale);
        let sz = rect.size.to_physical::<i32>(cursor_scale);
        if sz.width <= 0 || sz.height <= 0 {
            return None;
        }
        let center = POINT {
            x: pos.x + sz.width / 2,
            y: pos.y + sz.height / 2,
        };
        let on_active_monitor = unsafe { !MonitorFromPoint(center, MONITOR_DEFAULTTONULL).is_invalid() };
        if on_active_monitor {
            Some((pos.x, pos.y, sz.width, sz.height))
        } else {
            None
        }
    });

    let query_pt = match valid_tray_bounds {
        Some((tx, ty, tw, th)) => POINT {
            x: tx + tw / 2,
            y: ty + th / 2,
        },
        None => cursor_pt,
    };

    let Some((mi, scale)) = query_monitor_metrics(query_pt, fallback_scale) else {
        return;
    };

    let work = mi.rcWork;
    let mon = mi.rcMonitor;
    let work_h_logical = ((work.bottom - work.top).max(160) as f64) / scale;
    let max_logical_h =
        (work_h_logical - 24.0).clamp(POPOVER_MIN_HEIGHT_LOGICAL, POPOVER_MAX_HEIGHT_LOGICAL);
    let clamped_logical_h = logical_height
        .ceil()
        .clamp(POPOVER_MIN_HEIGHT_LOGICAL, max_logical_h);

    let phys_w = (POPOVER_WIDTH_LOGICAL * scale).round().max(1.0) as u32;
    let phys_h = (clamped_logical_h * scale).round().max(1.0) as u32;
    let margin = (8.0 * scale).round() as i32;

    let (x, y) =
        compute_anchor_position(work, mon, valid_tray_bounds, phys_w as i32, phys_h as i32, margin);

    let scale_millis = (scale * 1000.0).round() as u32;
    let prev_scale = LAST_APPLIED_SCALE_MILLIS.swap(scale_millis, Ordering::SeqCst);
    let scale_changed = prev_scale != 0 && prev_scale != scale_millis;
    if scale_changed {
        NEEDS_POST_SHOW_REFLOW.store(true, Ordering::SeqCst);
    }

    // 1. Move onto the target monitor first so the HWND adopts that monitor's live DPI.
    let _ = win.set_position(Position::Physical(PhysicalPosition { x, y }));

    // 2. When DPI/resolution changed or on fresh open, reset WebView2 zoom & force a WM_SIZE
    //    pass so WebView2's controller bounds and devicePixelRatio repaint cleanly.
    if scale_changed || force_reflow {
        let _ = win.set_zoom(1.0);
        apply_win11_popover_style(win);
        if force_reflow || scale_changed {
            if let Ok(cur) = win.outer_size() {
                if cur.width == phys_w && cur.height == phys_h {
                    let _ = win.set_size(Size::Physical(PhysicalSize {
                        width: phys_w,
                        height: phys_h.saturating_add(1),
                    }));
                }
            }
        }
    }

    // 3. Apply exact target physical size and re-anchor using the actual applied outer size.
    let _ = win.set_size(Size::Physical(PhysicalSize {
        width: phys_w,
        height: phys_h,
    }));

    let (final_w, final_h) = win
        .outer_size()
        .map(|s| (s.width as i32, s.height as i32))
        .unwrap_or((phys_w as i32, phys_h as i32));
    let (final_x, final_y) =
        compute_anchor_position(work, mon, valid_tray_bounds, final_w, final_h, margin);
    let _ = win.set_position(Position::Physical(PhysicalPosition {
        x: final_x,
        y: final_y,
    }));
}

pub fn sync_osd_geometry(osd: &WebviewWindow, monitor_rect: MonitorRect) {
    let query_pt = if monitor_rect.width() > 0 && monitor_rect.height() > 0 {
        POINT {
            x: monitor_rect.left + monitor_rect.width() / 2,
            y: monitor_rect.top + monitor_rect.height() / 2,
        }
    } else {
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        pt
    };

    let fallback_scale = osd.scale_factor().unwrap_or(1.0);
    let Some((mi, scale)) = query_monitor_metrics(query_pt, fallback_scale) else {
        return;
    };

    let phys_w = (OSD_WIDTH_LOGICAL * scale).round().max(1.0) as u32;
    let phys_h = (OSD_HEIGHT_LOGICAL * scale).round().max(1.0) as u32;
    let bottom_offset = (96.0 * scale).round() as i32;
    let work = mi.rcWork;
    let x = work.left + ((work.right - work.left) - phys_w as i32) / 2;
    let y = (work.bottom - phys_h as i32 - bottom_offset).max(work.top + 16);

    apply_win11_popover_style(osd);
    let _ = osd.set_zoom(1.0);
    let _ = osd.set_position(Position::Physical(PhysicalPosition { x, y }));
    let _ = osd.set_size(Size::Physical(PhysicalSize {
        width: phys_w,
        height: phys_h,
    }));
    let _ = osd.set_position(Position::Physical(PhysicalPosition { x, y }));
}

fn show_popover(app: &AppHandle, tray_rect: Option<Rect>, open_settings: bool) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if let Some(ref rect) = tray_rect {
        *LAST_TRAY_RECT.lock() = Some(rect.clone());
    }
    let effective_rect = tray_rect.or_else(|| LAST_TRAY_RECT.lock().clone());
    let last_h = *LAST_POPOVER_HEIGHT_LOGICAL.lock();

    sync_popover_geometry(&win, effective_rect.clone(), last_h, true);
    let _ = win.show();
    let _ = win.set_focus();
    // If desktop resolution or DPI changed while the popover was hidden, run one post-show
    // geometry reflow once the HWND is visible so WebView2 updates its viewport bounds reliably.
    if NEEDS_POST_SHOW_REFLOW.swap(false, Ordering::SeqCst) {
        sync_popover_geometry(&win, effective_rect, last_h, true);
    }
    let _ = win.emit("popover-shown", ());
    if open_settings {
        let _ = win.emit("open-settings", ());
    }
    if let Some(ctrl) = app.try_state::<Arc<AppController>>() {
        let exempt = collect_exempt_hwnds(app);
        ctrl.set_exempt_hwnds(exempt);
        ctrl.emit_snapshot();
        let ctrl_bg = Arc::clone(&ctrl);
        std::thread::spawn(move || {
            ctrl_bg.reprobe_software_only_monitors();
        });
    }
}

fn toggle_popover(app: &AppHandle, tray_rect: Option<Rect>) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if let Some(ref rect) = tray_rect {
        *LAST_TRAY_RECT.lock() = Some(rect.clone());
    }
    let visible = win.is_visible().unwrap_or(false);
    // Avoid re-opening immediately if clicking the tray icon just blurred and hid the popover.
    let just_blurred = now_ms() - LAST_BLUR_HIDE_MS.load(Ordering::SeqCst) < 350;
    if visible || just_blurred {
        let _ = win.hide();
    } else {
        show_popover(app, tray_rect, false);
    }
}

fn collect_exempt_hwnds(app: &AppHandle) -> Vec<isize> {
    let mut out = Vec::new();
    for label in ["main", "osd"] {
        if let Some(w) = app.get_webview_window(label) {
            if let Ok(h) = w.hwnd() {
                out.push(h.0 as isize);
            }
        }
    }
    out
}

pub fn run() {
    let show_on_start = std::env::args().any(|a| a == "--show");

    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        brightness::overlay::emergency_restore_gamma_ramps();
        prev_hook(info);
    }));

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_popover(app, None, false);
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            commands::get_snapshot,
            commands::refresh_displays,
            commands::set_brightness,
            commands::set_volume,
            commands::set_mute,
            commands::set_volume_engine,
            commands::update_settings,
            commands::emergency_restore_brightness,
            commands::hide_main_window,
            commands::set_popover_pinned,
            commands::resize_popover,
        ])
        .setup(move |app| {
            let app_handle = app.handle().clone();

            if let Some(main_win) = app.get_webview_window("main") {
                apply_win11_popover_style(&main_win);
            }
            if let Some(osd_win) = app.get_webview_window("osd") {
                apply_win11_popover_style(&osd_win);
            }

            let controller = AppController::new(app_handle.clone());
            controller.set_exempt_hwnds(collect_exempt_hwnds(&app_handle));
            app.manage(Arc::clone(&controller));

            // Tray context menu (initialized with persisted language).
            let initial_settings = controller.snapshot().settings;
            let initial_autostart = initial_settings.autostart;
            let tray_text = i18n::tray_strings(initial_settings.language);
            let item_show = MenuItemBuilder::with_id("show", tray_text.show).build(app)?;
            let item_refresh = MenuItemBuilder::with_id("refresh", tray_text.refresh).build(app)?;
            let item_restore = MenuItemBuilder::with_id("restore", tray_text.restore).build(app)?;
            let item_autostart = CheckMenuItemBuilder::with_id("autostart", tray_text.autostart)
                .checked(initial_autostart)
                .build(app)?;
            let item_settings =
                MenuItemBuilder::with_id("settings", tray_text.settings).build(app)?;
            let item_quit = MenuItemBuilder::with_id("quit", tray_text.quit).build(app)?;

            app.manage(TrayMenuHandles {
                item_show: item_show.clone(),
                item_refresh: item_refresh.clone(),
                item_restore: item_restore.clone(),
                item_autostart: item_autostart.clone(),
                item_settings: item_settings.clone(),
                item_quit: item_quit.clone(),
            });

            let menu = MenuBuilder::new(app)
                .item(&item_show)
                .item(&item_refresh)
                .item(&item_restore)
                .item(&PredefinedMenuItem::separator(app)?)
                .item(&item_autostart)
                .item(&item_settings)
                .item(&PredefinedMenuItem::separator(app)?)
                .item(&item_quit)
                .build()?;

            let tray_icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))
                .or_else(|_| tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png")))?;

            let autostart_menu_handle = item_autostart.clone();
            let _tray = TrayIconBuilder::with_id("main-tray")
                .icon(tray_icon)
                .tooltip(tray_text.tooltip)
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        toggle_popover(tray.app_handle(), Some(rect));
                    }
                })
                .on_menu_event(move |app, event| {
                    let id = event.id().as_ref();
                    let Some(ctrl) = app.try_state::<Arc<AppController>>() else {
                        return;
                    };
                    let ctrl = Arc::clone(&ctrl);
                    match id {
                        "show" => show_popover(app, None, false),
                        "settings" => show_popover(app, None, true),
                        "refresh" => {
                            std::thread::spawn(move || ctrl.refresh_monitors());
                        }
                        "restore" => {
                            std::thread::spawn(move || ctrl.emergency_restore_brightness());
                        }
                        "autostart" => {
                            let menu_c = autostart_menu_handle.clone();
                            std::thread::spawn(move || {
                                let mut s = ctrl.snapshot().settings;
                                s.autostart = !s.autostart;
                                let applied = ctrl.update_settings(s);
                                let _ = menu_c.set_checked(applied.autostart);
                            });
                        }
                        "quit" => {
                            ctrl.shutdown();
                            app.exit(0);
                        }
                        _ => {}
                    }
                })
                .build(app)?;

            // Auto-hide popover on focus loss (authentic tray flyout behavior).
            if let Some(main_win) = app.get_webview_window("main") {
                let win_clone = main_win.clone();
                main_win.on_window_event(move |event| match event {
                    WindowEvent::Focused(false) => {
                        if PIN_OPEN.load(Ordering::SeqCst) {
                            return;
                        }
                        let w = win_clone.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(80));
                            if !w.is_focused().unwrap_or(false) && w.is_visible().unwrap_or(false)
                            {
                                LAST_BLUR_HIDE_MS.store(now_ms(), Ordering::SeqCst);
                                let _ = w.hide();
                            }
                        });
                    }
                    WindowEvent::ScaleFactorChanged { .. } => {
                        *LAST_TRAY_RECT.lock() = None;
                        LAST_APPLIED_SCALE_MILLIS.store(u32::MAX, Ordering::SeqCst);
                        NEEDS_POST_SHOW_REFLOW.store(true, Ordering::SeqCst);
                        apply_win11_popover_style(&win_clone);
                        let _ = win_clone.set_zoom(1.0);
                        if win_clone.is_visible().unwrap_or(false) {
                            let h = *LAST_POPOVER_HEIGHT_LOGICAL.lock();
                            sync_popover_geometry(&win_clone, None, h, true);
                            let _ = win_clone.emit("popover-shown", ());
                        }
                    }
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        let _ = win_clone.hide();
                    }
                    _ => {}
                });
            }

            // Initialize monitors and global hotkeys off the setup thread.
            let init_app = app_handle.clone();
            let init_ctrl = Arc::clone(&controller);
            std::thread::spawn(move || {
                init_ctrl.refresh_monitors();
                let init_settings = init_ctrl.snapshot().settings;
                let statuses =
                    hotkeys::apply_hotkeys(&init_app, &init_settings.hotkeys, init_settings.language);
                init_ctrl.set_hotkey_statuses(statuses);
            });

            if show_on_start {
                let pop_app = app_handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(160));
                    let _ = pop_app.run_on_main_thread({
                        let a = pop_app.clone();
                        move || show_popover(&a, None, false)
                    });
                });
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Monitor Controller");

    app.run(|app_handle, event| {
        if let RunEvent::ExitRequested { .. } | RunEvent::Exit = event {
            if let Some(ctrl) = app_handle.try_state::<Arc<AppController>>() {
                ctrl.shutdown();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::compute_anchor_position;
    use windows::Win32::Foundation::RECT;

    #[test]
    fn anchors_and_clamps_popover_across_resolutions_and_scales() {
        let mon = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        // Normal bottom tray click near right edge -> stays clamped inside work area above taskbar.
        let (x, y) = compute_anchor_position(work, mon, Some((1840, 1032, 32, 48)), 474, 234, 12);
        assert_eq!(x, 1920 - 474 - 12);
        assert_eq!(y, 1032 - 234 - 12);

        // No tray rect (e.g. after resolution drop cleared stale rect) -> bottom-right work area.
        let (x2, y2) = compute_anchor_position(work, mon, None, 316, 156, 8);
        assert_eq!(x2, 1920 - 316 - 8);
        assert_eq!(y2, 1032 - 156 - 8);

        // Top taskbar case -> sits directly below top work-area edge.
        let top_work = RECT {
            left: 0,
            top: 48,
            right: 1920,
            bottom: 1080,
        };
        let (_, y3) = compute_anchor_position(top_work, mon, Some((1600, 0, 32, 48)), 316, 156, 8);
        assert_eq!(y3, 48 + 8);
    }
}
