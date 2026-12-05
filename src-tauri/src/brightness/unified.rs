/// Result of mapping a unified [0, 100] brightness value into hardware & software segments.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrightnessMapping {
    pub unified_brightness: f64,
    pub hardware_brightness: u8,
    pub software_dim_percent: f64,
    pub overlay_alpha: u8,
}

const MAX_SAFE_ALPHA: f64 = 230.0;
const PERCEPTUAL_GAMMA: f64 = 1.6;

/// Compute hardware brightness (0..=100) and software overlay alpha from a unified slider value.
pub fn compute_brightness_mapping(
    unified: f64,
    split_point: f64,
    min_visibility_percent: f64,
    hardware_supported: bool,
) -> BrightnessMapping {
    let unified = if unified.is_finite() {
        unified.clamp(0.0, 100.0)
    } else {
        100.0
    };
    let split = if split_point.is_finite() {
        split_point.clamp(10.0, 60.0)
    } else {
        30.0
    };
    let min_vis = if min_visibility_percent.is_finite() {
        min_visibility_percent.clamp(8.0, 50.0)
    } else {
        10.0
    };

    let max_alpha = ((1.0 - min_vis / 100.0) * 255.0)
        .round()
        .clamp(30.0, MAX_SAFE_ALPHA);

    if !hardware_supported {
        let dim_fraction = ((100.0 - unified) / 100.0).clamp(0.0, 1.0);
        let alpha = compute_alpha_from_dim_fraction(dim_fraction, max_alpha);
        let software_dim_percent = (alpha as f64 / 255.0) * 100.0;
        return BrightnessMapping {
            unified_brightness: unified,
            hardware_brightness: 0,
            software_dim_percent,
            overlay_alpha: alpha,
        };
    }

    if unified >= split - 0.0001 {
        let hw_ratio = ((unified - split) / (100.0 - split)).clamp(0.0, 1.0);
        let hardware_brightness = (hw_ratio * 100.0).round().clamp(0.0, 100.0) as u8;
        return BrightnessMapping {
            unified_brightness: unified,
            hardware_brightness,
            software_dim_percent: 0.0,
            overlay_alpha: 0,
        };
    }

    let dim_fraction = ((split - unified) / split).clamp(0.0, 1.0);
    let alpha = compute_alpha_from_dim_fraction(dim_fraction, max_alpha);
    let software_dim_percent = (alpha as f64 / 255.0) * 100.0;

    BrightnessMapping {
        unified_brightness: unified,
        hardware_brightness: 0,
        software_dim_percent,
        overlay_alpha: alpha,
    }
}

fn compute_alpha_from_dim_fraction(dim_fraction: f64, max_alpha: f64) -> u8 {
    if dim_fraction <= 0.0001 {
        return 0;
    }
    let curved = dim_fraction.powf(PERCEPTUAL_GAMMA) * max_alpha;
    // Guarantee at least alpha=1 once strictly inside the software dimming zone.
    (curved.round().clamp(1.0, max_alpha)) as u8
}

/// Convert a probed hardware brightness (0..=100) into the matching unified slider coordinate.
pub fn unified_from_hardware(hardware_brightness: u8, split_point: f64) -> f64 {
    let split = split_point.clamp(10.0, 60.0);
    let hw = (hardware_brightness.min(100) as f64) / 100.0;
    (split + hw * (100.0 - split)).clamp(split, 100.0)
}

/// Resolve initial unified brightness on startup without causing unexpected flashes.
pub fn resolve_initial_unified_brightness(
    hardware_supported: bool,
    probed_hw: Option<u8>,
    saved_unified: Option<f64>,
    saved_last_hw: Option<u8>,
    split_point: f64,
) -> f64 {
    let split = split_point.clamp(10.0, 60.0);
    if !hardware_supported {
        return saved_unified.unwrap_or(100.0).clamp(0.0, 100.0);
    }

    match (probed_hw, saved_unified, saved_last_hw) {
        (Some(hw), Some(prev_unified), Some(prev_hw)) => {
            // Keep software dim state only if real hardware brightness hasn't been changed externally.
            if hw.abs_diff(prev_hw) <= 2 {
                prev_unified.clamp(0.0, 100.0)
            } else {
                unified_from_hardware(hw, split)
            }
        }
        (Some(hw), Some(prev_unified), None) if prev_unified < split && hw <= 2 => {
            prev_unified.clamp(0.0, 100.0)
        }
        (Some(hw), _, _) => unified_from_hardware(hw, split),
        (None, Some(prev_unified), _) => prev_unified.clamp(0.0, 100.0),
        (None, None, _) => 100.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn right_segment_drives_hardware_only_with_zero_overlay() {
        let at_split = compute_brightness_mapping(30.0, 30.0, 10.0, true);
        assert_eq!(at_split.hardware_brightness, 0);
        assert_eq!(at_split.overlay_alpha, 0);
        assert_eq!(at_split.software_dim_percent, 0.0);

        let mid = compute_brightness_mapping(65.0, 30.0, 10.0, true);
        assert_eq!(mid.hardware_brightness, 50);
        assert_eq!(mid.overlay_alpha, 0);

        let max = compute_brightness_mapping(100.0, 30.0, 10.0, true);
        assert_eq!(max.hardware_brightness, 100);
        assert_eq!(max.overlay_alpha, 0);
    }

    #[test]
    fn left_segment_locks_hardware_zero_and_caps_overlay_safely() {
        let shallow = compute_brightness_mapping(25.0, 30.0, 10.0, true);
        assert_eq!(shallow.hardware_brightness, 0);
        assert!(shallow.overlay_alpha > 0);

        let deep = compute_brightness_mapping(5.0, 30.0, 10.0, true);
        assert_eq!(deep.hardware_brightness, 0);
        assert!(deep.overlay_alpha > shallow.overlay_alpha);

        let floor = compute_brightness_mapping(0.0, 30.0, 10.0, true);
        assert_eq!(floor.hardware_brightness, 0);
        assert_eq!(floor.overlay_alpha, 230); // 90% of 255 = 229.5 -> 230

        // Even if user passes lower min visibility, global safety cap holds <= 230.
        let extreme = compute_brightness_mapping(0.0, 30.0, 1.0, true);
        assert!(extreme.overlay_alpha <= 230);
    }

    #[test]
    fn software_only_monitors_use_full_range_monotonically() {
        let full = compute_brightness_mapping(100.0, 30.0, 10.0, false);
        assert_eq!(full.overlay_alpha, 0);

        let half = compute_brightness_mapping(50.0, 30.0, 10.0, false);
        let low = compute_brightness_mapping(0.0, 30.0, 10.0, false);
        assert!(half.overlay_alpha > 0 && half.overlay_alpha < low.overlay_alpha);
        assert_eq!(low.overlay_alpha, 230);
    }

    #[test]
    fn startup_restores_external_hardware_changes() {
        // User raised monitor hardware brightness physically from 50 -> 80 while app closed.
        let resolved = resolve_initial_unified_brightness(true, Some(80), Some(65.0), Some(50), 30.0);
        assert!((resolved - 86.0).abs() < 0.1);

        // Hardware unchanged at 0 -> preserves user's saved software dim level 15.
        let kept = resolve_initial_unified_brightness(true, Some(0), Some(15.0), Some(0), 30.0);
        assert_eq!(kept, 15.0);
    }
}
