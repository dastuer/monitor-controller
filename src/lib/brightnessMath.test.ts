import { describe, expect, it } from "vitest";
import { applySplitPointSnap, describeBrightnessPreview } from "./brightnessMath";

describe("brightnessMath", () => {
  it("snaps near split point and slider extremes", () => {
    expect(applySplitPointSnap(31.2, 30, true)).toBe(30);
    expect(applySplitPointSnap(28.9, 30, true)).toBe(30);
    expect(applySplitPointSnap(35.0, 30, true)).toBe(35);
    expect(applySplitPointSnap(31.2, 30, false)).toBe(31.2);
    expect(applySplitPointSnap(99.1, 30, false)).toBe(100);
    expect(applySplitPointSnap(0.8, 30, true)).toBe(0);
  });

  it("formats hardware and software zones clearly", () => {
    const hw = describeBrightnessPreview(65, 30, 10, true);
    expect(hw.inSoftwareZone).toBe(false);
    expect(hw.hardwarePercent).toBe(50);
    expect(hw.softwareDimPercent).toBe(0);
    expect(hw.badgeText).toBe("硬件 50%");

    const atSplit = describeBrightnessPreview(30, 30, 10, true);
    expect(atSplit.inSoftwareZone).toBe(false);
    expect(atSplit.hardwarePercent).toBe(0);

    const sw = describeBrightnessPreview(0, 30, 10, true);
    expect(sw.inSoftwareZone).toBe(true);
    expect(sw.hardwarePercent).toBe(0);
    expect(sw.softwareDimPercent).toBe(90);
    expect(sw.badgeText).toBe("调暗 90%");

    const hwEn = describeBrightnessPreview(65, 30, 10, true, "en");
    expect(hwEn.badgeText).toBe("HW 50%");
    const swEn = describeBrightnessPreview(0, 30, 10, true, "en");
    expect(swEn.badgeText).toBe("Dim 90%");
  });

  it("handles software-only monitors across full range", () => {
    const full = describeBrightnessPreview(100, 30, 10, false);
    expect(full.softwareDimPercent).toBe(0);

    const dimmed = describeBrightnessPreview(0, 30, 10, false);
    expect(dimmed.softwareDimPercent).toBe(90);
  });
});
