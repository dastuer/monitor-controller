use crate::models::{AudioEndpointInfo, ConnectionKind};
use parking_lot::RwLock;
use std::collections::HashMap;
use std::sync::mpsc::{self, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use windows::core::{implement, GUID, PCWSTR, PWSTR};
use windows::Win32::Devices::FunctionDiscovery::{
    PKEY_Device_DeviceDesc, PKEY_Device_FriendlyName,
};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eRender, DigitalAudioDisplayDevice, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator,
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE,
    PKEY_AudioEndpoint_FormFactor,
};
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantToStringAlloc, PropVariantToUInt32,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;

const APP_AUDIO_EVENT_CONTEXT: GUID = GUID::from_u128(0x9f7e1c2b_4a12_49d3_885a_7c1d9b330101);

enum AudioCommand {
    Refresh,
    SetVolume { endpoint_id: String, volume: u8 },
    SetMute { endpoint_id: String, muted: bool },
    Shutdown,
}

#[implement(IAudioEndpointVolumeCallback)]
struct EndpointVolumeCallback {
    endpoint_id: String,
    state: Arc<RwLock<Vec<AudioEndpointInfo>>>,
    on_change: Arc<dyn Fn() + Send + Sync>,
}

impl IAudioEndpointVolumeCallback_Impl for EndpointVolumeCallback_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows_core::Result<()> {
        if pnotify.is_null() {
            return Ok(());
        }
        let data = unsafe { &*pnotify };
        // Ignore our own writes to prevent redundant feedback updates.
        if data.guidEventContext == APP_AUDIO_EVENT_CONTEXT {
            return Ok(());
        }

        let new_vol = (data.fMasterVolume.clamp(0.0, 1.0) * 100.0).round() as u8;
        let new_mute = data.bMuted.as_bool();
        let mut changed = false;

        {
            let mut list = self.state.write();
            if let Some(ep) = list.iter_mut().find(|e| e.id == self.endpoint_id) {
                if ep.volume != new_vol || ep.muted != new_mute {
                    ep.volume = new_vol;
                    ep.muted = new_mute;
                    changed = true;
                }
            }
        }

        if changed {
            (self.on_change)();
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceNotificationClient {
    tx: Sender<AudioCommand>,
}

impl IMMNotificationClient_Impl for DeviceNotificationClient_Impl {
    fn OnDeviceStateChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> windows_core::Result<()> {
        let _ = self.tx.send(AudioCommand::Refresh);
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows_core::Result<()> {
        let _ = self.tx.send(AudioCommand::Refresh);
        Ok(())
    }

    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows_core::Result<()> {
        let _ = self.tx.send(AudioCommand::Refresh);
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        _role: ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows_core::Result<()> {
        if flow == eRender {
            let _ = self.tx.send(AudioCommand::Refresh);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows_core::Result<()> {
        Ok(())
    }
}

struct RegisteredEndpoint {
    vol_iface: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

/// Manages Windows WASAPI audio endpoints on a dedicated MTA COM thread with live callbacks.
pub struct WasapiService {
    endpoints: Arc<RwLock<Vec<AudioEndpointInfo>>>,
    tx: Sender<AudioCommand>,
    join: Option<JoinHandle<()>>,
}

impl WasapiService {
    pub fn spawn<F>(on_change: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        let endpoints = Arc::new(RwLock::new(Vec::new()));
        let endpoints_bg = Arc::clone(&endpoints);
        let (tx, rx) = mpsc::channel::<AudioCommand>();
        let tx_notify = tx.clone();
        let on_change_arc: Arc<dyn Fn() + Send + Sync> = Arc::new(on_change);

        let join = thread::spawn(move || unsafe {
            let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
            let should_uninit = hr.is_ok();

            let enumerator: Option<IMMDeviceEnumerator> =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok();

            let notify_client: Option<IMMNotificationClient> = if let Some(ref enumr) = enumerator {
                let client: IMMNotificationClient =
                    DeviceNotificationClient { tx: tx_notify }.into();
                if enumr.RegisterEndpointNotificationCallback(&client).is_ok() {
                    Some(client)
                } else {
                    None
                }
            } else {
                None
            };

            let mut active_regs: HashMap<String, RegisteredEndpoint> = HashMap::new();
            if let Some(ref enumr) = enumerator {
                rescan_endpoints(enumr, &endpoints_bg, &mut active_regs, &on_change_arc);
            }

            while let Ok(cmd) = rx.recv() {
                match cmd {
                    AudioCommand::Refresh => {
                        if let Some(ref enumr) = enumerator {
                            rescan_endpoints(
                                enumr,
                                &endpoints_bg,
                                &mut active_regs,
                                &on_change_arc,
                            );
                            on_change_arc();
                        }
                    }
                    AudioCommand::SetVolume {
                        endpoint_id,
                        volume,
                    } => {
                        let scalar = (volume.min(100) as f32) / 100.0;
                        let mut ok = false;
                        if let Some(reg) = active_regs.get(&endpoint_id) {
                            ok = reg
                                .vol_iface
                                .SetMasterVolumeLevelScalar(scalar, &APP_AUDIO_EVENT_CONTEXT)
                                .is_ok();
                        } else if let Some(ref enumr) = enumerator {
                            if let Some(vol_iface) = open_volume_for_id(enumr, &endpoint_id) {
                                ok = vol_iface
                                    .SetMasterVolumeLevelScalar(scalar, &APP_AUDIO_EVENT_CONTEXT)
                                    .is_ok();
                            }
                        }
                        if ok {
                            let mut list = endpoints_bg.write();
                            if let Some(ep) = list.iter_mut().find(|e| e.id == endpoint_id) {
                                ep.volume = volume.min(100);
                            }
                        }
                    }
                    AudioCommand::SetMute { endpoint_id, muted } => {
                        let mut ok = false;
                        if let Some(reg) = active_regs.get(&endpoint_id) {
                            ok = reg
                                .vol_iface
                                .SetMute(muted, &APP_AUDIO_EVENT_CONTEXT)
                                .is_ok();
                        } else if let Some(ref enumr) = enumerator {
                            if let Some(vol_iface) = open_volume_for_id(enumr, &endpoint_id) {
                                ok = vol_iface.SetMute(muted, &APP_AUDIO_EVENT_CONTEXT).is_ok();
                            }
                        }
                        if ok {
                            let mut list = endpoints_bg.write();
                            if let Some(ep) = list.iter_mut().find(|e| e.id == endpoint_id) {
                                ep.muted = muted;
                            }
                        }
                    }
                    AudioCommand::Shutdown => {
                        break;
                    }
                }
            }

            for (_, reg) in active_regs.drain() {
                let _ = reg
                    .vol_iface
                    .UnregisterControlChangeNotify(&reg.callback);
            }
            if let (Some(ref enumr), Some(ref client)) = (enumerator, notify_client) {
                let _ = enumr.UnregisterEndpointNotificationCallback(client);
            }
            if should_uninit {
                CoUninitialize();
            }
        });

        Self {
            endpoints,
            tx,
            join: Some(join),
        }
    }

    pub fn endpoints(&self) -> Vec<AudioEndpointInfo> {
        self.endpoints.read().clone()
    }

    pub fn refresh(&self) {
        let _ = self.tx.send(AudioCommand::Refresh);
    }

    pub fn set_volume(&self, endpoint_id: &str, volume: u8) {
        {
            let mut list = self.endpoints.write();
            if let Some(ep) = list.iter_mut().find(|e| e.id == endpoint_id) {
                ep.volume = volume.min(100);
            }
        }
        let _ = self.tx.send(AudioCommand::SetVolume {
            endpoint_id: endpoint_id.to_string(),
            volume: volume.min(100),
        });
    }

    pub fn set_mute(&self, endpoint_id: &str, muted: bool) {
        {
            let mut list = self.endpoints.write();
            if let Some(ep) = list.iter_mut().find(|e| e.id == endpoint_id) {
                ep.muted = muted;
            }
        }
        let _ = self.tx.send(AudioCommand::SetMute {
            endpoint_id: endpoint_id.to_string(),
            muted,
        });
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(AudioCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for WasapiService {
    fn drop(&mut self) {
        self.shutdown();
    }
}

unsafe fn pwstr_to_owned_and_free(pwstr: PWSTR) -> String {
    if pwstr.is_null() {
        return String::new();
    }
    let s = pwstr.to_string().unwrap_or_default();
    CoTaskMemFree(Some(pwstr.0 as *const core::ffi::c_void));
    s
}

unsafe fn read_prop_string(store: &IPropertyStore, key: &PROPERTYKEY) -> String {
    match store.GetValue(key) {
        Ok(prop) => match PropVariantToStringAlloc(&prop) {
            Ok(pwstr) => pwstr_to_owned_and_free(pwstr),
            Err(_) => String::new(),
        },
        Err(_) => String::new(),
    }
}

unsafe fn read_prop_u32(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<u32> {
    let prop = store.GetValue(key).ok()?;
    PropVariantToUInt32(&prop).ok()
}

unsafe fn open_volume_for_id(
    enumerator: &IMMDeviceEnumerator,
    endpoint_id: &str,
) -> Option<IAudioEndpointVolume> {
    let wide: Vec<u16> = endpoint_id.encode_utf16().chain(std::iter::once(0)).collect();
    let device: IMMDevice = enumerator.GetDevice(PCWSTR(wide.as_ptr())).ok()?;
    device.Activate(CLSCTX_ALL, None).ok()
}

unsafe fn rescan_endpoints(
    enumerator: &IMMDeviceEnumerator,
    endpoints_lock: &Arc<RwLock<Vec<AudioEndpointInfo>>>,
    active_regs: &mut HashMap<String, RegisteredEndpoint>,
    on_change: &Arc<dyn Fn() + Send + Sync>,
) {
    for (_, reg) in active_regs.drain() {
        let _ = reg
            .vol_iface
            .UnregisterControlChangeNotify(&reg.callback);
    }

    let default_id = enumerator
        .GetDefaultAudioEndpoint(eRender, windows::Win32::Media::Audio::eMultimedia)
        .ok()
        .and_then(|dev| dev.GetId().ok())
        .map(|pwstr| pwstr_to_owned_and_free(pwstr))
        .unwrap_or_default();

    let Ok(collection) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
        *endpoints_lock.write() = Vec::new();
        return;
    };

    let count = collection.GetCount().unwrap_or(0);
    let mut list = Vec::with_capacity(count as usize);

    for i in 0..count {
        let Ok(device) = collection.Item(i) else {
            continue;
        };
        let Ok(id_pwstr) = device.GetId() else {
            continue;
        };
        let id = pwstr_to_owned_and_free(id_pwstr);
        if id.is_empty() {
            continue;
        }

        let (friendly_name, device_desc, form_factor) =
            if let Ok(store) = device.OpenPropertyStore(STGM_READ) {
                let friendly = read_prop_string(&store, &PKEY_Device_FriendlyName);
                let desc = read_prop_string(&store, &PKEY_Device_DeviceDesc);
                let ff = read_prop_u32(&store, &PKEY_AudioEndpoint_FormFactor);
                (friendly, desc, ff)
            } else {
                (String::new(), String::new(), None)
            };

        let lower_combined = format!(
            "{} {}",
            friendly_name.to_ascii_lowercase(),
            device_desc.to_ascii_lowercase()
        );
        let is_hdmi_display_audio = form_factor == Some(DigitalAudioDisplayDevice.0 as u32)
            || lower_combined.contains("nvidia high definition audio")
            || lower_combined.contains("amd high definition audio")
            || lower_combined.contains("intel(r) display audio")
            || lower_combined.contains("hdmi")
            || lower_combined.contains("displayport")
            || lower_combined.contains("display audio");

        let mut volume = 50u8;
        let mut muted = false;

        if let Ok(vol_iface) = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
            if let Ok(scalar) = vol_iface.GetMasterVolumeLevelScalar() {
                volume = (scalar.clamp(0.0, 1.0) * 100.0).round() as u8;
            }
            if let Ok(m) = vol_iface.GetMute() {
                muted = m.as_bool();
            }

            let cb: IAudioEndpointVolumeCallback = EndpointVolumeCallback {
                endpoint_id: id.clone(),
                state: Arc::clone(endpoints_lock),
                on_change: Arc::clone(on_change),
            }
            .into();
            if vol_iface.RegisterControlChangeNotify(&cb).is_ok() {
                active_regs.insert(
                    id.clone(),
                    RegisteredEndpoint {
                        vol_iface,
                        callback: cb,
                    },
                );
            }
        }

        list.push(AudioEndpointInfo {
            is_default: !default_id.is_empty() && id == default_id,
            id,
            friendly_name: if friendly_name.is_empty() {
                device_desc.clone()
            } else {
                friendly_name
            },
            device_desc,
            is_hdmi_display_audio,
            volume,
            muted,
        });
    }

    // Prioritize HDMI/Display Audio endpoints, then default endpoint, then alphabetical.
    list.sort_by(|a, b| {
        b.is_hdmi_display_audio
            .cmp(&a.is_hdmi_display_audio)
            .then(b.is_default.cmp(&a.is_default))
            .then(a.friendly_name.cmp(&b.friendly_name))
    });

    *endpoints_lock.write() = list;
}

fn expand_manufacturer_aliases(mfg: &str) -> Vec<&'static str> {
    match mfg.to_ascii_uppercase().as_str() {
        "DEL" => vec!["dell"],
        "GSM" => vec!["lg", "ultragear", "lg electronics"],
        "SAM" => vec!["samsung", "odyssey"],
        "AUS" => vec!["asus", "rog", "tuf", "proart"],
        "ACR" => vec!["acer", "predator", "nitro"],
        "BNQ" => vec!["benq", "zowie", "mobiuz"],
        "AOC" => vec!["aoc"],
        "MSI" => vec!["msi", "optix", "mag"],
        "PHL" => vec!["philips"],
        "LEN" => vec!["lenovo", "thinkvision", "legion"],
        "HWP" => vec!["hp", "omen"],
        "SNY" => vec!["sony", "inzone"],
        "GBT" => vec!["gigabyte", "aorus"],
        "VSC" => vec!["viewsonic"],
        _ => Vec::new(),
    }
}

fn tokenize_alnum(input: &str) -> Vec<String> {
    input
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| s.len() >= 2)
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

/// Match a display to its best Windows audio endpoint (manual override > EDID match > unique HDMI fallback).
pub fn match_audio_endpoint_for_display<'a>(
    display_name: &str,
    manufacturer: &str,
    connection: ConnectionKind,
    bound_endpoint_id: Option<&str>,
    endpoints: &'a [AudioEndpointInfo],
    total_external_digital_displays: usize,
) -> Option<&'a AudioEndpointInfo> {
    if endpoints.is_empty() {
        return None;
    }

    if let Some(bound_id) = bound_endpoint_id {
        if let Some(found) = endpoints.iter().find(|ep| ep.id == bound_id) {
            return Some(found);
        }
    }

    // In virtual/RDP sessions, remote audio is commonly the sole active render device.
    if connection == ConnectionKind::Virtual && endpoints.len() == 1 {
        return Some(&endpoints[0]);
    }

    let display_lower = display_name.to_ascii_lowercase();
    let display_tokens = tokenize_alnum(display_name);
    let aliases = expand_manufacturer_aliases(manufacturer);

    let mut best_score: i32 = 0;
    let mut best_ep: Option<&'a AudioEndpointInfo> = None;

    for ep in endpoints {
        // Only auto-match display audio endpoints unless a user manually bound another endpoint.
        if !ep.is_hdmi_display_audio {
            continue;
        }

        let ep_name_lower = ep.friendly_name.to_ascii_lowercase();
        let ep_desc_lower = ep.device_desc.to_ascii_lowercase();
        let combined = format!("{ep_name_lower} {ep_desc_lower}");

        let mut score = 15;
        if matches!(
            connection,
            ConnectionKind::Hdmi | ConnectionKind::DisplayPort | ConnectionKind::UsbC
        ) {
            score += 5;
        }

        if !display_lower.is_empty() && ep_name_lower.contains(&display_lower) {
            score += 80;
        }

        let ep_tokens = tokenize_alnum(&combined);
        let mut matched_tokens = 0;
        for tok in &display_tokens {
            if tok.len() >= 3 && ep_tokens.iter().any(|et| et == tok || et.contains(tok)) {
                matched_tokens += 1;
            }
        }
        score += matched_tokens * 25;

        for alias in &aliases {
            if combined.contains(alias) {
                score += 20;
                break;
            }
        }

        if score > best_score {
            best_score = score;
            best_ep = Some(ep);
        }
    }

    if best_score >= 40 {
        return best_ep;
    }

    // Unique fallback: 1 external HDMI/DP monitor + 1 HDMI display audio endpoint.
    let hdmi_endpoints: Vec<&AudioEndpointInfo> = endpoints
        .iter()
        .filter(|e| e.is_hdmi_display_audio)
        .collect();
    if hdmi_endpoints.len() == 1
        && total_external_digital_displays <= 1
        && matches!(
            connection,
            ConnectionKind::Hdmi | ConnectionKind::DisplayPort | ConnectionKind::UsbC
        )
    {
        return Some(hdmi_endpoints[0]);
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep(id: &str, name: &str, hdmi: bool) -> AudioEndpointInfo {
        AudioEndpointInfo {
            id: id.to_string(),
            friendly_name: name.to_string(),
            device_desc: String::new(),
            is_hdmi_display_audio: hdmi,
            is_default: false,
            volume: 60,
            muted: false,
        }
    }

    #[test]
    fn prioritizes_manual_binding_then_edid_match_then_unique_hdmi() {
        let eps = vec![
            ep("realtek", "Speakers (Realtek Audio)", false),
            ep("lg-hdmi", "27GL850 (NVIDIA High Definition Audio)", true),
            ep("dell-hdmi", "DELL U2723QE (Intel(R) Display Audio)", true),
        ];

        // Fuzzy EDID match on model name.
        let matched =
            match_audio_endpoint_for_display("DELL U2723QE", "DEL", ConnectionKind::Hdmi, None, &eps, 2);
        assert_eq!(matched.map(|e| e.id.as_str()), Some("dell-hdmi"));

        // Manufacturer alias match ("GSM" -> LG) + model token.
        let matched_lg = match_audio_endpoint_for_display(
            "LG ULTRAGEAR 27GL850",
            "GSM",
            ConnectionKind::Hdmi,
            None,
            &eps,
            2,
        );
        assert_eq!(matched_lg.map(|e| e.id.as_str()), Some("lg-hdmi"));

        // Manual override even to non-HDMI speaker.
        let manual = match_audio_endpoint_for_display(
            "DELL U2723QE",
            "DEL",
            ConnectionKind::Hdmi,
            Some("realtek"),
            &eps,
            2,
        );
        assert_eq!(manual.map(|e| e.id.as_str()), Some("realtek"));

        // Unique HDMI endpoint fallback when EDID string doesn't match endpoint name.
        let single_hdmi = vec![
            ep("realtek", "Speakers (Realtek Audio)", false),
            ep("generic-hdmi", "Digital Output (AMD High Definition Audio)", true),
        ];
        let fallback = match_audio_endpoint_for_display(
            "ASUS VG27AQ",
            "AUS",
            ConnectionKind::Hdmi,
            None,
            &single_hdmi,
            1,
        );
        assert_eq!(fallback.map(|e| e.id.as_str()), Some("generic-hdmi"));
    }
}
