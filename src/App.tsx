import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { DisplayCard } from "./components/DisplayCard";
import { HeaderBar } from "./components/HeaderBar";
import { SettingsPanel } from "./components/SettingsPanel";
import {
  emergencyRestoreBrightness,
  getSnapshot,
  hideMainWindow,
  onDisplaysUpdated,
  onOpenSettings,
  refreshDisplays,
  resizePopover,
  setBrightness,
  setVolume,
  setVolumeEngine,
  updateSettings,
} from "./lib/api";
import { getMessages, resolveLanguage } from "./lib/i18n";
import type { AppSettings, ControllerSnapshot, VolumeEngineMode } from "./types/display";

export function App() {
  const [snapshot, setSnapshot] = useState<ControllerSnapshot | null>(null);
  const [showSettings, setShowSettings] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const contentRef = useRef<HTMLDivElement>(null);
  const mainRef = useRef<HTMLElement>(null);
  const innerMainRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let mounted = true;
    getSnapshot().then((data) => {
      if (mounted) setSnapshot(data);
    });

    const unlistenUpdates = onDisplaysUpdated((data) => {
      setSnapshot(data);
    });
    const unlistenSettings = onOpenSettings(() => {
      setShowSettings(true);
    });

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        hideMainWindow();
      }
    };
    window.addEventListener("keydown", onKeyDown);

    return () => {
      mounted = false;
      window.removeEventListener("keydown", onKeyDown);
      unlistenUpdates.then((fn) => fn());
      unlistenSettings.then((fn) => fn());
    };
  }, []);

  // Dynamically fit the tray popover height tightly to content and anchor above tray icon.
  useLayoutEffect(() => {
    const outer = contentRef.current;
    const main = mainRef.current;
    const inner = innerMainRef.current;
    if (!outer || !main || !inner) return;

    let lastSent = 0;
    const syncHeight = () => {
      const overflowDelta = Math.max(0, main.scrollHeight - main.clientHeight);
      const target = Math.min(560, Math.ceil(outer.getBoundingClientRect().height + overflowDelta));
      if (target > 0 && Math.abs(target - lastSent) >= 1) {
        lastSent = target;
        resizePopover(target);
      }
    };

    syncHeight();
    const observer = new ResizeObserver(() => {
      syncHeight();
    });
    observer.observe(inner);
    observer.observe(outer);
    return () => observer.disconnect();
  }, [snapshot?.displays.length, showSettings, snapshot?.settings.language]);

  const currentLang = resolveLanguage(snapshot?.settings.language);
  const t = getMessages(currentLang);

  useEffect(() => {
    document.documentElement.lang = currentLang;
  }, [currentLang]);

  const handleRefresh = async () => {
    setRefreshing(true);
    try {
      const next = await refreshDisplays();
      setSnapshot(next);
    } finally {
      setTimeout(() => setRefreshing(false), 350);
    }
  };

  const handleToggleLink = async () => {
    if (!snapshot) return;
    const nextSettings: AppSettings = {
      ...snapshot.settings,
      linkBrightness: !snapshot.settings.linkBrightness,
    };
    const updated = await updateSettings(nextSettings);
    setSnapshot(updated);
  };

  const handleBrightnessChange = (displayId: string, nextUnified: number) => {
    setSnapshot((prev) => {
      if (!prev) return prev;
      const link = prev.settings.linkBrightness;
      return {
        ...prev,
        displays: prev.displays.map((d) =>
          link || d.id === displayId ? { ...d, unifiedBrightness: nextUnified } : d,
        ),
      };
    });
    setBrightness(displayId, nextUnified);
  };

  const handleVolumeChange = (displayId: string, nextVolume: number) => {
    setSnapshot((prev) => {
      if (!prev) return prev;
      return {
        ...prev,
        displays: prev.displays.map((d) =>
          d.id === displayId
            ? { ...d, volume: nextVolume, muted: nextVolume > 0 ? false : d.muted }
            : d,
        ),
      };
    });
    setVolume(displayId, nextVolume);
  };

  const handleEngineChange = (
    displayId: string,
    mode: VolumeEngineMode,
    boundEndpointId: string | null,
  ) => {
    setVolumeEngine(displayId, mode, boundEndpointId);
  };

  const handleSaveSettings = async (next: AppSettings) => {
    setSnapshot((prev) => (prev ? { ...prev, settings: next } : prev));
    const updated = await updateSettings(next);
    setSnapshot(updated);
  };

  const handleEmergencyRestore = async () => {
    await emergencyRestoreBrightness();
  };

  const displays = snapshot?.displays ?? [];
  const settings = snapshot?.settings;
  const anyDimmedOverlay = displays.some((d) => d.overlayAlpha > 0);
  const singleDisplay = displays.length === 1 ? displays[0] : null;

  return (
    <div
      ref={contentRef}
      className="w-full max-h-[560px] flex flex-col text-white overflow-hidden"
    >
      <HeaderBar
        displayCount={displays.length}
        singleDisplayTitle={singleDisplay?.name}
        singleDisplayTag={singleDisplay?.connectionLabel}
        linkBrightness={settings?.linkBrightness ?? false}
        anyDimmedOverlay={anyDimmedOverlay}
        refreshing={refreshing}
        showSettings={showSettings}
        messages={t.header}
        onToggleLink={handleToggleLink}
        onEmergencyRestore={handleEmergencyRestore}
        onRefresh={handleRefresh}
        onToggleSettings={() => setShowSettings((s) => !s)}
      />

      <main ref={mainRef} className="flex-1 min-h-0 overflow-y-auto glass-scroll px-3.5 pt-1.5 pb-3">
        <div ref={innerMainRef} className="space-y-3">
          {!snapshot || !settings ? (
            <div className="py-5 text-center text-xs text-white/50">{t.app.loading}</div>
          ) : showSettings ? (
            <SettingsPanel
              settings={settings}
              displays={displays}
              audioEndpoints={snapshot.audioEndpoints}
              hotkeyStatuses={snapshot.hotkeyStatuses}
              messages={t.settings}
              onSaveSettings={handleSaveSettings}
              onEngineChange={handleEngineChange}
              onEmergencyRestore={handleEmergencyRestore}
            />
          ) : displays.length === 0 ? (
            <div className="py-4 text-center text-xs text-white/55">{t.app.noDisplays}</div>
          ) : (
            displays.map((d, idx) => (
              <div
                key={d.id}
                className={idx > 0 ? "pt-3 border-t border-white/[0.08]" : undefined}
              >
                <DisplayCard
                  display={d}
                  showTitleRow={displays.length > 1}
                  splitPoint={settings.splitPoint}
                  minVisibilityPercent={settings.minVisibilityPercent}
                  messages={t.display}
                  onBrightnessChange={handleBrightnessChange}
                  onVolumeChange={handleVolumeChange}
                />
              </div>
            ))
          )}
        </div>
      </main>
    </div>
  );
}

export default App;
