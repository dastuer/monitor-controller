import { ArrowLeft, Link2, RefreshCw, ShieldCheck, SlidersHorizontal } from "lucide-react";
import type { Messages } from "../lib/i18n";

interface HeaderBarProps {
  displayCount: number;
  singleDisplayTitle?: string;
  singleDisplayTag?: string;
  linkBrightness: boolean;
  anyDimmedOverlay: boolean;
  refreshing: boolean;
  showSettings: boolean;
  messages: Messages["header"];
  onToggleLink: () => void;
  onEmergencyRestore: () => void;
  onRefresh: () => void;
  onToggleSettings: () => void;
}

export function HeaderBar({
  displayCount,
  singleDisplayTitle,
  singleDisplayTag,
  linkBrightness,
  anyDimmedOverlay,
  refreshing,
  showSettings,
  messages,
  onToggleLink,
  onEmergencyRestore,
  onRefresh,
  onToggleSettings,
}: HeaderBarProps) {
  return (
    <header className="flex items-center justify-between px-3.5 pt-2.5 pb-1">
      <div className="flex items-center gap-1.5 min-w-0">
        {showSettings ? (
          <button
            type="button"
            onClick={onToggleSettings}
            className="flex items-center gap-1 text-[12px] font-medium text-white/80 hover:text-white py-0.5 -ml-0.5 rounded transition-colors cursor-pointer"
          >
            <ArrowLeft className="w-3.5 h-3.5" />
            <span>{messages.back}</span>
          </button>
        ) : (
          <>
            <span className="text-[12px] font-medium text-white/85 truncate">
              {singleDisplayTitle ?? messages.displaysFallback}
            </span>
            {singleDisplayTag && (
              <span className="text-[10px] text-white/45 shrink-0">{singleDisplayTag}</span>
            )}
          </>
        )}
      </div>

      <div className="flex items-center gap-0.5">
        {!showSettings && anyDimmedOverlay && (
          <button
            type="button"
            onClick={onEmergencyRestore}
            title={messages.restoreTitle}
            className="flex items-center gap-1 px-1.5 py-0.5 rounded text-[10px] text-amber-200/90 hover:bg-white/10 transition-colors cursor-pointer"
          >
            <ShieldCheck className="w-3 h-3" />
            <span>{messages.restoreButton}</span>
          </button>
        )}

        {!showSettings && displayCount > 1 && (
          <button
            type="button"
            onClick={onToggleLink}
            title={linkBrightness ? messages.linkEnabledTitle : messages.linkDisabledTitle}
            className={`p-1 rounded transition-colors cursor-pointer ${
              linkBrightness
                ? "text-sky-300 bg-white/10"
                : "text-white/45 hover:text-white/90 hover:bg-white/10"
            }`}
          >
            <Link2 className="w-3.5 h-3.5" />
          </button>
        )}

        {!showSettings && (
          <button
            type="button"
            onClick={onRefresh}
            title={messages.refreshTitle}
            className="p-1 rounded text-white/45 hover:text-white/90 hover:bg-white/10 transition-colors cursor-pointer"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${refreshing ? "animate-spin text-white/90" : ""}`} />
          </button>
        )}

        <button
          type="button"
          onClick={onToggleSettings}
          title={showSettings ? messages.backToPanelTitle : messages.preferencesTitle}
          className={`p-1 rounded transition-colors cursor-pointer ${
            showSettings
              ? "text-white bg-white/12"
              : "text-white/45 hover:text-white/90 hover:bg-white/10"
          }`}
        >
          <SlidersHorizontal className="w-3.5 h-3.5" />
        </button>
      </div>
    </header>
  );
}
