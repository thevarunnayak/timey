import { FolderOpen, Play, RotateCcw, Square, Trash2 } from "lucide-react";
import { useState } from "react";
import { Button } from "../../components/ui/Button";
import { Card } from "../../components/ui/Card";
import { ConfirmModal } from "../../components/ui/ConfirmModal";
import { CustomDurationInput } from "../../components/ui/CustomDurationInput";
import { Slider } from "../../components/ui/Slider";
import { Switch } from "../../components/ui/Switch";
import { DailySchedulePanel } from "./DailySchedulePanel";
import { useIntervalStore } from "../../stores/intervalStore";
import {
  BUILT_IN_SOUNDS,
  type AccentColor,
  type SleepWakePolicy,
  type ThemePreference,
} from "../../types/interval";

type SettingsTab =
  | "general"
  | "schedule"
  | "timer"
  | "sound"
  | "notifications"
  | "appearance"
  | "shortcuts";

const SETTINGS_TABS: ReadonlyArray<{ id: SettingsTab; label: string }> = [
  { id: "general", label: "General" },
  { id: "schedule", label: "Schedule" },
  { id: "timer", label: "Timer" },
  { id: "sound", label: "Sound" },
  { id: "notifications", label: "Alerts" },
  { id: "appearance", label: "Appearance" },
  { id: "shortcuts", label: "Shortcuts" },
];

const ACCENT_OPTIONS: ReadonlyArray<{
  id: AccentColor;
  label: string;
  swatch: string;
}> = [
  { id: "slate", label: "Indigo", swatch: "#4f46e5" },
  { id: "teal", label: "Teal", swatch: "#0d9488" },
  { id: "amber", label: "Amber", swatch: "#d97706" },
  { id: "rose", label: "Rose", swatch: "#e11d48" },
  { id: "mono", label: "Mono", swatch: "#18181b" },
];

export function SettingsView() {
  const appData = useIntervalStore((s) => s.appData);
  const updateSettings = useIntervalStore((s) => s.updateSettings);
  const upsertProfile = useIntervalStore((s) => s.upsertProfile);
  const previewSound = useIntervalStore((s) => s.previewSound);
  const stopSoundPreview = useIntervalStore((s) => s.stopSoundPreview);
  const importCustomSound = useIntervalStore((s) => s.importCustomSound);
  const deleteCustomSound = useIntervalStore((s) => s.deleteCustomSound);
  const resetToDefaults = useIntervalStore((s) => s.resetToDefaults);
  const setFloatingAlwaysOnTop = useIntervalStore((s) => s.setFloatingAlwaysOnTop);
  const setFloatingSize = useIntervalStore((s) => s.setFloatingSize);
  const toggleFloatingWindow = useIntervalStore((s) => s.toggleFloatingWindow);

  const [activeTab, setActiveTab] = useState<SettingsTab>("general");
  const [confirmResetOpen, setConfirmResetOpen] = useState(false);

  if (!appData) return null;

  const { settings, profiles, customSounds } = appData;
  const activeProfile =
    profiles.find((p) => p.id === appData.activeProfileId) ?? profiles[0];

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-base font-semibold text-[var(--text-primary)]">Settings</h1>
          <p className="text-xs text-[var(--text-secondary)]">
            Local preferences stored offline on this device.
          </p>
        </div>
        <Button variant="ghost" size="sm" onClick={() => setConfirmResetOpen(true)}>
          <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
          Reset
        </Button>
      </div>

      {/* Category tabs */}
      <div
        role="tablist"
        aria-label="Settings categories"
        className="flex flex-wrap gap-1 rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1"
      >
        {SETTINGS_TABS.map((tab) => {
          const selected = activeTab === tab.id;
          return (
            <button
              key={tab.id}
              type="button"
              role="tab"
              aria-selected={selected}
              onClick={() => setActiveTab(tab.id)}
              className={`rounded-[var(--radius-sm)] px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${
                selected
                  ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-subtle)] hover:text-[var(--text-primary)]"
              }`}
            >
              {tab.label}
            </button>
          );
        })}
      </div>

      {activeTab === "general" && (
        <Card className="space-y-3">
          <Switch
            label="Launch on system login"
            description="Start Timey automatically when you sign in"
            checked={settings.startOnLogin}
            onChange={(checked) => void updateSettings({ startOnLogin: checked })}
          />
          <Switch
            label="Close to system tray"
            description="Keep timer and alarms running when the main window is closed"
            checked={settings.closeToTray}
            onChange={(checked) => void updateSettings({ closeToTray: checked })}
          />
          <Switch
            label="Launch minimized to tray"
            description="Start hidden in the background tray on launch"
            checked={settings.launchMinimized}
            onChange={(checked) => void updateSettings({ launchMinimized: checked })}
          />
          <Switch
            label="Restore session on startup"
            description="Resume or recover your previous interval after restart"
            checked={settings.restoreSession}
            onChange={(checked) => void updateSettings({ restoreSession: checked })}
          />
          <div className="pt-1">
            <label
              htmlFor="default-profile-select"
              className="block text-xs font-medium text-[var(--text-secondary)]"
            >
              Default Profile
            </label>
            <select
              id="default-profile-select"
              value={settings.defaultProfileId}
              onChange={(e) => void updateSettings({ defaultProfileId: e.target.value })}
              className="mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-sm text-[var(--text-primary)]"
            >
              {profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </div>
        </Card>
      )}

      {activeTab === "schedule" && <DailySchedulePanel />}

      {activeTab === "timer" && activeProfile && (
        <Card className="space-y-4">
          <div className="space-y-3">
            <div>
              <span className="block text-xs font-medium text-[var(--text-secondary)]">
                Active Interval ({activeProfile.name})
              </span>
              <div className="mt-1.5">
                <CustomDurationInput
                  key={activeProfile.id}
                  initialSeconds={activeProfile.intervalSeconds}
                  inputId="settings-active-interval"
                  onApply={(secs) =>
                    void upsertProfile({
                      ...activeProfile,
                      intervalSeconds: secs,
                    })
                  }
                />
              </div>
            </div>

            <div>
              <label
                htmlFor="active-alarm-secs"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                Alarm Duration (seconds)
              </label>
              <input
                id="active-alarm-secs"
                type="number"
                min={1}
                max={300}
                value={activeProfile.alarmDurationSecs}
                onChange={(e) => {
                  const secs = Math.max(1, Math.min(300, Number(e.target.value) || 10));
                  void upsertProfile({
                    ...activeProfile,
                    alarmDurationSecs: secs,
                  });
                }}
                className="tabular-nums mt-1 h-9 w-32 rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 text-sm text-[var(--text-primary)]"
              />
            </div>
          </div>

          <Switch
            label="Repeat intervals automatically"
            description="Start the next countdown automatically after each alarm finishes"
            checked={activeProfile.repeatEnabled}
            onChange={(checked) =>
              void upsertProfile({ ...activeProfile, repeatEnabled: checked })
            }
          />

          <div>
            <label
              htmlFor="sleep-wake-policy"
              className="block text-xs font-medium text-[var(--text-secondary)]"
            >
              Sleep / Wake Recovery Policy
            </label>
            <select
              id="sleep-wake-policy"
              value={settings.sleepWakePolicy}
              onChange={(e) =>
                void updateSettings({
                  sleepWakePolicy: e.target.value as SleepWakePolicy,
                })
              }
              className="mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-sm text-[var(--text-primary)]"
            >
              <option value="notify_once">
                Notify once if a reminder was missed (Default)
              </option>
              <option value="skip_missed">
                Skip missed intervals and continue running
              </option>
              <option value="restart_fresh">Restart a fresh interval after wake</option>
            </select>
          </div>
        </Card>
      )}

      {activeTab === "sound" && activeProfile && (
        <Card className="space-y-4">
          <Switch
            label="Enable alarm sound"
            description="Play local audio when an interval finishes"
            checked={settings.soundEnabled}
            onChange={(checked) => void updateSettings({ soundEnabled: checked })}
          />

          <div className="space-y-2">
            <label
              htmlFor="sound-selection"
              className="block text-xs font-medium text-[var(--text-secondary)]"
            >
              Alarm Sound ({activeProfile.name})
            </label>
            <div className="flex items-center gap-2">
              <select
                id="sound-selection"
                value={activeProfile.soundId}
                onChange={(e) =>
                  void upsertProfile({ ...activeProfile, soundId: e.target.value })
                }
                className="h-9 flex-1 rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-sm text-[var(--text-primary)]"
              >
                {BUILT_IN_SOUNDS.map((sound) => (
                  <option key={sound.id} value={sound.id}>
                    {sound.label} — {sound.description}
                  </option>
                ))}
                {customSounds.map((sound) => (
                  <option key={sound.id} value={sound.id}>
                    {sound.name} {sound.missing ? "(Missing)" : "(Custom)"}
                  </option>
                ))}
              </select>
              <Button
                variant="secondary"
                size="md"
                onClick={() =>
                  void previewSound(activeProfile.soundId, activeProfile.volume)
                }
                aria-label="Preview sound"
              >
                <Play className="h-3.5 w-3.5" aria-hidden="true" />
                Preview
              </Button>
              <Button
                variant="ghost"
                size="md"
                onClick={() => void stopSoundPreview()}
                aria-label="Stop sound preview"
              >
                <Square className="h-3.5 w-3.5" aria-hidden="true" />
              </Button>
            </div>
          </div>

          <Slider
            label="Alarm Volume"
            value={activeProfile.volume}
            min={0}
            max={100}
            onChange={(volume) => void upsertProfile({ ...activeProfile, volume })}
          />

          <div className="border-t border-[var(--border-subtle)] pt-3">
            <div className="flex items-center justify-between">
              <div>
                <p className="text-xs font-medium text-[var(--text-primary)]">
                  Custom Local Sounds
                </p>
                <p className="text-[11px] text-[var(--text-secondary)]">
                  Supports local .wav, .mp3, .ogg, and .flac files
                </p>
              </div>
              <Button
                variant="secondary"
                size="sm"
                onClick={() => void importCustomSound()}
              >
                <FolderOpen className="h-3.5 w-3.5" aria-hidden="true" />
                Import Audio
              </Button>
            </div>

            {customSounds.length > 0 && (
              <ul className="mt-2.5 space-y-1.5">
                {customSounds.map((sound) => (
                  <li
                    key={sound.id}
                    className="flex items-center justify-between rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-xs"
                  >
                    <span className="truncate text-[var(--text-primary)]">
                      {sound.name}{" "}
                      {sound.missing ? (
                        <span className="text-[var(--status-alarm)]">(File missing)</span>
                      ) : null}
                    </span>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() => void deleteCustomSound(sound.id)}
                      aria-label={`Remove ${sound.name}`}
                    >
                      <Trash2
                        className="h-3.5 w-3.5 text-[var(--status-alarm)]"
                        aria-hidden="true"
                      />
                    </Button>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </Card>
      )}

      {activeTab === "notifications" && (
        <Card className="space-y-3">
          <Switch
            label="Enable native notifications"
            description="Show OS desktop alerts when intervals finish"
            checked={settings.notificationsEnabled}
            onChange={(checked) => void updateSettings({ notificationsEnabled: checked })}
          />
          <Switch
            label="Alarm started notifications"
            description="Notify when countdown reaches zero and alarm begins"
            checked={settings.notifyOnAlarm}
            disabled={!settings.notificationsEnabled}
            onChange={(checked) => void updateSettings({ notifyOnAlarm: checked })}
          />
          <Switch
            label="Missed interval notifications"
            description="Notify once when an interval was missed during OS sleep"
            checked={settings.notifyOnMissedInterval}
            disabled={!settings.notificationsEnabled}
            onChange={(checked) =>
              void updateSettings({ notifyOnMissedInterval: checked })
            }
          />
          <Switch
            label="Prominent in-app alarm banner"
            description="Show non-blocking alarm card with quick dismiss controls"
            checked={settings.prominentAlarmOverlay}
            onChange={(checked) =>
              void updateSettings({ prominentAlarmOverlay: checked })
            }
          />
        </Card>
      )}

      {activeTab === "appearance" && (
        <Card className="space-y-4">
          <div>
            <label
              htmlFor="theme-select"
              className="block text-xs font-medium text-[var(--text-secondary)]"
            >
              Theme
            </label>
            <select
              id="theme-select"
              value={settings.theme}
              onChange={(e) =>
                void updateSettings({ theme: e.target.value as ThemePreference })
              }
              className="mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-sm text-[var(--text-primary)]"
            >
              <option value="system">System</option>
              <option value="light">Light</option>
              <option value="dark">Dark</option>
            </select>
          </div>

          <div>
            <span className="block text-xs font-medium text-[var(--text-secondary)]">
              Accent Color
            </span>
            <div className="mt-2 flex items-center gap-2">
              {ACCENT_OPTIONS.map((opt) => {
                const selected = settings.accentColor === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => void updateSettings({ accentColor: opt.id })}
                    aria-label={`Accent ${opt.label}`}
                    aria-pressed={selected}
                    className={`flex items-center gap-1.5 rounded-[var(--radius-pill)] border px-2.5 py-1 text-xs font-medium transition-colors ${
                      selected
                        ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)]"
                    }`}
                  >
                    <span
                      className="h-2.5 w-2.5 rounded-full"
                      style={{ backgroundColor: opt.swatch }}
                      aria-hidden="true"
                    />
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>

          <Switch
            label="Compact mode"
            description="Reduce ring size and padding for smaller desktop windows"
            checked={settings.compactMode}
            onChange={(checked) => void updateSettings({ compactMode: checked })}
          />

          <div className="space-y-3 border-t border-[var(--border-subtle)] pt-3">
            <Switch
              label="Show floating mini timer"
              description="Keep a compact synchronized countdown window on screen"
              checked={settings.floatingEnabled}
              onChange={(checked) => void toggleFloatingWindow(checked)}
            />
            <Switch
              label="Floating window always on top"
              checked={settings.floatingAlwaysOnTop}
              onChange={(checked) => void setFloatingAlwaysOnTop(checked)}
            />
            <div className="flex items-center justify-between">
              <span className="text-xs font-medium text-[var(--text-primary)]">
                Floating window size
              </span>
              <div className="flex gap-1.5">
                {(["compact", "standard"] as const).map((sz) => (
                  <Button
                    key={sz}
                    variant={settings.floatingSize === sz ? "primary" : "secondary"}
                    size="sm"
                    onClick={() => void setFloatingSize(sz)}
                  >
                    {sz === "compact" ? "Compact" : "Standard"}
                  </Button>
                ))}
              </div>
            </div>
            <Slider
              label="Floating window opacity"
              value={settings.floatingOpacity}
              min={50}
              max={100}
              onChange={(floatingOpacity) => void updateSettings({ floatingOpacity })}
            />
          </div>
        </Card>
      )}

      {activeTab === "shortcuts" && (
        <Card className="space-y-3">
          <p className="text-xs text-[var(--text-secondary)]">
            Global desktop shortcuts work even when Timey is hidden in the tray. Use Tauri
            accelerator format (e.g. <code>CommandOrControl+Shift+Space</code>).
          </p>
          {(
            [
              ["startPause", "Start / Pause"],
              ["restart", "Restart Interval"],
              ["skip", "Skip to Next"],
              ["showHide", "Show / Hide Window"],
            ] as const
          ).map(([field, label]) => (
            <div key={field}>
              <label
                htmlFor={`shortcut-${field}`}
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                {label}
              </label>
              <input
                id={`shortcut-${field}`}
                type="text"
                value={settings.shortcuts[field]}
                onChange={(e) =>
                  void updateSettings({
                    shortcuts: {
                      ...settings.shortcuts,
                      [field]: e.target.value,
                    },
                  })
                }
                className="mt-1 h-8 w-full rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 font-mono text-xs text-[var(--text-primary)]"
              />
            </div>
          ))}
        </Card>
      )}

      <ConfirmModal
        open={confirmResetOpen}
        title="Reset to defaults?"
        description="This restores all settings and built-in profiles to their default values. Your custom sounds will be removed from settings."
        confirmLabel="Reset Defaults"
        danger
        onCancel={() => setConfirmResetOpen(false)}
        onConfirm={() => {
          setConfirmResetOpen(false);
          void resetToDefaults();
        }}
      />
    </div>
  );
}
