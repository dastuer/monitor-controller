use crate::audio::manager::resolve_volume_engine;
use crate::audio::wasapi::{match_audio_endpoint_for_display, WasapiService};
use crate::autostart;
use crate::brightness::overlay::{OverlayManager, OverlayTarget};
use crate::brightness::unified::{
    compute_brightness_mapping, resolve_initial_unified_brightness,
};
use crate::config;
use crate::i18n;
use crate::models::{
    ActiveVolumeEngine, AppConfig, AppSettings, BrightnessControlSource, ConnectionKind,
    ControllerSnapshot, DisplayState, HotkeyStatus, MonitorRect, OsdPayload, PerDisplayConfig,
    VolumeEngineMode,
};
use crate::monitor::ddc::{DdcBrightnessMethod, DdcProbeResult};
use crate::monitor::watcher::DisplayTopologyWatcher;
use crate::monitor::worker::MonitorWorker;
use crate::monitor::{discover_monitors, DiscoveredMonitor};
use parking_lot::Mutex;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Position};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

#[derive(Debug, Clone)]
struct MonitorRuntime {
    info: DiscoveredMonitor,
    probe: DdcProbeResult,
    probe_done: bool,
    brightness_source: BrightnessControlSource,
    unified_brightness: f64,
    hardware_brightness: u8,
    software_dim_percent: f64,
    overlay_alpha: u8,
    ddc_volume: u8,
    ddc_muted: bool,
    last_nonzero_ddc_volume: u8,
}

impl MonitorRuntime {
    fn from_discovered(info: DiscoveredMonitor, saved: Option<&PerDisplayConfig>, settings: &AppSettings) -> Self {
        let saved_unified = saved.and_then(|s| s.unified_brightness).unwrap_or(100.0).clamp(0.0, 100.0);
        let fallback_source = if info.connection == ConnectionKind::Internal {
            BrightnessControlSource::WmiInternal
        } else {
            BrightnessControlSource::SoftwareOnly
        };
        let hw_supported = fallback_source != BrightnessControlSource::SoftwareOnly;
        let mapping = compute_brightness_mapping(
            saved_unified,
            settings.split_point,
            settings.min_visibility_percent,
            hw_supported,
        );
        let ddc_vol = saved.and_then(|s| s.last_ddc_volume).unwrap_or(50).min(100);
        Self {
            info,
            probe: DdcProbeResult::default(),
            probe_done: false,
            brightness_source: fallback_source,
            unified_brightness: mapping.unified_brightness,
            hardware_brightness: mapping.hardware_brightness,
            software_dim_percent: mapping.software_dim_percent,
            overlay_alpha: mapping.overlay_alpha,
            ddc_volume: ddc_vol,
            ddc_muted: false,
            last_nonzero_ddc_volume: if ddc_vol > 0 { ddc_vol } else { 35 },
        }
    }
}

struct ControllerInner {
    config: AppConfig,
    monitors: Vec<MonitorRuntime>,
    hotkey_statuses: Vec<HotkeyStatus>,
    exempt_hwnds: Vec<isize>,
    config_dirty_since: Option<Instant>,
}

pub struct AppController {
    app: AppHandle,
    inner: Mutex<ControllerInner>,
    workers: Mutex<HashMap<String, MonitorWorker>>,
    overlays: Mutex<OverlayManager>,
    wasapi: Mutex<Option<WasapiService>>,
    watcher: Mutex<Option<DisplayTopologyWatcher>>,
    osd_seq: AtomicU64,
    shutting_down: AtomicBool,
}

impl AppController {
    pub fn new(app: AppHandle) -> Arc<Self> {
        let mut cfg = config::load_config();
        // Sync autostart UI toggle with actual Windows Registry state on startup.
        cfg.settings.autostart = autostart::is_autostart_enabled();

        let overlays = OverlayManager::spawn();
        let ctrl = Arc::new(Self {
            app,
            inner: Mutex::new(ControllerInner {
                config: cfg,
                monitors: Vec::new(),
                hotkey_statuses: Vec::new(),
                exempt_hwnds: Vec::new(),
                config_dirty_since: None,
            }),
            workers: Mutex::new(HashMap::new()),
            overlays: Mutex::new(overlays),
            wasapi: Mutex::new(None),
            watcher: Mutex::new(None),
            osd_seq: AtomicU64::new(0),
            shutting_down: AtomicBool::new(false),
        });

        // Start WASAPI endpoint service with live bidirectional sync.
        let ctrl_audio = Arc::downgrade(&ctrl);
        let wasapi = WasapiService::spawn(move || {
            if let Some(c) = ctrl_audio.upgrade() {
                c.emit_snapshot();
            }
        });
        *ctrl.wasapi.lock() = Some(wasapi);

        // Start display hotplug & wake-from-sleep Win32 watcher.
        let ctrl_watch = Arc::downgrade(&ctrl);
        let watcher = DisplayTopologyWatcher::start(move || {
            if let Some(c) = ctrl_watch.upgrade() {
                c.refresh_monitors();
            }
        });
        *ctrl.watcher.lock() = Some(watcher);

        // Background config debounced flusher.
        let ctrl_saver = Arc::downgrade(&ctrl);
        thread::spawn(move || loop {
            thread::sleep(Duration::from_millis(450));
            let Some(c) = ctrl_saver.upgrade() else {
                break;
            };
            if c.shutting_down.load(Ordering::SeqCst) {
                break;
            }
            c.flush_config_if_due(false);
        });

        ctrl
    }

    pub fn set_exempt_hwnds(&self, hwnds: Vec<isize>) {
        {
            let mut inner = self.inner.lock();
            inner.exempt_hwnds = hwnds.clone();
        }
        self.overlays.lock().update_exempt_hwnds(hwnds);
    }

    pub fn set_hotkey_statuses(&self, statuses: Vec<HotkeyStatus>) {
        self.inner.lock().hotkey_statuses = statuses;
        self.emit_snapshot();
    }

    pub fn refresh_monitors(self: &Arc<Self>) {
        if self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        if let Some(ref w) = *self.wasapi.lock() {
            w.refresh();
        }

        let discovered = discover_monitors();
        let active_ids: HashSet<String> = discovered.iter().map(|d| d.id.clone()).collect();

        // Shut down workers for disconnected displays.
        let mut stale_workers = Vec::new();
        {
            let mut workers = self.workers.lock();
            let keys: Vec<String> = workers.keys().cloned().collect();
            for k in keys {
                if !active_ids.contains(&k) {
                    if let Some(w) = workers.remove(&k) {
                        stale_workers.push(w);
                    }
                }
            }
        }
        for mut w in stale_workers {
            w.shutdown();
        }

        let mut to_spawn: Vec<(String, isize, bool)> = Vec::new();
        let mut to_reprobe: Vec<(String, isize)> = Vec::new();
        {
            let mut inner = self.inner.lock();
            let existing_map: HashMap<String, MonitorRuntime> = inner
                .monitors
                .drain(..)
                .map(|m| (m.info.id.clone(), m))
                .collect();

            let mut updated = Vec::with_capacity(discovered.len());
            for info in discovered {
                let id = info.id.clone();
                let hmonitor = info.hmonitor;
                let allow_wmi = info.connection == ConnectionKind::Internal;

                let runtime = if let Some(mut prev) = existing_map.get(&id).cloned() {
                    prev.info = info;
                    let hw_supported =
                        prev.brightness_source != BrightnessControlSource::SoftwareOnly;
                    let map = compute_brightness_mapping(
                        prev.unified_brightness,
                        inner.config.settings.split_point,
                        inner.config.settings.min_visibility_percent,
                        hw_supported,
                    );
                    prev.hardware_brightness = map.hardware_brightness;
                    prev.software_dim_percent = map.software_dim_percent;
                    prev.overlay_alpha = map.overlay_alpha;
                    prev
                } else {
                    let saved = inner.config.displays.get(&id);
                    MonitorRuntime::from_discovered(info, saved, &inner.config.settings)
                };

                updated.push(runtime);

                let workers = self.workers.lock();
                if workers.contains_key(&id) {
                    // Always re-probe existing monitors on refresh / display wake so monitors
                    // that were previously in standby recover DDC/CI hardware brightness.
                    to_reprobe.push((id, hmonitor));
                } else {
                    to_spawn.push((id, hmonitor, allow_wmi));
                }
            }

            inner.monitors = updated;
        }

        self.sync_overlays_from_state();
        self.emit_snapshot();

        for (id, hmonitor) in to_reprobe {
            if let Some(existing_worker) = self.workers.lock().get(&id) {
                existing_worker.request_reprobe(Some(hmonitor));
            }
        }

        for (id, hmonitor, allow_wmi) in to_spawn {
            let ctrl_weak = Arc::downgrade(self);
            let mon_id = id.clone();
            let worker = MonitorWorker::spawn_win32(hmonitor, allow_wmi, move |probe| {
                if let Some(ctrl) = ctrl_weak.upgrade() {
                    ctrl.apply_probe_result(&mon_id, probe);
                }
            });
            self.workers.lock().insert(id, worker);
        }

        // Schedule a one-shot delayed check for HDMI monitors whose DDC/CI controller takes
        // 2-3 seconds to wake after display power-on.
        let ctrl_followup = Arc::downgrade(self);
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(2400));
            if let Some(c) = ctrl_followup.upgrade() {
                c.reprobe_software_only_monitors();
            }
        });
    }

    /// Re-discover and re-probe if any non-virtual monitor is currently stuck in SoftwareOnly
    /// (for example after waking from monitor standby).
    pub fn reprobe_software_only_monitors(self: &Arc<Self>) {
        if self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let needs_reprobe = {
            let inner = self.inner.lock();
            inner.monitors.is_empty()
                || inner.monitors.iter().any(|m| {
                    m.info.connection != ConnectionKind::Virtual
                        && m.brightness_source == BrightnessControlSource::SoftwareOnly
                })
        };
        if !needs_reprobe {
            return;
        }

        // Check if display IDs changed (e.g. standby fallback ID -> awake EDID device path).
        let fresh = discover_monitors();
        let ids_changed = {
            let inner = self.inner.lock();
            let cur_ids: HashSet<&str> = inner.monitors.iter().map(|m| m.info.id.as_str()).collect();
            let new_ids: HashSet<&str> = fresh.iter().map(|m| m.id.as_str()).collect();
            cur_ids != new_ids
        };

        if ids_changed {
            self.refresh_monitors();
            return;
        }

        let targets: Vec<(String, isize)> = fresh
            .into_iter()
            .filter(|m| m.connection != ConnectionKind::Virtual)
            .map(|m| (m.id, m.hmonitor))
            .collect();

        let workers = self.workers.lock();
        for (id, hmonitor) in targets {
            if let Some(w) = workers.get(&id) {
                w.request_reprobe(Some(hmonitor));
            }
        }
    }

    fn apply_probe_result(&self, monitor_id: &str, probe: DdcProbeResult) {
        let mut initial_hw_write: Option<(u8, DdcBrightnessMethod)> = None;
        {
            let mut inner = self.inner.lock();
            let split = inner.config.settings.split_point;
            let min_vis = inner.config.settings.min_visibility_percent;
            let saved_cfg = inner.config.displays.get(monitor_id).cloned();

            let Some(mon) = inner.monitors.iter_mut().find(|m| m.info.id == monitor_id) else {
                return;
            };

            mon.probe = probe;
            mon.probe_done = true;

            mon.brightness_source = if probe.brightness_method != DdcBrightnessMethod::None {
                if mon.info.connection == ConnectionKind::Internal {
                    BrightnessControlSource::WmiInternal
                } else {
                    BrightnessControlSource::Ddc
                }
            } else {
                BrightnessControlSource::SoftwareOnly
            };

            let hw_supported = mon.brightness_source != BrightnessControlSource::SoftwareOnly;
            let initial_unified = resolve_initial_unified_brightness(
                hw_supported,
                probe.brightness_percent,
                saved_cfg.as_ref().and_then(|c| c.unified_brightness),
                saved_cfg.as_ref().and_then(|c| c.last_hardware_brightness),
                split,
            );

            let mapping = compute_brightness_mapping(initial_unified, split, min_vis, hw_supported);
            mon.unified_brightness = mapping.unified_brightness;
            mon.hardware_brightness = mapping.hardware_brightness;
            mon.software_dim_percent = mapping.software_dim_percent;
            mon.overlay_alpha = mapping.overlay_alpha;

            if hw_supported {
                if let Some(probed_hw) = probe.brightness_percent {
                    if probed_hw != mapping.hardware_brightness {
                        initial_hw_write = Some((mapping.hardware_brightness, probe.brightness_method));
                    }
                }
            }

            if probe.volume_supported {
                if let Some(vol) = probe.volume_percent {
                    mon.ddc_volume = vol;
                    if vol > 0 {
                        mon.last_nonzero_ddc_volume = vol;
                    }
                }
                mon.ddc_muted = probe.muted || probe.volume_percent == Some(0);
            }
        }

        if let Some((hw, method)) = initial_hw_write {
            if let Some(worker) = self.workers.lock().get(monitor_id) {
                worker.queue_brightness(hw, method);
            }
        }

        self.sync_overlays_from_state();
        self.emit_snapshot();
    }

    pub fn snapshot(&self) -> ControllerSnapshot {
        let endpoints = self
            .wasapi
            .lock()
            .as_ref()
            .map(|w| w.endpoints())
            .unwrap_or_default();

        let inner = self.inner.lock();
        let total_external_digital = inner
            .monitors
            .iter()
            .filter(|m| {
                matches!(
                    m.info.connection,
                    ConnectionKind::Hdmi | ConnectionKind::DisplayPort | ConnectionKind::UsbC
                )
            })
            .count();

        let displays = inner
            .monitors
            .iter()
            .map(|m| {
                let d_cfg = inner.config.displays.get(&m.info.id);
                let vol_mode = d_cfg.map(|c| c.volume_engine_mode).unwrap_or_default();
                let bound_id = d_cfg.and_then(|c| c.bound_audio_endpoint_id.clone());

                let matched_ep = match_audio_endpoint_for_display(
                    &m.info.name,
                    &m.info.manufacturer,
                    m.info.connection,
                    bound_id.as_deref(),
                    &endpoints,
                    total_external_digital,
                );

                let active_engine =
                    resolve_volume_engine(vol_mode, m.probe.volume_supported, matched_ep);

                let (volume, muted, volume_supported) = match active_engine {
                    ActiveVolumeEngine::Ddc => (m.ddc_volume, m.ddc_muted, true),
                    ActiveVolumeEngine::Wasapi => match matched_ep {
                        Some(ep) => (ep.volume, ep.muted, true),
                        None => (0, false, false),
                    },
                    ActiveVolumeEngine::None => (0, false, false),
                };

                let hw_supported = m.brightness_source != BrightnessControlSource::SoftwareOnly;
                let lang = inner.config.settings.language;
                let status_note = if !m.probe_done {
                    Some(i18n::status_probing(lang).to_string())
                } else if !hw_supported {
                    Some(i18n::status_software_only(lang).to_string())
                } else if m.info.connection == ConnectionKind::Internal {
                    Some(i18n::status_wmi_internal(lang).to_string())
                } else {
                    None
                };

                DisplayState {
                    id: m.info.id.clone(),
                    gdi_name: m.info.gdi_name.clone(),
                    name: m.info.name.clone(),
                    manufacturer: m.info.manufacturer.clone(),
                    connection: m.info.connection,
                    connection_label: m.info.connection.label().to_string(),
                    is_primary: m.info.is_primary,
                    rect: m.info.rect,
                    brightness_source: m.brightness_source,
                    hardware_brightness_supported: hw_supported,
                    unified_brightness: m.unified_brightness,
                    hardware_brightness: m.hardware_brightness,
                    software_dim_percent: m.software_dim_percent,
                    overlay_alpha: m.overlay_alpha,
                    ddc_volume_supported: m.probe.volume_supported,
                    ddc_mute_supported: m.probe.mute_supported,
                    volume_engine_mode: vol_mode,
                    active_volume_engine: active_engine,
                    bound_audio_endpoint_id: bound_id,
                    matched_audio_endpoint_name: matched_ep.map(|e| e.friendly_name.clone()),
                    volume,
                    muted,
                    volume_supported,
                    status_note,
                }
            })
            .collect();

        ControllerSnapshot {
            displays,
            audio_endpoints: endpoints,
            settings: inner.config.settings.clone(),
            hotkey_statuses: inner.hotkey_statuses.clone(),
        }
    }

    pub fn set_brightness(&self, display_id: &str, unified: f64, ignore_link: bool) {
        let mut hw_writes: Vec<(String, u8, DdcBrightnessMethod)> = Vec::new();
        {
            let mut inner = self.inner.lock();
            let split = inner.config.settings.split_point;
            let min_vis = inner.config.settings.min_visibility_percent;
            let link = !ignore_link && inner.config.settings.link_brightness;

            let target_ids: Vec<String> = if link {
                inner.monitors.iter().map(|m| m.info.id.clone()).collect()
            } else {
                vec![display_id.to_string()]
            };

            for tid in target_ids {
                let mut saved_pair: Option<(f64, u8)> = None;
                if let Some(mon) = inner.monitors.iter_mut().find(|m| m.info.id == tid) {
                    let hw_supported =
                        mon.brightness_source != BrightnessControlSource::SoftwareOnly;
                    let mapping = compute_brightness_mapping(unified, split, min_vis, hw_supported);
                    let hw_changed = mon.hardware_brightness != mapping.hardware_brightness;

                    mon.unified_brightness = mapping.unified_brightness;
                    mon.hardware_brightness = mapping.hardware_brightness;
                    mon.software_dim_percent = mapping.software_dim_percent;
                    mon.overlay_alpha = mapping.overlay_alpha;

                    if hw_supported
                        && (hw_changed || mon.unified_brightness >= split)
                        && mon.probe.brightness_method != DdcBrightnessMethod::None
                    {
                        hw_writes.push((tid.clone(), mapping.hardware_brightness, mon.probe.brightness_method));
                    }

                    saved_pair = Some((mapping.unified_brightness, mapping.hardware_brightness));
                }

                if let Some((u, h)) = saved_pair {
                    let entry = inner.config.displays.entry(tid).or_default();
                    entry.unified_brightness = Some(u);
                    entry.last_hardware_brightness = Some(h);
                }
            }

            inner.config_dirty_since = Some(Instant::now());
        }

        if !hw_writes.is_empty() {
            let workers = self.workers.lock();
            for (id, hw, method) in hw_writes {
                if let Some(w) = workers.get(&id) {
                    w.queue_brightness(hw, method);
                }
            }
        }

        self.sync_overlays_from_state();
        self.emit_snapshot();
    }

    pub fn set_volume(&self, display_id: &str, volume: u8) {
        let clamped = volume.min(100);
        let endpoints = self
            .wasapi
            .lock()
            .as_ref()
            .map(|w| w.endpoints())
            .unwrap_or_default();

        enum WriteAction {
            Ddc {
                id: String,
                vol: u8,
                max: u32,
                unmute: Option<bool>,
            },
            Wasapi {
                endpoint_id: String,
                vol: u8,
                unmute: bool,
            },
            None,
        }

        let action = {
            let mut inner = self.inner.lock();
            let total_ext = inner
                .monitors
                .iter()
                .filter(|m| {
                    matches!(
                        m.info.connection,
                        ConnectionKind::Hdmi | ConnectionKind::DisplayPort | ConnectionKind::UsbC
                    )
                })
                .count();

            let d_cfg = inner.config.displays.get(display_id).cloned().unwrap_or_default();
            let Some(mon) = inner.monitors.iter_mut().find(|m| m.info.id == display_id) else {
                return;
            };

            let matched = match_audio_endpoint_for_display(
                &mon.info.name,
                &mon.info.manufacturer,
                mon.info.connection,
                d_cfg.bound_audio_endpoint_id.as_deref(),
                &endpoints,
                total_ext,
            );
            let engine = resolve_volume_engine(
                d_cfg.volume_engine_mode,
                mon.probe.volume_supported,
                matched,
            );

            match engine {
                ActiveVolumeEngine::Ddc => {
                    let was_muted = mon.ddc_muted;
                    mon.ddc_volume = clamped;
                    if clamped > 0 {
                        mon.last_nonzero_ddc_volume = clamped;
                        mon.ddc_muted = false;
                    }
                    let unmute_cmd = if was_muted && clamped > 0 && mon.probe.mute_supported {
                        Some(mon.probe.mute_uses_mccs_22)
                    } else {
                        None
                    };
                    let max = mon.probe.volume_max;
                    let entry = inner
                        .config
                        .displays
                        .entry(display_id.to_string())
                        .or_default();
                    entry.last_ddc_volume = Some(clamped);
                    inner.config_dirty_since = Some(Instant::now());
                    WriteAction::Ddc {
                        id: display_id.to_string(),
                        vol: clamped,
                        max,
                        unmute: unmute_cmd,
                    }
                }
                ActiveVolumeEngine::Wasapi => match matched {
                    Some(ep) => WriteAction::Wasapi {
                        endpoint_id: ep.id.clone(),
                        vol: clamped,
                        unmute: ep.muted && clamped > 0,
                    },
                    None => WriteAction::None,
                },
                ActiveVolumeEngine::None => WriteAction::None,
            }
        };

        match action {
            WriteAction::Ddc {
                id,
                vol,
                max,
                unmute,
            } => {
                if let Some(worker) = self.workers.lock().get(&id) {
                    if let Some(mccs22) = unmute {
                        worker.queue_mute(false, mccs22);
                    }
                    worker.queue_volume(vol, max);
                }
            }
            WriteAction::Wasapi {
                endpoint_id,
                vol,
                unmute,
            } => {
                if let Some(ref w) = *self.wasapi.lock() {
                    if unmute {
                        w.set_mute(&endpoint_id, false);
                    }
                    w.set_volume(&endpoint_id, vol);
                }
            }
            WriteAction::None => {}
        }

        self.emit_snapshot();
    }

    pub fn set_mute(&self, display_id: &str, muted: bool) {
        let endpoints = self
            .wasapi
            .lock()
            .as_ref()
            .map(|w| w.endpoints())
            .unwrap_or_default();

        enum MuteAction {
            DdcHardwareMute {
                id: String,
                muted: bool,
                mccs22: bool,
            },
            DdcVolumeFallback {
                id: String,
                vol: u8,
                max: u32,
            },
            Wasapi {
                endpoint_id: String,
                muted: bool,
            },
            None,
        }

        let action = {
            let mut inner = self.inner.lock();
            let total_ext = inner
                .monitors
                .iter()
                .filter(|m| {
                    matches!(
                        m.info.connection,
                        ConnectionKind::Hdmi | ConnectionKind::DisplayPort | ConnectionKind::UsbC
                    )
                })
                .count();
            let d_cfg = inner.config.displays.get(display_id).cloned().unwrap_or_default();
            let Some(mon) = inner.monitors.iter_mut().find(|m| m.info.id == display_id) else {
                return;
            };

            let matched = match_audio_endpoint_for_display(
                &mon.info.name,
                &mon.info.manufacturer,
                mon.info.connection,
                d_cfg.bound_audio_endpoint_id.as_deref(),
                &endpoints,
                total_ext,
            );
            let engine = resolve_volume_engine(
                d_cfg.volume_engine_mode,
                mon.probe.volume_supported,
                matched,
            );

            match engine {
                ActiveVolumeEngine::Ddc => {
                    mon.ddc_muted = muted;
                    if mon.probe.mute_supported {
                        MuteAction::DdcHardwareMute {
                            id: display_id.to_string(),
                            muted,
                            mccs22: mon.probe.mute_uses_mccs_22,
                        }
                    } else {
                        let target_vol = if muted {
                            if mon.ddc_volume > 0 {
                                mon.last_nonzero_ddc_volume = mon.ddc_volume;
                            }
                            0
                        } else {
                            let restore = if mon.last_nonzero_ddc_volume > 0 {
                                mon.last_nonzero_ddc_volume
                            } else {
                                35
                            };
                            mon.ddc_volume = restore;
                            restore
                        };
                        MuteAction::DdcVolumeFallback {
                            id: display_id.to_string(),
                            vol: target_vol,
                            max: mon.probe.volume_max,
                        }
                    }
                }
                ActiveVolumeEngine::Wasapi => match matched {
                    Some(ep) => MuteAction::Wasapi {
                        endpoint_id: ep.id.clone(),
                        muted,
                    },
                    None => MuteAction::None,
                },
                ActiveVolumeEngine::None => MuteAction::None,
            }
        };

        match action {
            MuteAction::DdcHardwareMute { id, muted, mccs22 } => {
                if let Some(worker) = self.workers.lock().get(&id) {
                    worker.queue_mute(muted, mccs22);
                }
            }
            MuteAction::DdcVolumeFallback { id, vol, max } => {
                if let Some(worker) = self.workers.lock().get(&id) {
                    worker.queue_volume(vol, max);
                }
            }
            MuteAction::Wasapi { endpoint_id, muted } => {
                if let Some(ref w) = *self.wasapi.lock() {
                    w.set_mute(&endpoint_id, muted);
                }
            }
            MuteAction::None => {}
        }

        self.emit_snapshot();
    }

    pub fn set_volume_engine(
        &self,
        display_id: &str,
        mode: VolumeEngineMode,
        bound_audio_endpoint_id: Option<String>,
    ) {
        {
            let mut inner = self.inner.lock();
            let entry = inner
                .config
                .displays
                .entry(display_id.to_string())
                .or_default();
            entry.volume_engine_mode = mode;
            entry.bound_audio_endpoint_id = bound_audio_endpoint_id.filter(|s| !s.is_empty());
            inner.config_dirty_since = Some(Instant::now());
        }
        self.flush_config_if_due(true);
        self.emit_snapshot();
    }

    pub fn update_settings(&self, mut new_settings: AppSettings) -> AppSettings {
        new_settings.sanitize();

        let prev_autostart = self.inner.lock().config.settings.autostart;
        if prev_autostart != new_settings.autostart {
            if let Err(err) = autostart::set_autostart_enabled(new_settings.autostart) {
                log::warn!("Failed to update autostart registry: {err}");
                new_settings.autostart = autostart::is_autostart_enabled();
            }
        }

        let mut hw_writes: Vec<(String, u8, DdcBrightnessMethod)> = Vec::new();
        {
            let mut inner = self.inner.lock();
            inner.config.settings = new_settings.clone();

            let split = new_settings.split_point;
            let min_vis = new_settings.min_visibility_percent;

            for mon in &mut inner.monitors {
                let hw_supported = mon.brightness_source != BrightnessControlSource::SoftwareOnly;
                let mapping =
                    compute_brightness_mapping(mon.unified_brightness, split, min_vis, hw_supported);
                let hw_changed = mon.hardware_brightness != mapping.hardware_brightness;

                mon.hardware_brightness = mapping.hardware_brightness;
                mon.software_dim_percent = mapping.software_dim_percent;
                mon.overlay_alpha = mapping.overlay_alpha;

                if hw_supported
                    && hw_changed
                    && mon.probe.brightness_method != DdcBrightnessMethod::None
                {
                    hw_writes.push((
                        mon.info.id.clone(),
                        mapping.hardware_brightness,
                        mon.probe.brightness_method,
                    ));
                }
            }
            inner.config_dirty_since = Some(Instant::now());
        }

        if !hw_writes.is_empty() {
            let workers = self.workers.lock();
            for (id, hw, method) in hw_writes {
                if let Some(w) = workers.get(&id) {
                    w.queue_brightness(hw, method);
                }
            }
        }

        self.sync_overlays_from_state();
        self.flush_config_if_due(true);
        self.emit_snapshot();
        new_settings
    }

    pub fn emergency_restore_brightness(&self) {
        self.overlays.lock().clear_all();

        let mut hw_writes: Vec<(String, u8, DdcBrightnessMethod)> = Vec::new();
        let mut target_rect = MonitorRect::default();
        {
            let mut inner = self.inner.lock();
            let split = inner.config.settings.split_point;
            let min_vis = inner.config.settings.min_visibility_percent;
            let safe_unified = (split + (100.0 - split) * 0.6).clamp(60.0, 100.0);

            let mut updates: Vec<(String, f64, u8)> = Vec::new();
            for mon in &mut inner.monitors {
                if mon.info.is_primary || target_rect.width() == 0 {
                    target_rect = mon.info.rect;
                }
                let hw_supported = mon.brightness_source != BrightnessControlSource::SoftwareOnly;
                let restored_unified = mon.unified_brightness.max(safe_unified);
                let mapping =
                    compute_brightness_mapping(restored_unified, split, min_vis, hw_supported);

                mon.unified_brightness = mapping.unified_brightness;
                mon.hardware_brightness = mapping.hardware_brightness;
                mon.software_dim_percent = 0.0;
                mon.overlay_alpha = 0;

                if hw_supported && mon.probe.brightness_method != DdcBrightnessMethod::None {
                    hw_writes.push((
                        mon.info.id.clone(),
                        mapping.hardware_brightness,
                        mon.probe.brightness_method,
                    ));
                }
                updates.push((
                    mon.info.id.clone(),
                    mapping.unified_brightness,
                    mapping.hardware_brightness,
                ));
            }

            for (id, u, h) in updates {
                let entry = inner.config.displays.entry(id).or_default();
                entry.unified_brightness = Some(u);
                entry.last_hardware_brightness = Some(h);
            }
            inner.config_dirty_since = Some(Instant::now());
        }

        {
            let workers = self.workers.lock();
            for (id, hw, method) in hw_writes {
                if let Some(w) = workers.get(&id) {
                    w.queue_brightness(hw, method);
                }
            }
        }

        self.sync_overlays_from_state();
        self.flush_config_if_due(true);
        self.emit_snapshot();

        let lang = self.inner.lock().config.settings.language;
        self.trigger_osd(
            target_rect,
            OsdPayload {
                kind: "restore".to_string(),
                display_name: i18n::osd_all_displays(lang).to_string(),
                value: 100.0,
                muted: false,
                subtitle: i18n::osd_restore_subtitle(lang).to_string(),
            },
        );
    }

    /// Find the target monitor under the cursor (fallback to primary monitor).
    fn target_display_under_cursor(&self) -> Option<DisplayState> {
        let snap = self.snapshot();
        if snap.displays.is_empty() {
            return None;
        }
        let mut pt = POINT::default();
        let has_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };
        if has_cursor {
            if let Some(found) = snap
                .displays
                .iter()
                .find(|d| d.rect.contains_point(pt.x, pt.y))
            {
                return Some(found.clone());
            }
        }
        snap.displays
            .iter()
            .find(|d| d.is_primary)
            .cloned()
            .or_else(|| snap.displays.into_iter().next())
    }

    pub fn step_brightness(&self, delta: f64) {
        let Some(target) = self.target_display_under_cursor() else {
            return;
        };
        let next = (target.unified_brightness + delta).clamp(0.0, 100.0);
        self.set_brightness(&target.id, next, false);

        let snap = self.snapshot();
        let lang = snap.settings.language;
        if let Some(updated) = snap.displays.into_iter().find(|d| d.id == target.id) {
            let subtitle = i18n::osd_brightness_subtitle(
                lang,
                updated.hardware_brightness_supported,
                updated.hardware_brightness,
                updated.software_dim_percent,
            );
            self.trigger_osd(
                updated.rect,
                OsdPayload {
                    kind: "brightness".to_string(),
                    display_name: updated.name,
                    value: updated.unified_brightness,
                    muted: false,
                    subtitle,
                },
            );
        }
    }

    pub fn step_volume(&self, delta: i16) {
        let Some(target) = self.target_display_under_cursor() else {
            return;
        };
        if !target.volume_supported {
            return;
        }
        let next = (target.volume as i16 + delta).clamp(0, 100) as u8;
        self.set_volume(&target.id, next);

        let snap = self.snapshot();
        let lang = snap.settings.language;
        if let Some(updated) = snap.displays.into_iter().find(|d| d.id == target.id) {
            let eng = i18n::osd_volume_engine(lang, updated.active_volume_engine);
            self.trigger_osd(
                updated.rect,
                OsdPayload {
                    kind: "volume".to_string(),
                    display_name: updated.name,
                    value: updated.volume as f64,
                    muted: updated.muted,
                    subtitle: eng.to_string(),
                },
            );
        }
    }

    pub fn toggle_target_mute(&self) {
        let Some(target) = self.target_display_under_cursor() else {
            return;
        };
        if !target.volume_supported {
            return;
        }
        self.set_mute(&target.id, !target.muted);

        let snap = self.snapshot();
        let lang = snap.settings.language;
        if let Some(updated) = snap.displays.into_iter().find(|d| d.id == target.id) {
            self.trigger_osd(
                updated.rect,
                OsdPayload {
                    kind: "volume".to_string(),
                    display_name: updated.name,
                    value: updated.volume as f64,
                    muted: updated.muted,
                    subtitle: i18n::osd_mute_subtitle(lang, updated.muted).to_string(),
                },
            );
        }
    }

    fn trigger_osd(&self, monitor_rect: MonitorRect, payload: OsdPayload) {
        let show_osd = self.inner.lock().config.settings.show_osd;
        if !show_osd {
            return;
        }
        if let Some(main_win) = self.app.get_webview_window("main") {
            if main_win.is_visible().unwrap_or(false) {
                return;
            }
        }

        let Some(osd) = self.app.get_webview_window("osd") else {
            return;
        };

        if let Ok(size) = osd.outer_size() {
            let width = size.width as i32;
            let height = size.height as i32;
            if monitor_rect.width() > 0 {
                let x = monitor_rect.left + (monitor_rect.width() - width) / 2;
                let y = monitor_rect.bottom - height - 96;
                let _ = osd.set_position(Position::Physical(PhysicalPosition { x, y }));
            }
        }

        let _ = osd.emit("osd-update", payload);
        let _ = osd.show();
        let exempt = self.inner.lock().exempt_hwnds.clone();
        self.overlays.lock().update_exempt_hwnds(exempt);

        let seq = self.osd_seq.fetch_add(1, Ordering::SeqCst) + 1;
        let osd_handle = osd.clone();
        let app_handle = self.app.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(1600));
            if let Some(ctrl) = app_handle.try_state::<Arc<AppController>>() {
                if ctrl.osd_seq.load(Ordering::SeqCst) == seq {
                    let _ = osd_handle.hide();
                }
            }
        });
    }

    fn sync_overlays_from_state(&self) {
        let (targets, exclude, exempt) = {
            let inner = self.inner.lock();
            let targets = inner
                .monitors
                .iter()
                .map(|m| OverlayTarget {
                    monitor_id: m.info.id.clone(),
                    gdi_name: m.info.gdi_name.clone(),
                    rect: m.info.rect,
                    alpha: m.overlay_alpha,
                })
                .collect::<Vec<_>>();
            (
                targets,
                inner.config.settings.exclude_overlay_from_capture,
                inner.exempt_hwnds.clone(),
            )
        };
        self.overlays.lock().sync(targets, exclude, exempt);
    }

    pub fn emit_snapshot(&self) {
        if self.shutting_down.load(Ordering::SeqCst) {
            return;
        }
        let snap = self.snapshot();
        let _ = self.app.emit("displays-updated", snap);
    }

    pub fn flush_config_if_due(&self, force: bool) {
        let to_save = {
            let mut inner = self.inner.lock();
            let due = inner
                .config_dirty_since
                .map(|t| force || t.elapsed() >= Duration::from_millis(500))
                .unwrap_or(false);
            if due {
                inner.config_dirty_since = None;
                Some(inner.config.clone())
            } else {
                None
            }
        };

        if let Some(cfg) = to_save {
            if let Err(err) = config::save_config(&cfg) {
                log::warn!("Failed to persist config: {err}");
            }
        }
    }

    pub fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::SeqCst) {
            return;
        }
        self.flush_config_if_due(true);

        self.overlays.lock().clear_all();
        self.overlays.lock().shutdown();

        if let Some(mut watcher) = self.watcher.lock().take() {
            watcher.shutdown();
        }
        if let Some(mut wasapi) = self.wasapi.lock().take() {
            wasapi.shutdown();
        }

        let workers: Vec<MonitorWorker> = self.workers.lock().drain().map(|(_, v)| v).collect();
        for mut w in workers {
            w.shutdown();
        }
    }
}
