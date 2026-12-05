use crate::models::{ActiveVolumeEngine, AudioEndpointInfo, VolumeEngineMode};

/// Resolve which volume engine actively drives a display based on user preference and capabilities.
pub fn resolve_volume_engine(
    mode: VolumeEngineMode,
    ddc_supported: bool,
    matched_wasapi: Option<&AudioEndpointInfo>,
) -> ActiveVolumeEngine {
    match mode {
        VolumeEngineMode::Auto => {
            if ddc_supported {
                ActiveVolumeEngine::Ddc
            } else if matched_wasapi.is_some() {
                ActiveVolumeEngine::Wasapi
            } else {
                ActiveVolumeEngine::None
            }
        }
        VolumeEngineMode::DdcOnly => {
            if ddc_supported {
                ActiveVolumeEngine::Ddc
            } else {
                ActiveVolumeEngine::None
            }
        }
        VolumeEngineMode::WasapiOnly => {
            if matched_wasapi.is_some() {
                ActiveVolumeEngine::Wasapi
            } else {
                ActiveVolumeEngine::None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_ep() -> AudioEndpointInfo {
        AudioEndpointInfo {
            id: "ep1".to_string(),
            friendly_name: "HDMI Audio".to_string(),
            device_desc: String::new(),
            is_hdmi_display_audio: true,
            is_default: true,
            volume: 50,
            muted: false,
        }
    }

    #[test]
    fn resolves_auto_and_manual_modes_correctly() {
        let ep = sample_ep();
        assert_eq!(
            resolve_volume_engine(VolumeEngineMode::Auto, true, Some(&ep)),
            ActiveVolumeEngine::Ddc
        );
        assert_eq!(
            resolve_volume_engine(VolumeEngineMode::Auto, false, Some(&ep)),
            ActiveVolumeEngine::Wasapi
        );
        assert_eq!(
            resolve_volume_engine(VolumeEngineMode::WasapiOnly, true, Some(&ep)),
            ActiveVolumeEngine::Wasapi
        );
        assert_eq!(
            resolve_volume_engine(VolumeEngineMode::DdcOnly, false, Some(&ep)),
            ActiveVolumeEngine::None
        );
    }
}
