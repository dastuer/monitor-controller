use crate::models::{ConnectionKind, MonitorRect};
use std::collections::HashMap;
use windows::core::BOOL;
use windows::Win32::Devices::Display::{
    DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes, QueryDisplayConfig,
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPONENT_VIDEO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPOSITE_VIDEO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_USB_TUNNEL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER, DISPLAYCONFIG_PATH_INFO,
    DISPLAYCONFIG_SOURCE_DEVICE_NAME, DISPLAYCONFIG_TARGET_DEVICE_NAME,
    DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY, QDC_ONLY_ACTIVE_PATHS,
};
use windows::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, LPARAM, RECT, WIN32_ERROR};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayDevicesW, EnumDisplayMonitors, GetMonitorInfoW, DISPLAY_DEVICEW, HDC, HMONITOR,
    MONITORINFO, MONITORINFOEXW,
};

const MONITORINFOF_PRIMARY: u32 = 1;

/// Raw Win32 display descriptor discovered during topology enumeration.
#[derive(Debug, Clone)]
pub struct DiscoveredMonitor {
    pub id: String,
    pub gdi_name: String,
    pub name: String,
    pub manufacturer: String,
    pub connection: ConnectionKind,
    pub is_primary: bool,
    pub rect: MonitorRect,
    pub hmonitor: isize,
    pub device_path: String,
}

#[derive(Debug, Clone)]
struct DisplayConfigTargetMeta {
    friendly_name: String,
    manufacturer: String,
    connection: ConnectionKind,
    device_path: String,
    edid_product_code: u16,
}

#[derive(Debug, Clone)]
struct GdiMonitorEntry {
    hmonitor: isize,
    gdi_name: String,
    rect: MonitorRect,
    is_primary: bool,
}

fn utf16_z_to_string(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end]).trim().to_string()
}

/// Decode a 3-letter PNP ID from EDID manufacturer bytes, handling both byte orders.
pub fn decode_edid_manufacturer(raw: u16) -> String {
    if raw == 0 {
        return String::new();
    }
    let try_decode = |val: u16| -> Option<String> {
        let c1 = ((val >> 10) & 0x1F) as u8;
        let c2 = ((val >> 5) & 0x1F) as u8;
        let c3 = (val & 0x1F) as u8;
        if (1..=26).contains(&c1) && (1..=26).contains(&c2) && (1..=26).contains(&c3) {
            let s = [b'A' + c1 - 1, b'A' + c2 - 1, b'A' + c3 - 1];
            Some(String::from_utf8_lossy(&s).to_string())
        } else {
            None
        }
    };
    // EDID stores manufacturer ID big-endian; Windows often passes the raw 16-bit LE read.
    try_decode(raw.swap_bytes())
        .or_else(|| try_decode(raw))
        .unwrap_or_default()
}

fn map_output_technology(
    tech: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY,
    device_path: &str,
) -> ConnectionKind {
    if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI {
        ConnectionKind::Hdmi
    } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_USB_TUNNEL {
        ConnectionKind::UsbC
    } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL {
        if device_path.to_ascii_lowercase().contains("usb") {
            ConnectionKind::UsbC
        } else {
            ConnectionKind::DisplayPort
        }
    } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL
        || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED
        || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS
    {
        ConnectionKind::Internal
    } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI {
        ConnectionKind::Dvi
    } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15 {
        ConnectionKind::Vga
    } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_VIRTUAL
        || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_MIRACAST
    {
        ConnectionKind::Virtual
    } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED {
        ConnectionKind::UsbC
    } else if tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPONENT_VIDEO
        || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_COMPOSITE_VIDEO
        || tech == DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER
    {
        if device_path.is_empty() || device_path.to_ascii_lowercase().contains("default_monitor") {
            ConnectionKind::Virtual
        } else {
            ConnectionKind::Other
        }
    } else {
        ConnectionKind::Other
    }
}

fn query_display_config_map() -> HashMap<String, DisplayConfigTargetMeta> {
    let mut map = HashMap::new();
    let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = Vec::new();
    let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = Vec::new();

    for _ in 0..4 {
        let mut path_count: u32 = 0;
        let mut mode_count: u32 = 0;
        let err = unsafe {
            GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut path_count, &mut mode_count)
        };
        if err != WIN32_ERROR(0) || path_count == 0 {
            return map;
        }
        paths.resize(path_count as usize, unsafe { std::mem::zeroed() });
        modes.resize(mode_count as usize, unsafe { std::mem::zeroed() });

        let qerr = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut path_count,
                paths.as_mut_ptr(),
                &mut mode_count,
                modes.as_mut_ptr(),
                None,
            )
        };
        if qerr == WIN32_ERROR(0) {
            paths.truncate(path_count as usize);
            break;
        }
        if qerr != ERROR_INSUFFICIENT_BUFFER {
            return map;
        }
    }

    for path in &paths {
        let mut src_name = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                adapterId: path.sourceInfo.adapterId,
                id: path.sourceInfo.id,
            },
            ..Default::default()
        };
        let src_ok = unsafe {
            DisplayConfigGetDeviceInfo(
                &mut src_name as *mut _ as *mut DISPLAYCONFIG_DEVICE_INFO_HEADER,
            )
        };
        if src_ok != 0 {
            continue;
        }
        let gdi_name = utf16_z_to_string(&src_name.viewGdiDeviceName);
        if gdi_name.is_empty() {
            continue;
        }

        let mut tgt_name = DISPLAYCONFIG_TARGET_DEVICE_NAME {
            header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size: std::mem::size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                adapterId: path.targetInfo.adapterId,
                id: path.targetInfo.id,
            },
            ..Default::default()
        };
        let tgt_ok = unsafe {
            DisplayConfigGetDeviceInfo(
                &mut tgt_name as *mut _ as *mut DISPLAYCONFIG_DEVICE_INFO_HEADER,
            )
        };
        if tgt_ok != 0 {
            continue;
        }

        let friendly = utf16_z_to_string(&tgt_name.monitorFriendlyDeviceName);
        let device_path = utf16_z_to_string(&tgt_name.monitorDevicePath);
        let manufacturer = decode_edid_manufacturer(tgt_name.edidManufactureId);
        let connection = map_output_technology(tgt_name.outputTechnology, &device_path);

        map.entry(gdi_name.to_ascii_uppercase())
            .or_insert(DisplayConfigTargetMeta {
                friendly_name: friendly,
                manufacturer,
                connection,
                device_path,
                edid_product_code: tgt_name.edidProductCodeId,
            });
    }

    map
}

fn query_gdi_fallback_name(gdi_name: &str) -> String {
    let wide_name: Vec<u16> = gdi_name.encode_utf16().chain(std::iter::once(0)).collect();
    let mut dd = DISPLAY_DEVICEW {
        cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    let ok = unsafe {
        EnumDisplayDevicesW(
            windows::core::PCWSTR(wide_name.as_ptr()),
            0,
            &mut dd,
            0,
        )
    };
    if ok.as_bool() {
        let mon_str = utf16_z_to_string(&dd.DeviceString);
        if !mon_str.is_empty() {
            return mon_str;
        }
    }

    // Fallback to adapter device string if monitor entry was absent (e.g., RDP virtual adapter).
    let mut idx = 0u32;
    loop {
        let mut adapter = DISPLAY_DEVICEW {
            cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
            ..Default::default()
        };
        let ok = unsafe { EnumDisplayDevicesW(windows::core::PCWSTR::null(), idx, &mut adapter, 0) };
        if !ok.as_bool() {
            break;
        }
        let dev_name = utf16_z_to_string(&adapter.DeviceName);
        if dev_name.eq_ignore_ascii_case(gdi_name) {
            let desc = utf16_z_to_string(&adapter.DeviceString);
            if !desc.is_empty() {
                return desc;
            }
        }
        idx += 1;
    }

    String::new()
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _lprect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let entries = &mut *(lparam.0 as *mut Vec<GdiMonitorEntry>);
    let mut mi = MONITORINFOEXW::default();
    mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO).as_bool() {
        let rc = mi.monitorInfo.rcMonitor;
        let gdi_name = utf16_z_to_string(&mi.szDevice);
        entries.push(GdiMonitorEntry {
            hmonitor: hmonitor.0 as isize,
            gdi_name,
            rect: MonitorRect {
                left: rc.left,
                top: rc.top,
                right: rc.right,
                bottom: rc.bottom,
            },
            is_primary: (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
        });
    }
    BOOL(1)
}

/// Build a stable, readable identifier for persisting per-monitor preferences.
pub fn build_stable_monitor_id(
    device_path: &str,
    manufacturer: &str,
    product_code: u16,
    gdi_name: &str,
    index_fallback: usize,
) -> String {
    let trimmed = device_path.trim();
    if !trimmed.is_empty() {
        // Device paths look like `\\?\DISPLAY#DELA1B2#5&123456#...#{guid}`.
        // Strip the trailing interface class GUID so it stays clean and stable.
        let without_prefix = trimmed.trim_start_matches(r"\\?\");
        let core = match without_prefix.rfind("#{") {
            Some(idx) => &without_prefix[..idx],
            None => without_prefix,
        };
        return core.to_ascii_lowercase();
    }
    if !manufacturer.is_empty() && product_code != 0 {
        return format!(
            "edid:{}:{:04x}:{}",
            manufacturer.to_ascii_lowercase(),
            product_code,
            gdi_name.to_ascii_lowercase()
        );
    }
    if !gdi_name.is_empty() {
        return format!("gdi:{}", gdi_name.to_ascii_lowercase());
    }
    format!("display:{index_fallback}")
}

/// Enumerate all active Windows monitors with EDID names, interface types, and bounding rects.
pub fn discover_monitors() -> Vec<DiscoveredMonitor> {
    let config_map = query_display_config_map();
    let mut gdi_entries: Vec<GdiMonitorEntry> = Vec::new();
    unsafe {
        let ptr = &mut gdi_entries as *mut Vec<GdiMonitorEntry>;
        let _ = EnumDisplayMonitors(None, None, Some(enum_monitor_proc), LPARAM(ptr as isize));
    }

    let mut result = Vec::with_capacity(gdi_entries.len());
    for (idx, entry) in gdi_entries.into_iter().enumerate() {
        let key = entry.gdi_name.to_ascii_uppercase();
        let meta = config_map.get(&key);

        let fallback_name = query_gdi_fallback_name(&entry.gdi_name);
        let (raw_name, manufacturer, mut connection, device_path, product_code) = match meta {
            Some(m) => (
                m.friendly_name.clone(),
                m.manufacturer.clone(),
                m.connection,
                m.device_path.clone(),
                m.edid_product_code,
            ),
            None => (
                String::new(),
                String::new(),
                ConnectionKind::Other,
                String::new(),
                0,
            ),
        };

        let display_name = if !raw_name.is_empty() {
            raw_name
        } else if !fallback_name.is_empty()
            && !fallback_name.eq_ignore_ascii_case("Generic PnP Monitor")
        {
            fallback_name
        } else {
            let short = entry
                .gdi_name
                .trim_start_matches(r"\\.\")
                .to_string();
            if short.is_empty() {
                format!("Display {}", idx + 1)
            } else {
                short
            }
        };

        if connection == ConnectionKind::Other
            && (display_name.to_ascii_lowercase().contains("remote")
                || display_name.to_ascii_lowercase().contains("virtual")
                || display_name.to_ascii_lowercase().contains("idd"))
        {
            connection = ConnectionKind::Virtual;
        }

        let id = build_stable_monitor_id(
            &device_path,
            &manufacturer,
            product_code,
            &entry.gdi_name,
            idx,
        );

        result.push(DiscoveredMonitor {
            id,
            gdi_name: entry.gdi_name,
            name: display_name,
            manufacturer,
            connection,
            is_primary: entry.is_primary,
            rect: entry.rect,
            hmonitor: entry.hmonitor,
            device_path,
        });
    }

    // Put primary monitor first for consistent UI ordering.
    result.sort_by(|a, b| b.is_primary.cmp(&a.is_primary).then(a.gdi_name.cmp(&b.gdi_name)));
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_edid_manufacturer_big_endian_and_raw() {
        // DEL = D(4), E(5), L(12) => (4<<10)|(5<<5)|12 = 0x10AC
        assert_eq!(decode_edid_manufacturer(0xAC10), "DEL");
        assert_eq!(decode_edid_manufacturer(0x10AC), "DEL");
        // GSM (LG) = G(7), S(19), M(13) => (7<<10)|(19<<5)|13 = 0x1E6D
        assert_eq!(decode_edid_manufacturer(0x6D1E), "GSM");
        assert_eq!(decode_edid_manufacturer(0), "");
    }

    #[test]
    fn builds_stable_id_from_device_path_or_fallback() {
        let id = build_stable_monitor_id(
            r"\\?\DISPLAY#GSM5B9A#5&2938471&0&UID4353#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}",
            "GSM",
            0x5B9A,
            r"\\.\DISPLAY1",
            0,
        );
        assert_eq!(id, "display#gsm5b9a#5&2938471&0&uid4353");

        let fallback = build_stable_monitor_id("", "", 0, r"\\.\DISPLAY1", 0);
        assert_eq!(fallback, r"gdi:\\.\display1");
    }
}
