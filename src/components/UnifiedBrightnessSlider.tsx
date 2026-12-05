import { Sun } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { applySplitPointSnap } from "../lib/brightnessMath";

interface UnifiedBrightnessSliderProps {
  label: string;
  value: number;
  splitPoint: number;
  minVisibilityPercent: number;
  hardwareSupported: boolean;
  onChange: (nextUnified: number) => void;
}

const KNOB_HALF_WIDTH = 11; // 22px wide x 20px tall macOS BetterDisplay pill-circle knob

export function UnifiedBrightnessSlider({
  label,
  value,
  splitPoint,
  hardwareSupported,
  onChange,
}: UnifiedBrightnessSliderProps) {
  const trackRef = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState(false);
  const [localValue, setLocalValue] = useState(value);

  useEffect(() => {
    if (!dragging) {
      setLocalValue(value);
    }
  }, [value, dragging]);

  const currentVal = dragging ? localValue : value;
  const totalPercent = Math.round(currentVal);

  const updateFromClientX = (clientX: number, snap = true) => {
    const el = trackRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const usableWidth = rect.width - KNOB_HALF_WIDTH * 2;
    if (usableWidth <= 0) return;
    const raw = ((clientX - (rect.left + KNOB_HALF_WIDTH)) / usableWidth) * 100;
    const next = snap
      ? applySplitPointSnap(raw, splitPoint, hardwareSupported)
      : Math.max(0, Math.min(100, Math.round(raw * 10) / 10));
    setLocalValue(next);
    onChange(next);
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    setDragging(true);
    updateFromClientX(e.clientX, true);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    updateFromClientX(e.clientX, true);
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!dragging) return;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    setDragging(false);
  };

  const handleWheel = (e: React.WheelEvent<HTMLDivElement>) => {
    e.preventDefault();
    const step = e.deltaY < 0 ? 2 : -2;
    const next = applySplitPointSnap(currentVal + step, splitPoint, hardwareSupported, 0.8);
    setLocalValue(next);
    onChange(next);
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 5 : 2;
    if (e.key === "ArrowRight" || e.key === "ArrowUp") {
      e.preventDefault();
      const next = Math.min(100, currentVal + step);
      setLocalValue(next);
      onChange(next);
    } else if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
      e.preventDefault();
      const next = Math.max(0, currentVal - step);
      setLocalValue(next);
      onChange(next);
    }
  };

  const frac = Math.max(0, Math.min(1, currentVal / 100));
  const splitFrac = Math.max(0.1, Math.min(0.6, splitPoint / 100));
  const splitCenterExpr = `calc(${KNOB_HALF_WIDTH}px + (100% - ${KNOB_HALF_WIDTH * 2}px) * ${splitFrac})`;
  const knobCenterExpr = `calc(${KNOB_HALF_WIDTH}px + (100% - ${KNOB_HALF_WIDTH * 2}px) * ${frac})`;

  const swFillWidthExpr =
    currentVal <= 0.1
      ? "0px"
      : hardwareSupported && currentVal > splitPoint
        ? splitCenterExpr
        : knobCenterExpr;

  const hwFillWidthExpr =
    hardwareSupported && currentVal > splitPoint
      ? `calc((100% - ${KNOB_HALF_WIDTH * 2}px) * ${frac - splitFrac})`
      : "0px";

  return (
    <div className="space-y-1.5">
      <div className="flex items-center justify-between text-[12px] leading-tight">
        <span className="text-white/90 font-medium">{label}</span>
        <span className="text-white font-semibold tabular-nums">{totalPercent}%</span>
      </div>

      <div className="flex items-center gap-2.5">
        <Sun className="w-[15px] h-[15px] shrink-0 text-white/90" strokeWidth={2} />

        <div
          ref={trackRef}
          role="slider"
          tabIndex={0}
          aria-label={label}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={totalPercent}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onWheel={handleWheel}
          onKeyDown={handleKeyDown}
          className="relative h-[18px] flex-1 flex items-center cursor-pointer select-none outline-none group"
        >
          {/* Slim BetterDisplay track */}
          <div className="relative w-full h-[4px] rounded-full bg-white/[0.16] ring-1 ring-inset ring-white/[0.08] overflow-hidden pointer-events-none">
            {/* Software segment fill (subtle softer white) */}
            {currentVal > 0.1 && (
              <div
                className={`absolute inset-y-0 left-0 rounded-l-full ${
                  hardwareSupported ? "bg-white/65" : "bg-white"
                }`}
                style={{ width: swFillWidthExpr }}
              />
            )}

            {/* Hardware backlight fill (pure white) */}
            {hardwareSupported && currentVal > splitPoint && (
              <div
                className="absolute inset-y-0 bg-white"
                style={{
                  left: splitCenterExpr,
                  width: hwFillWidthExpr,
                }}
              />
            )}
          </div>

          {/* Subtle fine white split-point tick */}
          {hardwareSupported && (
            <div
              aria-hidden="true"
              className="absolute top-1/2 -translate-x-1/2 -translate-y-1/2 z-10 w-[1.5px] h-[8px] rounded-full bg-white/60 pointer-events-none"
              style={{ left: splitCenterExpr }}
            />
          )}

          {/* Sleek flat pill white BetterDisplay thumb knob */}
          <div
            aria-hidden="true"
            className={`absolute top-1/2 -translate-x-1/2 -translate-y-1/2 z-20 w-[22px] h-[14px] rounded-full bg-white pointer-events-none transition-transform duration-75 shadow-[0_2px_6px_rgba(0,0,0,0.55),0_0_0_0.5px_rgba(0,0,0,0.2)] group-focus-visible:ring-2 group-focus-visible:ring-white/75 ${
              dragging ? "scale-[1.06]" : ""
            }`}
            style={{ left: knobCenterExpr }}
          />
        </div>
      </div>
    </div>
  );
}
