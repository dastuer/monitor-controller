import { Volume2, VolumeX } from "lucide-react";
import { useEffect, useRef, useState } from "react";

interface VolumeSliderProps {
  label: string;
  unavailableLabel: string;
  volume: number;
  muted?: boolean;
  volumeSupported: boolean;
  onVolumeChange: (nextVolume: number) => void;
}

const KNOB_HALF_WIDTH = 11;

export function VolumeSlider({
  label,
  unavailableLabel,
  volume,
  muted = false,
  volumeSupported,
  onVolumeChange,
}: VolumeSliderProps) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState(false);
  const [localVol, setLocalVol] = useState(volume);

  useEffect(() => {
    if (!dragging) {
      setLocalVol(volume);
    }
  }, [volume, dragging]);

  const currentVol = dragging ? localVol : muted ? 0 : volume;
  const isSilent = volumeSupported && currentVol === 0;

  const updateFromClientX = (clientX: number) => {
    if (!volumeSupported) return;
    const el = trackRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const usableWidth = rect.width - KNOB_HALF_WIDTH * 2;
    if (usableWidth <= 0) return;
    const raw = Math.round(((clientX - (rect.left + KNOB_HALF_WIDTH)) / usableWidth) * 100);
    const clamped = Math.max(0, Math.min(100, raw));
    setLocalVol(clamped);
    onVolumeChange(clamped);
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!volumeSupported || e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    setDragging(true);
    updateFromClientX(e.clientX);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    updateFromClientX(e.clientX);
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    setDragging(false);
  };

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    if (!volumeSupported) return;
    e.preventDefault();
    const step = e.deltaY < 0 ? 2 : -2;
    const next = Math.max(0, Math.min(100, currentVol + step));
    setLocalVol(next);
    onVolumeChange(next);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (!volumeSupported) return;
    const step = e.shiftKey ? 5 : 2;
    if (e.key === "ArrowRight" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = Math.min(100, currentVol + step);
      setLocalVol(next);
      onVolumeChange(next);
    } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
      e.preventDefault();
      const next = Math.max(0, currentVol - step);
      setLocalVol(next);
      onVolumeChange(next);
    }
  };

  const frac = Math.max(0, Math.min(1, currentVol / 100));
  const knobCenterExpr = `calc(${KNOB_HALF_WIDTH}px + (100% - ${KNOB_HALF_WIDTH * 2}px) * ${frac})`;

  return (
    <div className="space-y-1.5">
      <div className="flex items-center justify-between text-[12px] leading-tight">
        <span className="text-white/90 font-medium">{label}</span>
        <span
          className={`tabular-nums ${
            volumeSupported ? "text-white font-semibold" : "text-white/55 font-normal"
          }`}
        >
          {volumeSupported ? `${currentVol}%` : unavailableLabel}
        </span>
      </div>

      <div className="flex items-center gap-2.5">
        {isSilent ? (
          <VolumeX className="w-[15px] h-[15px] shrink-0 text-red-400" strokeWidth={2} />
        ) : (
          <Volume2
            className={`w-[15px] h-[15px] shrink-0 ${
              volumeSupported ? "text-white/90" : "text-white/45"
            }`}
            strokeWidth={2}
          />
        )}

        <div
          ref={trackRef}
          role="slider"
          tabIndex={volumeSupported ? 0 : -1}
          aria-label={label}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={currentVol}
          aria-disabled={!volumeSupported}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onWheel={handleWheel}
          onKeyDown={handleKeyDown}
          className={`relative h-[18px] flex-1 flex items-center select-none outline-none group ${
            volumeSupported ? "cursor-pointer" : "cursor-not-allowed opacity-50"
          }`}
        >
          {/* Slim BetterDisplay track */}
          <div className="relative w-full h-[4px] rounded-full bg-white/[0.16] ring-1 ring-inset ring-white/[0.08] overflow-hidden pointer-events-none">
            {volumeSupported && currentVol > 0 && (
              <div
                className="absolute inset-y-0 left-0 rounded-l-full bg-white"
                style={{ width: knobCenterExpr }}
              />
            )}
          </div>

          {/* Sleek flat pill white BetterDisplay thumb knob */}
          {volumeSupported && (
            <div
              aria-hidden="true"
              className={`absolute top-1/2 -translate-x-1/2 -translate-y-1/2 z-20 w-[22px] h-[14px] rounded-full bg-white pointer-events-none transition-transform duration-75 shadow-[0_2px_6px_rgba(0,0,0,0.55),0_0_0_0.5px_rgba(0,0,0,0.2)] group-focus-visible:ring-2 group-focus-visible:ring-white/75 ${
                dragging ? "scale-[1.06]" : ""
              }`}
              style={{ left: knobCenterExpr }}
            />
          )}
        </div>
      </div>
    </div>
  );
}
