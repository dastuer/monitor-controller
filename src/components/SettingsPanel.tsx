import { AlertCircle, CheckCircle2, Keyboard, Languages, ShieldAlert, Volume2 } from "lucide-react";
import { useState } from "react";
import type { Messages } from "../lib/i18n";
import type {
  AppLanguage,
  AppSettings,
  AudioEndpointInfo,
  DisplayState,
  HotkeyConfig,
  HotkeyStatus,
  VolumeEngineMode,
} from "../types/display";

interface SettingsPanelProps {
  settings: AppSettings;
  displays: DisplayState[];
  audioEndpoints: AudioEndpointInfo[];
  hotkeyStatuses: HotkeyStatus[];
  messages: Messages["settings"];
  onSaveSettings: (next: AppSettings) => void;
  onEngineChange: (
    displayId: string,
    mode: VolumeEngineMode,
    boundEndpointId: string | null,
  ) => void;
  onEmergencyRestore: () => void;
}

type HotkeyField = Exclude<keyof HotkeyConfig, "enabled">;

function formatKeyboardEvent(e: React.KeyboardEvent<HTMLInputElement>): string | null {
  const ignored = ["Control", "Shift", "Alt", "Meta"];
  if (ignored.includes(e.key)) return null;

  const mods: string[] = [];
  if (e.ctrlKey) mods.push("Ctrl");
  if (e.altKey) mods.push("Alt");
  if (e.shiftKey) mods.push("Shift");
  if (mods.length === 0) return null;

  const keyMap: Record<string, string> = {
    ArrowUp: "Up",
    ArrowDown: "Down",
    ArrowLeft: "Left",
    ArrowRight: "Right",
    " ": "Space",
    Escape: "Escape",
  };

  let mainKey = keyMap[e.key] ?? (e.key.length === 1 ? e.key.toUpperCase() : e.key);
  if (mainKey === "+" || mainKey === "=") mainKey = "Equal";
  if (mainKey === "-") mainKey = "Minus";

  return [...mods, mainKey].join("+");
}

function ToggleRow({
  label,
  description,
  checked,
  onChange,
}: {
  label: string;
  description?: string;
  checked: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label className="flex items-center justify-between gap-3 py-1 cursor-pointer">
      <div className="min-w-0">
        <div className="text-[11.5px] font-medium text-white/95">{label}</div>
        {description && <div className="text-[10px] text-white/65 mt-0.5 leading-snug">{description}</div>}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`relative w-8 h-[18px] rounded-full transition-colors shrink-0 cursor-pointer ${
          checked ? "bg-white" : "bg-white/25"
        }`}
      >
        <span
          className={`block w-3.5 h-3.5 rounded-full shadow transition-transform ${
            checked ? "translate-x-4 bg-[#14171f]" : "translate-x-0.5 bg-white"
          }`}
        />
      </button>
    </label>
  );
}

const LANGUAGE_OPTIONS: { id: AppLanguage; label: string }[] = [
  { id: "zh-CN", label: "中文" },
  { id: "en", label: "English" },
];

export function SettingsPanel({
  settings,
  displays,
  audioEndpoints,
  hotkeyStatuses,
  messages,
  onSaveSettings,
  onEngineChange,
  onEmergencyRestore,
}: SettingsPanelProps) {
  const [capturing, setCapturing] = useState<HotkeyField | null>(null);

  const updateField = <K extends keyof AppSettings>(key: K, value: AppSettings[K]) => {
    onSaveSettings({ ...settings, [key]: value });
  };

  const updateHotkey = (field: HotkeyField, shortcut: string) => {
    onSaveSettings({
      ...settings,
      hotkeys: {
        ...settings.hotkeys,
        [field]: shortcut,
      },
    });
  };

  const hotkeyRows: { field: HotkeyField; action: string; label: string }[] = [
    { field: "brightnessUp", action: "brightnessUp", label: messages.hotkeyBrightnessUp },
    { field: "brightnessDown", action: "brightnessDown", label: messages.hotkeyBrightnessDown },
    { field: "volumeUp", action: "volumeUp", label: messages.hotkeyVolumeUp },
    { field: "volumeDown", action: "volumeDown", label: messages.hotkeyVolumeDown },
    { field: "volumeMute", action: "volumeMute", label: messages.hotkeyVolumeMute },
    {
      field: "emergencyRestore",
      action: "emergencyRestore",
      label: messages.hotkeyEmergencyRestore,
    },
  ];

  return (
    <div className="space-y-3 pb-1">
      <section className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 text-[11.5px] font-medium text-white/95">
          <Languages className="w-3.5 h-3.5 text-white/75 shrink-0" />
          <span>{messages.languageLabel}</span>
        </div>

        <div
          role="radiogroup"
          aria-label={messages.languageSection}
          className="flex items-center gap-0.5 bg-white/[0.08] ring-1 ring-inset ring-white/[0.08] p-0.5 rounded-md shrink-0"
        >
          {LANGUAGE_OPTIONS.map((opt) => {
            const active = (settings.language ?? "zh-CN") === opt.id;
            return (
              <button
                key={opt.id}
                type="button"
                role="radio"
                aria-checked={active}
                onClick={() => updateField("language", opt.id)}
                className={`px-2.5 py-0.5 rounded text-[10.5px] transition-colors cursor-pointer ${
                  active
                    ? "bg-white text-[#14171f] font-semibold shadow-sm"
                    : "text-white/80 hover:text-white"
                }`}
              >
                {opt.label}
              </button>
            );
          })}
        </div>
      </section>

      <section className="pt-2.5 border-t border-white/[0.10] space-y-2.5">
        <h3 className="text-[11px] font-semibold text-white/80">{messages.brightnessSection}</h3>

        <div className="space-y-1">
          <div className="flex justify-between text-[11px]">
            <span className="text-white/90">{messages.splitPointLabel}</span>
            <span className="text-white font-semibold tabular-nums">{settings.splitPoint}%</span>
          </div>
          <input
            type="range"
            min={15}
            max={55}
            step={5}
            value={settings.splitPoint}
            onChange={(e) => updateField("splitPoint", Number(e.target.value))}
            className="w-full accent-white cursor-pointer"
          />
          <p className="text-[10px] text-white/65 leading-snug">{messages.splitPointHint}</p>
        </div>

        <div className="space-y-1">
          <div className="flex justify-between text-[11px]">
            <span className="text-white/90">{messages.minVisibilityLabel}</span>
            <span className="text-white font-semibold tabular-nums">
              {settings.minVisibilityPercent}%
            </span>
          </div>
          <input
            type="range"
            min={8}
            max={40}
            step={2}
            value={settings.minVisibilityPercent}
            onChange={(e) => updateField("minVisibilityPercent", Number(e.target.value))}
            className="w-full accent-white cursor-pointer"
          />
        </div>

        <ToggleRow
          label={messages.excludeCaptureLabel}
          description={messages.excludeCaptureDesc}
          checked={settings.excludeOverlayFromCapture}
          onChange={(v) => updateField("excludeOverlayFromCapture", v)}
        />

        <button
          type="button"
          onClick={onEmergencyRestore}
          className="w-full py-1.5 px-3 rounded-lg bg-amber-400/20 hover:bg-amber-400/30 ring-1 ring-inset ring-amber-300/25 text-amber-100 text-[11.5px] font-medium flex items-center justify-center gap-1.5 transition-colors cursor-pointer"
        >
          <ShieldAlert className="w-3.5 h-3.5 shrink-0" />
          <span>{messages.emergencyRestoreButton}</span>
        </button>
      </section>

      <section className="pt-2.5 border-t border-white/[0.10] space-y-2.5">
        <div className="flex items-center gap-1.5 text-[11px] font-semibold text-white/80">
          <Volume2 className="w-3.5 h-3.5" />
          <span>{messages.audioSection}</span>
        </div>

        {displays.length === 0 ? (
          <div className="text-[10.5px] text-white/65">{messages.noDisplaysDetected}</div>
        ) : (
          <div className="space-y-2.5">
            {displays.map((d) => {
              const activeLabel =
                d.activeVolumeEngine === "ddc"
                  ? messages.engineDdc
                  : d.activeVolumeEngine === "wasapi"
                    ? messages.engineWasapi
                    : messages.activeEngineNone;

              return (
                <div
                  key={d.id}
                  className="space-y-2 rounded-lg bg-white/[0.05] ring-1 ring-inset ring-white/[0.08] p-2.5"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[11.5px] font-semibold text-white/95 truncate">
                      {d.name}
                    </span>
                    <span className="text-[10px] font-medium text-white/70 shrink-0">
                      {messages.activeEnginePrefix}
                      {activeLabel}
                    </span>
                  </div>

                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[10.5px] text-white/80">{messages.engineModeLabel}</span>
                    <div className="flex items-center gap-0.5 bg-white/[0.08] ring-1 ring-inset ring-white/[0.08] p-0.5 rounded-md">
                      {(
                        [
                          { id: "auto", label: messages.engineAuto },
                          {
                            id: "ddcOnly",
                            label: d.ddcVolumeSupported
                              ? messages.engineDdc
                              : messages.engineDdcUnavailable,
                          },
                          { id: "wasapiOnly", label: messages.engineWasapi },
                        ] as const
                      ).map((opt) => (
                        <button
                          key={opt.id}
                          type="button"
                          onClick={() => onEngineChange(d.id, opt.id, d.boundAudioEndpointId)}
                          className={`px-2 py-0.5 rounded text-[10px] transition-colors cursor-pointer ${
                            d.volumeEngineMode === opt.id
                              ? "bg-white text-[#14171f] font-semibold shadow-sm"
                              : "text-white/80 hover:text-white"
                          }`}
                        >
                          {opt.label}
                        </button>
                      ))}
                    </div>
                  </div>

                  <div className="space-y-1">
                    <div className="text-[10px] font-medium text-white/75">
                      {messages.wasapiEndpointLabel}
                    </div>
                    <div className="max-h-24 overflow-y-auto glass-scroll space-y-1">
                      <button
                        type="button"
                        onClick={() => onEngineChange(d.id, d.volumeEngineMode, null)}
                        className={`w-full text-left px-2 py-1 rounded-md text-[10.5px] transition-colors cursor-pointer flex items-center justify-between ${
                          d.boundAudioEndpointId === null
                            ? "bg-white/[0.18] ring-1 ring-inset ring-white/25 text-white font-medium"
                            : "bg-white/[0.05] text-white/80 hover:bg-white/[0.12] hover:text-white"
                        }`}
                      >
                        <span>{messages.autoMatchEndpoint}</span>
                        {d.boundAudioEndpointId === null && <span>{messages.currentTag}</span>}
                      </button>

                      {audioEndpoints.map((ep) => (
                        <button
                          key={ep.id}
                          type="button"
                          onClick={() =>
                            onEngineChange(
                              d.id,
                              d.volumeEngineMode === "ddcOnly"
                                ? "wasapiOnly"
                                : d.volumeEngineMode,
                              ep.id,
                            )
                          }
                          className={`w-full text-left px-2 py-1 rounded-md text-[10.5px] transition-colors cursor-pointer flex items-center justify-between gap-2 ${
                            d.boundAudioEndpointId === ep.id
                              ? "bg-white/[0.18] ring-1 ring-inset ring-white/25 text-white font-medium"
                              : "bg-white/[0.05] text-white/80 hover:bg-white/[0.12] hover:text-white"
                          }`}
                        >
                          <span className="truncate">{ep.friendlyName}</span>
                          <span className="text-[9.5px] font-medium text-white/65 shrink-0">
                            {ep.isHdmiDisplayAudio ? messages.hdmiTag : messages.systemTag}
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <section className="pt-2.5 border-t border-white/[0.10] space-y-1">
        <h3 className="text-[11px] font-semibold text-white/80 mb-1">{messages.systemSection}</h3>

        <ToggleRow
          label={messages.autostartLabel}
          description={messages.autostartDesc}
          checked={settings.autostart}
          onChange={(v) => updateField("autostart", v)}
        />

        <ToggleRow
          label={messages.osdLabel}
          description={messages.osdDesc}
          checked={settings.showOsd}
          onChange={(v) => updateField("showOsd", v)}
        />

        <ToggleRow
          label={messages.hotkeysToggleLabel}
          description={messages.hotkeysToggleDesc}
          checked={settings.hotkeys.enabled}
          onChange={(v) =>
            onSaveSettings({
              ...settings,
              hotkeys: { ...settings.hotkeys, enabled: v },
            })
          }
        />
      </section>

      <section className="pt-2.5 border-t border-white/[0.10] space-y-2">
        <div className="flex items-center gap-1.5 text-[11px] font-semibold text-white/80">
          <Keyboard className="w-3.5 h-3.5" />
          <span>{messages.hotkeysSection}</span>
        </div>

        <div className="space-y-1.5">
          {hotkeyRows.map((row) => {
            const status = hotkeyStatuses.find((s) => s.action === row.action);
            const currentVal = settings.hotkeys[row.field];
            const isCapturing = capturing === row.field;

            return (
              <div
                key={row.field}
                className="flex items-center justify-between gap-2 text-[11px]"
              >
                <div className="flex items-center gap-1.5 min-w-0">
                  {status?.registered ? (
                    <CheckCircle2 className="w-3 h-3 text-emerald-400 shrink-0" />
                  ) : (
                    <span title={status?.error ?? messages.hotkeyUnregistered}>
                      <AlertCircle className="w-3 h-3 text-amber-300 shrink-0" />
                    </span>
                  )}
                  <span className="text-white/90 truncate">{row.label}</span>
                </div>

                <input
                  readOnly
                  value={isCapturing ? messages.hotkeyPressPrompt : currentVal}
                  onFocus={() => setCapturing(row.field)}
                  onBlur={() => setCapturing(null)}
                  onKeyDown={(e) => {
                    e.preventDefault();
                    if (e.key === "Backspace" || e.key === "Delete") {
                      updateHotkey(row.field, "");
                      setCapturing(null);
                      return;
                    }
                    const combo = formatKeyboardEvent(e);
                    if (combo) {
                      updateHotkey(row.field, combo);
                      setCapturing(null);
                    }
                  }}
                  className={`w-32 px-2 py-0.5 rounded-md text-center text-[10.5px] font-mono outline-none transition-colors cursor-pointer ${
                    isCapturing
                      ? "bg-white text-[#14171f] font-semibold"
                      : "bg-white/[0.08] ring-1 ring-inset ring-white/[0.10] text-white/95 hover:bg-white/[0.14]"
                  }`}
                />
              </div>
            );
          })}
        </div>
      </section>
    </div>
  );
}
