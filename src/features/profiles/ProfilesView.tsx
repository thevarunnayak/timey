import { Check, Pencil, Plus, Trash2 } from "lucide-react";
import { useState } from "react";
import { Button } from "../../components/ui/Button";
import { Card } from "../../components/ui/Card";
import { formatCompactDurationSecs } from "../../services/formatTime";
import { useIntervalStore } from "../../stores/intervalStore";
import { DURATION_PRESET_MINUTES, type TimerProfile } from "../../types/interval";
import { ProfileEditorModal } from "./ProfileEditorModal";

export function ProfilesView() {
  const appData = useIntervalStore((s) => s.appData);
  const intervalDurationMs = useIntervalStore((s) => s.timer?.intervalDurationMs ?? null);
  const requestSwitchProfile = useIntervalStore((s) => s.requestSwitchProfile);
  const requestQuickDuration = useIntervalStore((s) => s.requestQuickDuration);
  const upsertProfile = useIntervalStore((s) => s.upsertProfile);
  const deleteProfile = useIntervalStore((s) => s.deleteProfile);

  const [editingProfile, setEditingProfile] = useState<TimerProfile | null>(null);
  const [editorOpen, setEditorOpen] = useState(false);

  if (!appData || intervalDurationMs === null) return null;

  const openCreate = () => {
    setEditingProfile(null);
    setEditorOpen(true);
  };

  const openEdit = (profile: TimerProfile) => {
    setEditingProfile(profile);
    setEditorOpen(true);
  };

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h1 className="text-base font-semibold text-[var(--text-primary)]">
            Profiles & Presets
          </h1>
          <p className="text-xs text-[var(--text-secondary)]">
            Independent interval, alarm sound, and repeat settings per routine.
          </p>
        </div>
        <Button variant="primary" size="sm" onClick={openCreate}>
          <Plus className="h-3.5 w-3.5" aria-hidden="true" />
          New Profile
        </Button>
      </div>

      {/* Quick Presets */}
      <Card>
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs font-medium text-[var(--text-secondary)]">
            Quick Interval Presets
          </span>
          <div className="flex items-center gap-1.5">
            {DURATION_PRESET_MINUTES.map((mins) => {
              const active = Math.round(intervalDurationMs / 1000) === mins * 60;
              return (
                <Button
                  key={mins}
                  variant={active ? "primary" : "secondary"}
                  size="sm"
                  className="tabular-nums"
                  onClick={() => void requestQuickDuration(mins * 60)}
                >
                  {mins}m
                </Button>
              );
            })}
          </div>
        </div>
      </Card>

      {/* Profiles List */}
      <div className="space-y-2">
        {appData.profiles.map((profile) => {
          const isActive = profile.id === appData.activeProfileId;
          return (
            <div
              key={profile.id}
              className={`flex items-center justify-between gap-3 rounded-[var(--radius-lg)] border p-3.5 transition-colors ${
                isActive
                  ? "border-[var(--accent)] bg-[var(--accent-soft)]/35"
                  : "border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]"
              }`}
            >
              <button
                type="button"
                onClick={() => void requestSwitchProfile(profile.id)}
                className="min-w-0 flex-1 text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)]"
              >
                <div className="flex items-center gap-2">
                  <span className="truncate text-sm font-medium text-[var(--text-primary)]">
                    {profile.name}
                  </span>
                  {isActive && (
                    <span className="inline-flex items-center gap-1 rounded-[var(--radius-pill)] bg-[var(--accent)] px-2 py-0.5 text-[10px] font-semibold text-[var(--text-on-accent)]">
                      <Check className="h-2.5 w-2.5" aria-hidden="true" />
                      Active
                    </span>
                  )}
                </div>
                {profile.description ? (
                  <p className="mt-0.5 truncate text-xs text-[var(--text-secondary)]">
                    {profile.description}
                  </p>
                ) : null}
                <p className="tabular-nums mt-1 text-[11px] text-[var(--text-muted)]">
                  {formatCompactDurationSecs(profile.intervalSeconds)} · Alarm{" "}
                  {profile.alarmDurationSecs}s · {profile.volume}% ·{" "}
                  {profile.repeatEnabled ? "Repeat" : "Once"}
                </p>
              </button>

              <div className="flex shrink-0 items-center gap-1">
                <Button
                  variant="ghost"
                  size="sm"
                  onClick={() => openEdit(profile)}
                  aria-label={`Edit ${profile.name}`}
                >
                  <Pencil className="h-3.5 w-3.5" aria-hidden="true" />
                </Button>
                {!profile.isBuiltIn && (
                  <Button
                    variant="ghost"
                    size="sm"
                    onClick={() => void deleteProfile(profile.id)}
                    aria-label={`Delete ${profile.name}`}
                  >
                    <Trash2
                      className="h-3.5 w-3.5 text-[var(--status-alarm)]"
                      aria-hidden="true"
                    />
                  </Button>
                )}
              </div>
            </div>
          );
        })}
      </div>

      <ProfileEditorModal
        open={editorOpen}
        initialProfile={editingProfile}
        customSounds={appData.customSounds}
        onCancel={() => setEditorOpen(false)}
        onSave={async (profile) => {
          await upsertProfile(profile);
          setEditorOpen(false);
        }}
      />
    </div>
  );
}
