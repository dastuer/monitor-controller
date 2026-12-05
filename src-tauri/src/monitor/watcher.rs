use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::core::{GUID, PCWSTR};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    RegisterPowerSettingNotification, UnregisterPowerSettingNotification, HPOWERNOTIFY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, KillTimer, PostMessageW, RegisterClassW, SetTimer, SetWindowLongPtrW,
    TranslateMessage, CS_HREDRAW, CS_VREDRAW, DEVICE_NOTIFY_WINDOW_HANDLE, GWLP_USERDATA,
    HWND_TOP, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, PBT_POWERSETTINGCHANGE, WM_CLOSE,
    WM_DEVICECHANGE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NCCREATE, WM_POWERBROADCAST,
    WM_SETTINGCHANGE, WM_TIMER, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

const WM_APP_SHUTDOWN: u32 = 0x8001;
const DEBOUNCE_TIMER_ID: usize = 1;
const DEBOUNCE_MS: u32 = 800;
const DBT_DEVNODES_CHANGED: usize = 0x0007;

/// GUID_CONSOLE_DISPLAY_STATE: {6FE69556-704A-47A0-8F24-C28D936FDA47}
const GUID_CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
/// GUID_MONITOR_POWER_ON: {02731015-4510-4526-99E6-E5A17EBD1AEA}
const GUID_MONITOR_POWER_ON: GUID = GUID::from_u128(0x02731015_4510_4526_99e6_e5a17ebd1aea);

struct WatcherContext {
    on_topology_changed: Box<dyn Fn() + Send + 'static>,
    last_emit: Instant,
    power_handles: Vec<HPOWERNOTIFY>,
}

unsafe extern "system" fn watcher_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }

    match msg {
        WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
            let _ = SetTimer(Some(hwnd), DEBOUNCE_TIMER_ID, DEBOUNCE_MS, None);
            LRESULT(0)
        }
        WM_DEVICECHANGE => {
            if wparam.0 == DBT_DEVNODES_CHANGED {
                let _ = SetTimer(Some(hwnd), DEBOUNCE_TIMER_ID, DEBOUNCE_MS, None);
            }
            LRESULT(1)
        }
        WM_POWERBROADCAST => {
            let event = wparam.0 as u32;
            if event == PBT_APMRESUMEAUTOMATIC
                || event == PBT_POWERSETTINGCHANGE
                || event == PBT_APMSUSPEND
            {
                let _ = SetTimer(Some(hwnd), DEBOUNCE_TIMER_ID, DEBOUNCE_MS, None);
            }
            LRESULT(1)
        }
        WM_TIMER if wparam.0 == DEBOUNCE_TIMER_ID => {
            let _ = KillTimer(Some(hwnd), DEBOUNCE_TIMER_ID);
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WatcherContext;
            if !ptr.is_null() {
                let ctx = &mut *ptr;
                if ctx.last_emit.elapsed() >= Duration::from_millis(300) {
                    ctx.last_emit = Instant::now();
                    (ctx.on_topology_changed)();
                }
            }
            LRESULT(0)
        }
        WM_APP_SHUTDOWN | WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_DESTROY => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WatcherContext;
            if !ptr.is_null() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let mut ctx = Box::from_raw(ptr);
                for h in ctx.power_handles.drain(..) {
                    let _ = UnregisterPowerSettingNotification(h);
                }
                drop(ctx);
            }
            windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Hidden top-level Win32 listener window capturing `WM_DISPLAYCHANGE`, `WM_DEVICECHANGE`,
/// `WM_POWERBROADCAST`, and Windows 11 display power state notifications.
pub struct DisplayTopologyWatcher {
    hwnd: Arc<std::sync::atomic::AtomicIsize>,
    stopped: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl DisplayTopologyWatcher {
    pub fn start<F>(on_topology_changed: F) -> Self
    where
        F: Fn() + Send + 'static,
    {
        let hwnd_slot = Arc::new(std::sync::atomic::AtomicIsize::new(0));
        let stopped = Arc::new(AtomicBool::new(false));
        let hwnd_clone = Arc::clone(&hwnd_slot);
        let stopped_clone = Arc::clone(&stopped);

        let join = thread::spawn(move || unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            let class_name: Vec<u16> = "MonitorControllerTopologyWatcher\0"
                .encode_utf16()
                .collect();

            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(watcher_wnd_proc),
                hInstance: hinstance.into(),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);

            let ctx = Box::new(WatcherContext {
                on_topology_changed: Box::new(on_topology_changed),
                last_emit: Instant::now() - Duration::from_secs(2),
                power_handles: Vec::new(),
            });
            let ctx_ptr = Box::into_raw(ctx);

            let Ok(hwnd) = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class_name.as_ptr()),
                PCWSTR(class_name.as_ptr()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance.into()),
                Some(ctx_ptr as *const core::ffi::c_void),
            ) else {
                drop(Box::from_raw(ctx_ptr));
                return;
            };

            // Register for Windows 11 display power-off / wake notifications so HDMI monitors
            // coming out of standby automatically re-probe DDC/CI.
            let h_recipient = HANDLE(hwnd.0);
            if !ctx_ptr.is_null() {
                let ctx_mut = &mut *ctx_ptr;
                if let Ok(h1) = RegisterPowerSettingNotification(
                    h_recipient,
                    &GUID_CONSOLE_DISPLAY_STATE,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                ) {
                    ctx_mut.power_handles.push(h1);
                }
                if let Ok(h2) = RegisterPowerSettingNotification(
                    h_recipient,
                    &GUID_MONITOR_POWER_ON,
                    DEVICE_NOTIFY_WINDOW_HANDLE,
                ) {
                    ctx_mut.power_handles.push(h2);
                }
            }

            let _ = HWND_TOP;
            hwnd_clone.store(hwnd.0 as isize, Ordering::SeqCst);
            if stopped_clone.load(Ordering::SeqCst) {
                let _ = PostMessageW(Some(hwnd), WM_APP_SHUTDOWN, WPARAM(0), LPARAM(0));
            }

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });

        Self {
            hwnd: hwnd_slot,
            stopped,
            join: Some(join),
        }
    }

    pub fn shutdown(&mut self) {
        self.stopped.store(true, Ordering::SeqCst);
        let raw = self.hwnd.swap(0, Ordering::SeqCst);
        if raw != 0 {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_SHUTDOWN, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for DisplayTopologyWatcher {
    fn drop(&mut self) {
        self.shutdown();
    }
}
