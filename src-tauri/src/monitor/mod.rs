pub mod ddc;
pub mod discovery;
pub mod watcher;
pub mod wmi_brightness;
pub mod worker;

pub use discovery::{discover_monitors, DiscoveredMonitor};
