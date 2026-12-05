import { ShieldCheck, Sun, Volume2, VolumeX } from "lucide-react";
import { useEffect, useState } from "react";
import { onOsdUpdate } from "../lib/api";
import type { OsdPayload } from "../types/display";

export function OsdToast() {
  const [payload, setPayload] = useState<OsdPayload | null>(null);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onOsdUpdate((next) => {
      setPayload(next);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  if (!payload) {
    return null;
  }

  const pct = Math.max(0, Math.min(100, Math.round(payload.value)));
  const isSilentVolume = payload.kind === "volume" && (payload.muted || pct === 0);

  const Icon =
    payload.kind === "restore"
      ? ShieldCheck
      : payload.kind === "volume"
        ? isSilentVolume
          ? VolumeX
          : Volume2
        : Sun;

  return (
    <div className="w-full h-full px-3.5 py-2.5 flex items-center gap-3 text-white">
      <Icon
        className={`w-5 h-5 shrink-0 ${
          payload.kind === "restore"
            ? "text-amber-200"
            : isSilentVolume
              ? "text-red-400"
              : "text-white/95"
        }`}
      />

      <div className="flex-1 min-w-0 space-y-1.5">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12px] font-semibold text-white truncate">
            {payload.displayName}
          </span>
          <span className="text-[12px] font-semibold tabular-nums text-white/95 shrink-0">
            {payload.kind === "volume" && payload.muted ? "0%" : `${pct}%`}
          </span>
        </div>

        <div className="h-[4px] w-full rounded-full bg-white/[0.16] ring-1 ring-inset ring-white/[0.08] overflow-hidden">
          <div
            className="h-full rounded-full bg-white transition-all duration-75"
            style={{ width: `${payload.kind === "volume" && payload.muted ? 0 : pct}%` }}
          />
        </div>

        <div className="text-[10.5px] text-white/70 truncate">{payload.subtitle}</div>
      </div>
    </div>
  );
}
