import type { Messages } from "../lib/i18n";
import type { DisplayState } from "../types/display";
import { UnifiedBrightnessSlider } from "./UnifiedBrightnessSlider";
import { VolumeSlider } from "./VolumeSlider";

interface DisplayCardProps {
  display: DisplayState;
  showTitleRow: boolean;
  splitPoint: number;
  minVisibilityPercent: number;
  messages: Messages["display"];
  onBrightnessChange: (displayId: string, nextUnified: number) => void;
  onVolumeChange: (displayId: string, nextVolume: number) => void;
}

export function DisplayCard({
  display,
  showTitleRow,
  splitPoint,
  minVisibilityPercent,
  messages,
  onBrightnessChange,
  onVolumeChange,
}: DisplayCardProps) {
  return (
    <section className="space-y-3">
      {showTitleRow && (
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 min-w-0">
            <h2 className="text-[11.5px] font-medium text-white/90 truncate">
              {display.name}
            </h2>
            {display.isPrimary && (
              <span className="text-[9.5px] text-white/45 shrink-0">{messages.primaryBadge}</span>
            )}
          </div>
          <span
            title={display.statusNote ?? display.gdiName}
            className="text-[10px] text-white/45 shrink-0"
          >
            {display.connectionLabel}
          </span>
        </div>
      )}

      <UnifiedBrightnessSlider
        label={messages.brightnessLabel}
        value={display.unifiedBrightness}
        splitPoint={splitPoint}
        minVisibilityPercent={minVisibilityPercent}
        hardwareSupported={display.hardwareBrightnessSupported}
        onChange={(next) => onBrightnessChange(display.id, next)}
      />

      <VolumeSlider
        label={messages.volumeLabel}
        unavailableLabel={messages.volumeUnavailable}
        volume={display.volume}
        volumeSupported={display.volumeSupported}
        onVolumeChange={(next) => onVolumeChange(display.id, next)}
      />
    </section>
  );
}
