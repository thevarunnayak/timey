import { Bell, Check, Play, Timer } from "lucide-react";
import { useState } from "react";
import { Button } from "../../components/ui/Button";
import { Card } from "../../components/ui/Card";
import { CustomDurationInput } from "../../components/ui/CustomDurationInput";
import { Switch } from "../../components/ui/Switch";
import { useIntervalStore } from "../../stores/intervalStore";
import { BUILT_IN_SOUNDS, DURATION_PRESET_MINUTES } from "../../types/interval";

export function OnboardingView() {
  const appData = useIntervalStore((s) => s.appData);
  const updateSettings = useIntervalStore((s) => s.updateSettings);
  const upsertProfile = useIntervalStore((s) => s.upsertProfile);
  const previewSound = useIntervalStore((s) => s.previewSound);

  const activeProfile = appData?.profiles.find((p) => p.id === appData.activeProfileId);

  const [intervalSecs, setIntervalSecs] = useState(
    activeProfile?.intervalSeconds ?? 1800,
  );
  const [presetRevision, setPresetRevision] = useState(0);
  const [soundId, setSoundId] = useState(activeProfile?.soundId ?? "gentle");
  const [notificationsEnabled, setNotificationsEnabled] = useState(
    appData?.settings.notificationsEnabled ?? true,
  );
  const [closeToTray, setCloseToTray] = useState(appData?.settings.closeToTray ?? true);

  if (!appData || !activeProfile) return null;

  const completeOnboarding = async () => {
    await upsertProfile({
      ...activeProfile,
      intervalSeconds: intervalSecs,
      soundId,
      notificationsEnabled,
    });
    await updateSettings({
      notificationsEnabled,
      closeToTray,
      onboardingCompleted: true,
    });
  };

  const skipOnboarding = async () => {
    await updateSettings({ onboardingCompleted: true });
  };

  return (
    <main className="mx-auto flex h-full max-w-md flex-col justify-center p-6">
      <div className="mb-5 flex items-center gap-2.5">
        <div className="flex h-9 w-9 items-center justify-center rounded-[var(--radius-md)] bg-[var(--accent-soft)] text-[var(--accent)]">
          <Timer className="h-5 w-5" aria-hidden="true" />
        </div>
        <div>
          <h1 className="text-lg font-semibold tracking-tight text-[var(--text-primary)]">
            Welcome to Timey
          </h1>
          <p className="text-xs text-[var(--text-secondary)]">
            Quick offline setup — adjust anytime in Settings.
          </p>
        </div>
      </div>

      <Card className="space-y-4">
        <div className="space-y-2.5">
          <span className="block text-xs font-medium text-[var(--text-secondary)]">
            Interval
          </span>
          <div className="grid grid-cols-4 gap-2">
            {DURATION_PRESET_MINUTES.map((mins) => {
              const secs = mins * 60;
              return (
                <Button
                  key={mins}
                  variant={intervalSecs === secs ? "primary" : "secondary"}
                  size="sm"
                  className="tabular-nums"
                  onClick={() => {
                    setIntervalSecs(secs);
                    setPresetRevision((r) => r + 1);
                  }}
                >
                  {mins}m
                </Button>
              );
            })}
          </div>
          <div className="flex items-center justify-between gap-2 pt-0.5">
            <span className="text-xs text-[var(--text-secondary)]">Or custom:</span>
            <CustomDurationInput
              key={presetRevision}
              initialSeconds={intervalSecs}
              autoApply
              inputId="onboarding-custom-interval"
              onApply={(secs) => setIntervalSecs(secs)}
            />
          </div>
        </div>

        <div>
          <label
            htmlFor="onboarding-sound"
            className="block text-xs font-medium text-[var(--text-secondary)]"
          >
            Alarm Sound
          </label>
          <div className="mt-1.5 flex items-center gap-2">
            <select
              id="onboarding-sound"
              value={soundId}
              onChange={(e) => setSoundId(e.target.value)}
              className="h-9 flex-1 rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-sm text-[var(--text-primary)]"
            >
              {BUILT_IN_SOUNDS.map((s) => (
                <option key={s.id} value={s.id}>
                  {s.label} — {s.description}
                </option>
              ))}
            </select>
            <Button
              variant="secondary"
              size="md"
              onClick={() => void previewSound(soundId, 70)}
              aria-label="Preview alarm sound"
            >
              <Play className="h-3.5 w-3.5" aria-hidden="true" />
            </Button>
          </div>
        </div>

        <Switch
          label="Desktop notifications"
          description="Show native alerts when an interval completes"
          checked={notificationsEnabled}
          onChange={setNotificationsEnabled}
        />

        <Switch
          label="Minimize to system tray"
          description="Keep running quietly when you close the window"
          checked={closeToTray}
          onChange={setCloseToTray}
        />
      </Card>

      <div className="mt-5 flex items-center justify-between">
        <Button variant="ghost" size="md" onClick={() => void skipOnboarding()}>
          Skip
        </Button>
        <Button variant="primary" size="md" onClick={() => void completeOnboarding()}>
          <Check className="h-4 w-4" aria-hidden="true" />
          Open Timey
        </Button>
      </div>

      <p className="mt-4 flex items-center justify-center gap-1.5 text-[11px] text-[var(--text-muted)]">
        <Bell className="h-3 w-3" aria-hidden="true" />
        No account or internet connection required.
      </p>
    </main>
  );
}
