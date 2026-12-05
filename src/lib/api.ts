import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppSettings,
  ControllerSnapshot,
  OsdPayload,
  VolumeEngineMode,
} from "../types/display";

export async function getSnapshot(): Promise<ControllerSnapshot> {
  return invoke<ControllerSnapshot>("get_snapshot");
}

export async function refreshDisplays(): Promise<ControllerSnapshot> {
  return invoke<ControllerSnapshot>("refresh_displays");
}

export async function setBrightness(displayId: string, unified: number): Promise<void> {
  return invoke("set_brightness", { displayId, unified });
}

export async function setVolume(displayId: string, volume: number): Promise<void> {
  return invoke("set_volume", { displayId, volume });
}

export async function setMute(displayId: string, muted: boolean): Promise<void> {
  return invoke("set_mute", { displayId, muted });
}

export async function setVolumeEngine(
  displayId: string,
  mode: VolumeEngineMode,
  boundAudioEndpointId: string | null,
): Promise<void> {
  return invoke("set_volume_engine", {
    displayId,
    mode,
    boundAudioEndpointId,
  });
}

export async function updateSettings(settings: AppSettings): Promise<ControllerSnapshot> {
  return invoke<ControllerSnapshot>("update_settings", { settings });
}

export async function emergencyRestoreBrightness(): Promise<void> {
  return invoke("emergency_restore_brightness");
}

export async function hideMainWindow(): Promise<void> {
  return invoke("hide_main_window");
}

export async function setPopoverPinned(pinned: boolean): Promise<void> {
  return invoke("set_popover_pinned", { pinned });
}

export async function resizePopover(height: number): Promise<void> {
  return invoke("resize_popover", { height });
}

export function onDisplaysUpdated(
  cb: (snapshot: ControllerSnapshot) => void,
): Promise<UnlistenFn> {
  return listen<ControllerSnapshot>("displays-updated", (event) => cb(event.payload));
}

export function onOpenSettings(cb: () => void): Promise<UnlistenFn> {
  return listen("open-settings", () => cb());
}

export function onPopoverShown(cb: () => void): Promise<UnlistenFn> {
  return listen("popover-shown", () => cb());
}

export function onOsdUpdate(cb: (payload: OsdPayload) => void): Promise<UnlistenFn> {
  return listen<OsdPayload>("osd-update", (event) => cb(event.payload));
}
