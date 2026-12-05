import { ShieldCheck, Sun, Volume2 } from "lucide-react";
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

  const Icon =
    payload.kind === "restore"
      ? ShieldCheck
      : payload.kind === "volume"
        ? Volume2
        : Sun;

  const pct = Math.max(0, Math.min(100, Math.round(payload.value)));

  return (
    <div className="w-full h-full px-3.5 py-2.5 flex items-center gap-3 text-white">
      <Icon
        className={`w-5 h-5 shrink-0 ${
          payload.kind === "restore" ? "text-amber-200" : "text-white/85"
        }`}
      />

      <div className="flex-1 min-w-0 space-y-1.5">
        <div className="flex items-center justify-between gap-2">
          <span className="text-[12px] font-medium text-white/90 truncate">
            {payload.displayName}
          </span>
          <span className="text-[11.5px] tabular-nums text-white/80 shrink-0">
            {payload.kind === "volume" && payload.muted ? "0%" : `${pct}%`}
          </span>
        </div>

        <div className="h-[6px] w-full rounded-full bg-white/[0.22] overflow-hidden">
          <div
            className="h-full rounded-full bg-white transition-all duration-75"
            style={{ width: `${payload.kind === "volume" && payload.muted ? 0 : pct}%` }}
          />
        </div>

        <div className="text-[10px] text-white/50 truncate">{payload.subtitle}</div>
      </div>
    </div>
  );
}
