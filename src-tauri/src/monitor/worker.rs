use crate::monitor::ddc::{DdcBrightnessMethod, DdcProbeResult, PhysicalMonitorHandle};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const DDC_THROTTLE: Duration = Duration::from_millis(55);
const DDC_RETRY_DELAY: Duration = Duration::from_millis(35);
const MAX_DDC_RETRIES: usize = 2;

/// Hardware I/O abstraction allowing deterministic unit tests for coalescing and retries.
pub trait HardwareIoBackend: Send + 'static {
    fn probe(&mut self) -> DdcProbeResult;
    fn set_brightness(&mut self, percent: u8, method: DdcBrightnessMethod) -> bool;
    fn set_volume(&mut self, percent: u8, max: u32) -> bool;
    fn set_mute(&mut self, muted: bool, uses_mccs_22: bool) -> bool;
    fn reopen(&mut self, _hmonitor: isize) -> bool {
        false
    }
}

/// Real Windows `dxva2.dll` + optional WMI internal-panel backend.
pub struct Win32MonitorBackend {
    hmonitor: isize,
    handle: Option<PhysicalMonitorHandle>,
    allow_wmi: bool,
}

impl Win32MonitorBackend {
    pub fn new(hmonitor: isize, allow_wmi: bool) -> Self {
        Self {
            hmonitor,
            handle: None,
            allow_wmi,
        }
    }

    fn ensure_handle(&mut self) -> Option<&PhysicalMonitorHandle> {
        if self.handle.is_none() {
            self.handle = PhysicalMonitorHandle::open(self.hmonitor);
        }
        self.handle.as_ref()
    }
}

impl HardwareIoBackend for Win32MonitorBackend {
    fn probe(&mut self) -> DdcProbeResult {
        // Retry with handle reopen across short backoff intervals so monitors still waking from
        // standby or settling after an HDMI HPD event reliably expose DDC/CI capabilities.
        const RETRY_DELAYS_MS: [u64; 3] = [0, 300, 750];
        for (idx, delay_ms) in RETRY_DELAYS_MS.iter().enumerate() {
            if *delay_ms > 0 {
                thread::sleep(Duration::from_millis(*delay_ms));
                self.handle = PhysicalMonitorHandle::open(self.hmonitor);
            }
            if let Some(h) = self.ensure_handle() {
                let res = h.probe();
                if res.brightness_method != DdcBrightnessMethod::None || res.volume_supported {
                    return res;
                }
            }
            if idx == 0 && self.allow_wmi {
                if let Some(level) = crate::monitor::wmi_brightness::get_internal_brightness() {
                    return DdcProbeResult {
                        brightness_method: DdcBrightnessMethod::HighLevel { min: 0, max: 100 },
                        brightness_percent: Some(level),
                        ..Default::default()
                    };
                }
            }
        }
        if self.allow_wmi {
            if let Some(level) = crate::monitor::wmi_brightness::get_internal_brightness() {
                return DdcProbeResult {
                    brightness_method: DdcBrightnessMethod::HighLevel { min: 0, max: 100 },
                    brightness_percent: Some(level),
                    ..Default::default()
                };
            }
        }
        DdcProbeResult::default()
    }

    fn set_brightness(&mut self, percent: u8, method: DdcBrightnessMethod) -> bool {
        if let Some(h) = self.ensure_handle() {
            if h.set_brightness(percent, method) {
                return true;
            }
        }
        if self.allow_wmi {
            return crate::monitor::wmi_brightness::set_internal_brightness(percent);
        }
        false
    }

    fn set_volume(&mut self, percent: u8, max: u32) -> bool {
        match self.ensure_handle() {
            Some(h) => h.set_volume(percent, max),
            None => false,
        }
    }

    fn set_mute(&mut self, muted: bool, uses_mccs_22: bool) -> bool {
        match self.ensure_handle() {
            Some(h) => h.set_mute(muted, uses_mccs_22),
            None => false,
        }
    }

    fn reopen(&mut self, hmonitor: isize) -> bool {
        if hmonitor != 0 {
            self.hmonitor = hmonitor;
        }
        self.handle = PhysicalMonitorHandle::open(self.hmonitor);
        self.handle.is_some()
    }
}

#[derive(Debug, Default)]
struct PendingState {
    brightness: Option<(u8, DdcBrightnessMethod)>,
    volume: Option<(u8, u32)>,
    mute: Option<(bool, bool)>,
    reopen_hmonitor: Option<isize>,
    reprobe: bool,
    shutdown: bool,
}

impl PendingState {
    fn has_work(&self) -> bool {
        self.brightness.is_some()
            || self.volume.is_some()
            || self.mute.is_some()
            || self.reopen_hmonitor.is_some()
            || self.reprobe
            || self.shutdown
    }
}

/// Dedicated per-monitor background worker using Latest-Value-Wins coalescing & I2C throttling.
pub struct MonitorWorker {
    shared: Arc<(Mutex<PendingState>, Condvar)>,
    join: Option<JoinHandle<()>>,
}

impl MonitorWorker {
    /// Spawn a worker with a custom backend and reusable callback invoked whenever probe/reprobe completes.
    pub fn spawn_with_backend<B, F>(mut backend: B, throttle: Duration, on_probe: F) -> Self
    where
        B: HardwareIoBackend,
        F: Fn(DdcProbeResult) + Send + 'static,
    {
        let shared = Arc::new((Mutex::new(PendingState::default()), Condvar::new()));
        let worker_shared = Arc::clone(&shared);

        let join = thread::spawn(move || {
            let probe = backend.probe();
            on_probe(probe);

            let (lock, cv) = &*worker_shared;
            let mut last_write = Instant::now() - throttle;

            loop {
                let (brightness, volume, mute, reopen_hmonitor, reprobe, shutdown) = {
                    let mut guard = lock.lock().unwrap();
                    while !guard.has_work() {
                        guard = cv.wait(guard).unwrap();
                    }
                    let b = guard.brightness.take();
                    let v = guard.volume.take();
                    let m = guard.mute.take();
                    let r = guard.reopen_hmonitor.take();
                    let rp = guard.reprobe;
                    guard.reprobe = false;
                    let s = guard.shutdown;
                    (b, v, m, r, rp, s)
                };

                if shutdown {
                    break;
                }

                if let Some(hm) = reopen_hmonitor {
                    backend.reopen(hm);
                }

                if reprobe {
                    if reopen_hmonitor.is_none() {
                        let _ = backend.reopen(0);
                    }
                    let next_probe = backend.probe();
                    on_probe(next_probe);
                }

                if brightness.is_none() && volume.is_none() && mute.is_none() {
                    continue;
                }

                // Throttle rapid slider bursts so slow monitor I2C buses aren't flooded.
                let elapsed = last_write.elapsed();
                if elapsed < throttle {
                    thread::sleep(throttle - elapsed);
                    // Re-check for even newer values that arrived during the throttle sleep.
                    let mut guard = lock.lock().unwrap();
                    if guard.shutdown {
                        break;
                    }
                    let newer_b = guard.brightness.take().or(brightness);
                    let newer_v = guard.volume.take().or(volume);
                    let newer_m = guard.mute.take().or(mute);
                    drop(guard);

                    if let Some((pct, method)) = newer_b {
                        Self::write_with_retry(&mut backend, |b| b.set_brightness(pct, method));
                    }
                    if let Some((pct, max)) = newer_v {
                        Self::write_with_retry(&mut backend, |b| b.set_volume(pct, max));
                    }
                    if let Some((muted, mccs22)) = newer_m {
                        Self::write_with_retry(&mut backend, |b| b.set_mute(muted, mccs22));
                    }
                } else {
                    if let Some((pct, method)) = brightness {
                        Self::write_with_retry(&mut backend, |b| b.set_brightness(pct, method));
                    }
                    if let Some((pct, max)) = volume {
                        Self::write_with_retry(&mut backend, |b| b.set_volume(pct, max));
                    }
                    if let Some((muted, mccs22)) = mute {
                        Self::write_with_retry(&mut backend, |b| b.set_mute(muted, mccs22));
                    }
                }

                last_write = Instant::now();
            }
        });

        Self {
            shared,
            join: Some(join),
        }
    }

    pub fn spawn_win32<F>(hmonitor: isize, allow_wmi: bool, on_probe: F) -> Self
    where
        F: Fn(DdcProbeResult) + Send + 'static,
    {
        Self::spawn_with_backend(
            Win32MonitorBackend::new(hmonitor, allow_wmi),
            DDC_THROTTLE,
            on_probe,
        )
    }

    fn write_with_retry<B: HardwareIoBackend, F: Fn(&mut B) -> bool>(backend: &mut B, op: F) {
        for attempt in 0..=MAX_DDC_RETRIES {
            if op(backend) {
                return;
            }
            if attempt == 0 {
                let _ = backend.reopen(0);
            }
            if attempt < MAX_DDC_RETRIES {
                thread::sleep(DDC_RETRY_DELAY);
            }
        }
    }

    pub fn queue_brightness(&self, percent: u8, method: DdcBrightnessMethod) {
        let (lock, cv) = &*self.shared;
        let mut guard = lock.lock().unwrap();
        guard.brightness = Some((percent.min(100), method));
        cv.notify_one();
    }

    pub fn queue_volume(&self, percent: u8, max: u32) {
        let (lock, cv) = &*self.shared;
        let mut guard = lock.lock().unwrap();
        guard.volume = Some((percent.min(100), max));
        cv.notify_one();
    }

    pub fn queue_mute(&self, muted: bool, uses_mccs_22: bool) {
        let (lock, cv) = &*self.shared;
        let mut guard = lock.lock().unwrap();
        guard.mute = Some((muted, uses_mccs_22));
        cv.notify_one();
    }

    pub fn update_hmonitor(&self, hmonitor: isize) {
        let (lock, cv) = &*self.shared;
        let mut guard = lock.lock().unwrap();
        guard.reopen_hmonitor = Some(hmonitor);
        cv.notify_one();
    }

    /// Reopen the physical handle (optionally with an updated `HMONITOR`) and re-run DDC/CI probe.
    pub fn request_reprobe(&self, hmonitor: Option<isize>) {
        let (lock, cv) = &*self.shared;
        let mut guard = lock.lock().unwrap();
        if let Some(hm) = hmonitor {
            if hm != 0 {
                guard.reopen_hmonitor = Some(hm);
            }
        }
        guard.reprobe = true;
        cv.notify_one();
    }

    pub fn shutdown(&mut self) {
        {
            let (lock, cv) = &*self.shared;
            let mut guard = lock.lock().unwrap();
            guard.shutdown = true;
            cv.notify_all();
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

impl Drop for MonitorWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    struct MockDdcBackend {
        writes: Arc<Mutex<Vec<u8>>>,
        fail_first_n: usize,
        attempts: usize,
        probe_calls: usize,
        fail_first_probe: bool,
        done_tx: Option<mpsc::Sender<()>>,
    }

    impl HardwareIoBackend for MockDdcBackend {
        fn probe(&mut self) -> DdcProbeResult {
            self.probe_calls += 1;
            if self.fail_first_probe && self.probe_calls == 1 {
                return DdcProbeResult::default();
            }
            DdcProbeResult {
                brightness_method: DdcBrightnessMethod::Vcp { max: 100 },
                brightness_percent: Some(50),
                ..Default::default()
            }
        }

        fn set_brightness(&mut self, percent: u8, _method: DdcBrightnessMethod) -> bool {
            self.attempts += 1;
            if self.attempts <= self.fail_first_n {
                return false;
            }
            self.writes.lock().unwrap().push(percent);
            if percent == 99 {
                if let Some(tx) = self.done_tx.take() {
                    let _ = tx.send(());
                }
            }
            true
        }

        fn set_volume(&mut self, _percent: u8, _max: u32) -> bool {
            true
        }

        fn set_mute(&mut self, _muted: bool, _uses_mccs_22: bool) -> bool {
            true
        }
    }

    #[test]
    fn coalesces_rapid_bursts_and_retries_transient_failures() {
        let writes = Arc::new(Mutex::new(Vec::new()));
        let (probe_tx, probe_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();

        let backend = MockDdcBackend {
            writes: Arc::clone(&writes),
            fail_first_n: 1,
            attempts: 0,
            probe_calls: 0,
            fail_first_probe: false,
            done_tx: Some(done_tx),
        };

        let mut worker =
            MonitorWorker::spawn_with_backend(backend, Duration::from_millis(25), move |p| {
                let _ = probe_tx.send(p);
            });

        let probed = probe_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(probed.brightness_percent, Some(50));

        // Burst 0..=99 without waiting; intermediate values should coalesce.
        for v in 0..=99u8 {
            worker.queue_brightness(v, DdcBrightnessMethod::Vcp { max: 100 });
        }

        done_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        worker.shutdown();

        let recorded = writes.lock().unwrap().clone();
        assert!(!recorded.is_empty());
        assert_eq!(*recorded.last().unwrap(), 99);
        assert!(
            recorded.len() < 10,
            "expected coalescing to drop intermediate writes, got {:?}",
            recorded
        );
    }

    #[test]
    fn recovers_hardware_brightness_on_reprobe_after_initial_standby_failure() {
        let (probe_tx, probe_rx) = mpsc::channel();
        let backend = MockDdcBackend {
            writes: Arc::new(Mutex::new(Vec::new())),
            fail_first_n: 0,
            attempts: 0,
            probe_calls: 0,
            fail_first_probe: true,
            done_tx: None,
        };

        let mut worker =
            MonitorWorker::spawn_with_backend(backend, Duration::from_millis(15), move |p| {
                let _ = probe_tx.send(p);
            });

        // Initial probe fails (simulates monitor in standby).
        let first = probe_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(first.brightness_method, DdcBrightnessMethod::None);

        // Requesting reprobe after display wake recovers DDC brightness cleanly.
        worker.request_reprobe(Some(0x10001));
        let second = probe_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(second.brightness_method, DdcBrightnessMethod::Vcp { max: 100 });
        assert_eq!(second.brightness_percent, Some(50));
        worker.shutdown();
    }
}
