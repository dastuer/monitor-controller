use monitor_controller_lib::audio::wasapi::WasapiService;
use monitor_controller_lib::brightness::overlay::{OverlayManager, OverlayTarget};
use monitor_controller_lib::models::MonitorRect;
use monitor_controller_lib::monitor::ddc::PhysicalMonitorHandle;
use monitor_controller_lib::monitor::discover_monitors;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetWindowThreadProcessId, IsWindowVisible,
};

#[test]
fn win32_display_discovery_wasapi_and_overlay_lifecycle_smoke() {
    // 1. Live Windows display discovery
    let monitors = discover_monitors();
    assert!(
        !monitors.is_empty(),
        "Expected at least one active monitor in current Windows session"
    );
    for m in &monitors {
        assert!(!m.id.is_empty());
        assert!(!m.name.is_empty());
        assert!(m.rect.width() > 0 && m.rect.height() > 0);
        println!(
            "Discovered monitor: id={} name={} gdi={} conn={:?} hmon=0x{:x} rect={:?}",
            m.id, m.name, m.gdi_name, m.connection, m.hmonitor, m.rect
        );
        let opened = PhysicalMonitorHandle::open(m.hmonitor);
        println!("  PhysicalMonitorHandle::open -> is_some={}", opened.is_some());
        if let Some(ref h) = opened {
            let probe = h.probe();
            println!("  DDC probe -> {:?}", probe);
        }
    }

    // 2. Live WASAPI COM endpoint enumeration
    let mut wasapi = WasapiService::spawn(|| {});
    std::thread::sleep(Duration::from_millis(250));
    let endpoints = wasapi.endpoints();
    println!("Discovered {} WASAPI audio endpoints:", endpoints.len());
    for ep in &endpoints {
        println!(
            "  - {} (hdmi_audio={}, default={}, vol={}, muted={})",
            ep.friendly_name, ep.is_hdmi_display_audio, ep.is_default, ep.volume, ep.muted
        );
    }
    wasapi.shutdown();

    let class_utf16: Vec<u16> = "MonitorControllerDimOverlay\0".encode_utf16().collect();
    let current_pid = unsafe { GetCurrentProcessId() };

    let count_own_overlays = |only_visible: bool| -> usize {
        let mut count = 0;
        let mut cursor = None;
        unsafe {
            for _ in 0..32 {
                let hwnd = FindWindowExW(
                    None,
                    cursor,
                    PCWSTR(class_utf16.as_ptr()),
                    PCWSTR::null(),
                )
                .unwrap_or_default();
                if hwnd.0.is_null() {
                    break;
                }
                let mut pid = 0u32;
                let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
                if pid == current_pid && (!only_visible || IsWindowVisible(hwnd).as_bool()) {
                    count += 1;
                }
                cursor = Some(hwnd);
            }
        }
        count
    };

    // 3a. Live Tier 1 (GPU LUT) + Tier 2 (DWM Magnification) on real monitor:
    //     should achieve dimming with ZERO fallback overlay windows.
    let mut overlays = OverlayManager::spawn();
    let real_mon = &monitors[0];
    overlays.sync(
        vec![OverlayTarget {
            monitor_id: real_mon.id.clone(),
            gdi_name: real_mon.gdi_name.clone(),
            rect: real_mon.rect,
            alpha: 5, // Barely perceptible 2% dim for non-intrusive smoke test
        }],
        true,
        Vec::new(),
    );
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(
        count_own_overlays(true),
        0,
        "Real monitor dimming should be handled by GPU LUT / DWM Magnification with zero overlay HWND"
    );

    overlays.clear_all();
    std::thread::sleep(Duration::from_millis(80));

    // 3b. Live Tier 3 fallback overlay path (synthetic monitor without GDI device)
    let test_rect = MonitorRect {
        left: 0,
        top: 0,
        right: 32,
        bottom: 32,
    };
    overlays.sync(
        vec![OverlayTarget {
            monitor_id: "smoke-test-monitor".to_string(),
            gdi_name: String::new(),
            rect: test_rect,
            alpha: 32,
        }],
        true,
        Vec::new(),
    );
    std::thread::sleep(Duration::from_millis(120));

    assert!(
        count_own_overlays(true) > 0,
        "Expected visible click-through fallback overlay HWND belonging to test process"
    );

    overlays.clear_all();
    overlays.shutdown();
    std::thread::sleep(Duration::from_millis(80));

    assert_eq!(
        count_own_overlays(false),
        0,
        "Overlay windows belonging to test process should be destroyed after shutdown"
    );
}
