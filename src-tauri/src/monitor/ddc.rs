use std::thread;
use std::time::Duration;
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitor, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, GetVCPFeatureAndVCPFeatureReply, SetMonitorBrightness,
    SetVCPFeature, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Gdi::HMONITOR;

pub const VCP_LUMINANCE: u8 = 0x10;
pub const VCP_AUDIO_VOLUME: u8 = 0x62;
pub const VCP_AUDIO_MUTE: u8 = 0x8D;

/// MCCS / DDC2B mandates >= 40ms settling time between consecutive I2C transactions on many panels.
const DDC_INTER_CMD_GAP: Duration = Duration::from_millis(40);
const DDC_PROBE_RETRY_GAP: Duration = Duration::from_millis(55);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DdcBrightnessMethod {
    None,
    Vcp { max: u32 },
    HighLevel { min: u32, max: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DdcProbeResult {
    pub brightness_method: DdcBrightnessMethod,
    pub brightness_percent: Option<u8>,
    pub volume_supported: bool,
    pub volume_max: u32,
    pub volume_percent: Option<u8>,
    pub mute_supported: bool,
    pub mute_uses_mccs_22: bool,
    pub muted: bool,
}

impl Default for DdcProbeResult {
    fn default() -> Self {
        Self {
            brightness_method: DdcBrightnessMethod::None,
            brightness_percent: None,
            volume_supported: false,
            volume_max: 100,
            volume_percent: None,
            mute_supported: false,
            mute_uses_mccs_22: true,
            muted: false,
        }
    }
}

/// Owned `dxva2` physical monitor handle destroyed automatically on Drop.
/// Safety: Only used sequentially inside the single dedicated worker thread for this monitor.
/// Note: `dxva2.dll` assigns integer-like handles that MAY legitimately be `0` on some drivers,
/// so handle validity is tracked via `Option<isize>` rather than testing `handle != 0`.
pub struct PhysicalMonitorHandle {
    handle: Option<isize>,
}

unsafe impl Send for PhysicalMonitorHandle {}

impl PhysicalMonitorHandle {
    /// Open the primary `PHYSICAL_MONITOR` handle corresponding to an `HMONITOR`.
    pub fn open(hmonitor: isize) -> Option<Self> {
        if hmonitor == 0 {
            return None;
        }
        let hm = HMONITOR(hmonitor as *mut core::ffi::c_void);
        let mut count: u32 = 0;
        let ok = unsafe { GetNumberOfPhysicalMonitorsFromHMONITOR(hm, &mut count) };
        if ok.is_err() || count == 0 {
            return None;
        }

        let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
        if unsafe { GetPhysicalMonitorsFromHMONITOR(hm, &mut monitors) }.is_err() {
            return None;
        }

        let chosen = monitors[0].hPhysicalMonitor.0 as isize;
        // Destroy any secondary physical monitor handles returned for cloned outputs.
        for extra in monitors.into_iter().skip(1) {
            unsafe {
                let _ = DestroyPhysicalMonitor(extra.hPhysicalMonitor);
            }
        }

        Some(Self {
            handle: Some(chosen),
        })
    }

    fn raw(&self) -> Option<HANDLE> {
        self.handle.map(|h| HANDLE(h as *mut core::ffi::c_void))
    }

    /// Probe DDC/CI capabilities (luminance, speaker volume, audio mute) with MCCS-safe spacing
    /// and retry on transient I2C errors.
    pub fn probe(&self) -> DdcProbeResult {
        let mut result = DdcProbeResult::default();
        let Some(h) = self.raw() else {
            return result;
        };

        // 1. Brightness via VCP 0x10 (Luminance), retrying once on transient I2C contention,
        //    then falling back to high-level dxva2 GetMonitorBrightness.
        for attempt in 0..2 {
            let mut cur = 0u32;
            let mut max = 0u32;
            if unsafe {
                GetVCPFeatureAndVCPFeatureReply(h, VCP_LUMINANCE, None, &mut cur, Some(&mut max))
            } != 0
                && max > 0
            {
                result.brightness_method = DdcBrightnessMethod::Vcp { max };
                result.brightness_percent = Some(normalize_to_percent(cur, 0, max));
                break;
            }
            if attempt == 0 {
                thread::sleep(DDC_PROBE_RETRY_GAP);
            }
        }

        if result.brightness_method == DdcBrightnessMethod::None {
            thread::sleep(DDC_INTER_CMD_GAP);
            let mut min = 0u32;
            let mut hl_cur = 0u32;
            let mut hl_max = 0u32;
            if unsafe { GetMonitorBrightness(h, &mut min, &mut hl_cur, &mut hl_max) } != 0
                && hl_max > min
            {
                result.brightness_method = DdcBrightnessMethod::HighLevel {
                    min,
                    max: hl_max,
                };
                result.brightness_percent = Some(normalize_to_percent(hl_cur, min, hl_max));
            }
        }

        // 2. Speaker volume via VCP 0x62.
        thread::sleep(DDC_INTER_CMD_GAP);
        for attempt in 0..2 {
            let mut vol_cur = 0u32;
            let mut vol_max = 0u32;
            if unsafe {
                GetVCPFeatureAndVCPFeatureReply(
                    h,
                    VCP_AUDIO_VOLUME,
                    None,
                    &mut vol_cur,
                    Some(&mut vol_max),
                )
            } != 0
                && vol_max > 0
                && vol_max <= 1000
            {
                result.volume_supported = true;
                result.volume_max = vol_max;
                result.volume_percent = Some(normalize_to_percent(vol_cur, 0, vol_max));
                break;
            }
            if attempt == 0 {
                thread::sleep(DDC_PROBE_RETRY_GAP);
            }
        }

        // 3. Audio mute via VCP 0x8D (MCCS 2.2a: 1 = Mute, 2 = Unmute; some displays use 0/1).
        if result.volume_supported {
            thread::sleep(DDC_INTER_CMD_GAP);
            let mut mute_cur = 0u32;
            let mut mute_max = 0u32;
            if unsafe {
                GetVCPFeatureAndVCPFeatureReply(
                    h,
                    VCP_AUDIO_MUTE,
                    None,
                    &mut mute_cur,
                    Some(&mut mute_max),
                )
            } != 0
                && mute_max > 0
                && mute_max <= 2
            {
                result.mute_supported = true;
                result.mute_uses_mccs_22 = mute_max >= 2 || mute_cur == 2;
                result.muted = mute_cur == 1;
            }
        }

        result
    }

    pub fn set_brightness(&self, percent: u8, method: DdcBrightnessMethod) -> bool {
        let Some(h) = self.raw() else {
            return false;
        };
        match method {
            DdcBrightnessMethod::Vcp { max } => {
                let raw = denormalize_from_percent(percent, 0, max);
                unsafe { SetVCPFeature(h, VCP_LUMINANCE, raw) != 0 }
            }
            DdcBrightnessMethod::HighLevel { min, max } => {
                let raw = denormalize_from_percent(percent, min, max);
                unsafe { SetMonitorBrightness(h, raw) != 0 }
            }
            DdcBrightnessMethod::None => false,
        }
    }

    pub fn set_volume(&self, percent: u8, max: u32) -> bool {
        let Some(h) = self.raw() else {
            return false;
        };
        if max == 0 {
            return false;
        }
        let raw = denormalize_from_percent(percent, 0, max);
        unsafe { SetVCPFeature(h, VCP_AUDIO_VOLUME, raw) != 0 }
    }

    pub fn set_mute(&self, muted: bool, uses_mccs_22: bool) -> bool {
        let Some(h) = self.raw() else {
            return false;
        };
        let val = if muted {
            1
        } else if uses_mccs_22 {
            2
        } else {
            0
        };
        unsafe { SetVCPFeature(h, VCP_AUDIO_MUTE, val) != 0 }
    }
}

impl Drop for PhysicalMonitorHandle {
    fn drop(&mut self) {
        if let Some(h) = self.handle.take() {
            unsafe {
                let _ = DestroyPhysicalMonitor(HANDLE(h as *mut core::ffi::c_void));
            }
        }
    }
}

pub fn normalize_to_percent(value: u32, min: u32, max: u32) -> u8 {
    if max <= min {
        return 0;
    }
    let clamped = value.clamp(min, max);
    let ratio = (clamped - min) as f64 / (max - min) as f64;
    (ratio * 100.0).round().clamp(0.0, 100.0) as u8
}

pub fn denormalize_from_percent(percent: u8, min: u32, max: u32) -> u32 {
    if max <= min {
        return min;
    }
    let p = (percent.min(100) as f64) / 100.0;
    let raw = min as f64 + p * (max - min) as f64;
    (raw.round() as u32).clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_denormalizes_non_100_vcp_ranges() {
        assert_eq!(normalize_to_percent(0, 0, 255), 0);
        assert_eq!(normalize_to_percent(255, 0, 255), 100);
        assert_eq!(normalize_to_percent(128, 0, 255), 50);

        assert_eq!(denormalize_from_percent(0, 10, 60), 10);
        assert_eq!(denormalize_from_percent(100, 10, 60), 60);
        assert_eq!(denormalize_from_percent(50, 10, 60), 35);
    }
}
