import type { AppLanguage, DisplayState } from "../types/display";

/**
 * Clamp and optionally snap a unified slider coordinate to the hardware/software split point
 * so users can reliably return to "0% hardware, 0% software overlay" when dragging.
 */
export function applySplitPointSnap(
  rawValue: number,
  splitPoint: number,
  hardwareSupported: boolean,
  snapThreshold = 1.6,
): number {
  const clamped = Math.max(0, Math.min(100, rawValue));
  if (clamped >= 98.8) {
    return 100;
  }
  if (clamped <= 1.2) {
    return 0;
  }
  if (!hardwareSupported) {
    return Math.round(clamped * 10) / 10;
  }
  if (Math.abs(clamped - splitPoint) <= snapThreshold) {
    return splitPoint;
  }
  return Math.round(clamped * 10) / 10;
}

export interface BrightnessPresentation {
  inSoftwareZone: boolean;
  badgeText: string;
  detailText: string;
  hardwarePercent: number;
  softwareDimPercent: number;
}

/**
 * Compute live preview brightness metrics locally during smooth 60fps pointer drags.
 */
export function describeBrightnessPreview(
  unified: number,
  splitPoint: number,
  minVisibilityPercent: number,
  hardwareSupported: boolean,
  language: AppLanguage = "zh-CN",
): BrightnessPresentation {
  const clamped = Math.max(0, Math.min(100, unified));
  const split = Math.max(10, Math.min(60, splitPoint));
  const minVis = Math.max(8, Math.min(50, minVisibilityPercent));
  const maxDimPct = Math.min(90.2, Math.max(12, 100 - minVis));
  const isEn = language === "en";

  if (!hardwareSupported) {
    const frac = (100 - clamped) / 100;
    const dim = frac <= 0.001 ? 0 : Math.max(1, Math.round(Math.pow(frac, 1.6) * maxDimPct));
    return {
      inSoftwareZone: dim > 0,
      badgeText: dim > 0 ? (isEn ? `Dim ${dim}%` : `调暗 ${dim}%`) : "100%",
      detailText:
        dim > 0
          ? isEn
            ? `Software dim only ${dim}% (hardware unavailable)`
            : `仅软件调暗 ${dim}%（硬件不可用）`
          : isEn
            ? "Native brightness (no dimming)"
            : "原画面无调暗",
      hardwarePercent: 0,
      softwareDimPercent: dim,
    };
  }

  if (clamped >= split - 0.01) {
    const hw = Math.round(((clamped - split) / (100 - split)) * 100);
    return {
      inSoftwareZone: false,
      badgeText: isEn ? `HW ${hw}%` : `硬件 ${hw}%`,
      detailText: isEn
        ? `Lossless hardware backlight ${hw}% · Software dimming off`
        : `无损硬件背光 ${hw}% · 软件遮罩关闭`,
      hardwarePercent: hw,
      softwareDimPercent: 0,
    };
  }

  const frac = Math.max(0, Math.min(1, (split - clamped) / split));
  const dim = frac <= 0.001 ? 0 : Math.max(1, Math.round(Math.pow(frac, 1.6) * maxDimPct));
  return {
    inSoftwareZone: true,
    badgeText: isEn ? `Dim ${dim}%` : `调暗 ${dim}%`,
    detailText: isEn
      ? `Hardware backlight 0% · Software dim ${dim}%`
      : `硬件背光 0% · 软件调暗 ${dim}%`,
    hardwarePercent: 0,
    softwareDimPercent: dim,
  };
}

export function describeDisplayBrightness(
  display: DisplayState,
  splitPoint: number,
  minVisibilityPercent: number,
  language: AppLanguage = "zh-CN",
): BrightnessPresentation {
  return describeBrightnessPreview(
    display.unifiedBrightness,
    splitPoint,
    minVisibilityPercent,
    display.hardwareBrightnessSupported,
    language,
  );
}
