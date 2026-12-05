import { describe, expect, it } from "vitest";
import { getMessages, MESSAGES, resolveLanguage } from "./i18n";

function collectLeafValues(obj: Record<string, unknown>): string[] {
  const values: string[] = [];
  for (const val of Object.values(obj)) {
    if (typeof val === "string") {
      values.push(val);
    } else if (val && typeof val === "object") {
      values.push(...collectLeafValues(val as Record<string, unknown>));
    }
  }
  return values;
}

describe("i18n", () => {
  it("resolves supported languages and falls back to zh-CN", () => {
    expect(resolveLanguage("zh-CN")).toBe("zh-CN");
    expect(resolveLanguage("en")).toBe("en");
    expect(resolveLanguage(undefined)).toBe("zh-CN");
    expect(resolveLanguage("fr")).toBe("zh-CN");
  });

  it("provides complete non-empty message sets for zh-CN and en", () => {
    const zh = getMessages("zh-CN");
    const en = getMessages("en");

    expect(zh.display.brightnessLabel).toBe("亮度");
    expect(en.display.brightnessLabel).toBe("Brightness");
    expect(zh.display.volumeLabel).toBe("音量");
    expect(en.display.volumeLabel).toBe("Volume");

    const zhLeaves = collectLeafValues(MESSAGES["zh-CN"] as unknown as Record<string, unknown>);
    const enLeaves = collectLeafValues(MESSAGES.en as unknown as Record<string, unknown>);
    expect(zhLeaves.length).toBe(enLeaves.length);
    expect(zhLeaves.every((s) => s.trim().length > 0)).toBe(true);
    expect(enLeaves.every((s) => s.trim().length > 0)).toBe(true);
  });
});
