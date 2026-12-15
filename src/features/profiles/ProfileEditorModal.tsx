import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect } from "react";
import { useForm, useWatch } from "react-hook-form";
import { Button } from "../../components/ui/Button";
import { hmsToTotalSeconds, splitSecondsToHms } from "../../services/formatTime";
import { profileFormSchema, type ProfileFormValues } from "../../services/validation";
import {
  BUILT_IN_SOUNDS,
  type CustomSound,
  type TimerProfile,
} from "../../types/interval";

interface ProfileEditorModalProps {
  open: boolean;
  initialProfile: TimerProfile | null;
  customSounds: CustomSound[];
  onSave: (profile: TimerProfile) => Promise<void>;
  onCancel: () => void;
}

function generateCustomProfileId(): string {
  return `custom-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
}

export function ProfileEditorModal({
  open,
  initialProfile,
  customSounds,
  onSave,
  onCancel,
}: ProfileEditorModalProps) {
  const hms = splitSecondsToHms(initialProfile?.intervalSeconds ?? 1800);

  const {
    control,
    register,
    handleSubmit,
    reset,
    formState: { errors, isSubmitting },
  } = useForm<ProfileFormValues>({
    resolver: zodResolver(profileFormSchema),
    defaultValues: {
      name: initialProfile?.name ?? "",
      description: initialProfile?.description ?? "",
      hours: hms.hours,
      minutes: hms.minutes,
      seconds: hms.seconds,
      alarmDurationSecs: initialProfile?.alarmDurationSecs ?? 10,
      soundId: initialProfile?.soundId ?? "gentle",
      volume: initialProfile?.volume ?? 70,
      repeatEnabled: initialProfile?.repeatEnabled ?? true,
      notificationsEnabled: initialProfile?.notificationsEnabled ?? true,
    },
  });

  useEffect(() => {
    if (!open) return;
    const split = splitSecondsToHms(initialProfile?.intervalSeconds ?? 1800);
    reset({
      name: initialProfile?.name ?? "",
      description: initialProfile?.description ?? "",
      hours: split.hours,
      minutes: split.minutes,
      seconds: split.seconds,
      alarmDurationSecs: initialProfile?.alarmDurationSecs ?? 10,
      soundId: initialProfile?.soundId ?? "gentle",
      volume: initialProfile?.volume ?? 70,
      repeatEnabled: initialProfile?.repeatEnabled ?? true,
      notificationsEnabled: initialProfile?.notificationsEnabled ?? true,
    });
  }, [open, initialProfile, reset]);

  const volumeValue = useWatch({ control, name: "volume" });

  if (!open) return null;

  const onSubmit = async (values: ProfileFormValues) => {
    const id = initialProfile?.id ?? generateCustomProfileId();

    await onSave({
      id,
      name: values.name,
      description: values.description,
      isBuiltIn: initialProfile?.isBuiltIn ?? false,
      intervalSeconds: hmsToTotalSeconds(values.hours, values.minutes, values.seconds),
      alarmDurationSecs: values.alarmDurationSecs,
      soundId: values.soundId,
      volume: values.volume,
      repeatEnabled: values.repeatEnabled,
      notificationsEnabled: values.notificationsEnabled,
    });
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4 backdrop-blur-[2px]"
      role="dialog"
      aria-modal="true"
      aria-labelledby="profile-editor-title"
    >
      <form
        onSubmit={handleSubmit(onSubmit)}
        className="max-h-[90vh] w-full max-w-md overflow-y-auto rounded-[var(--radius-lg)] border border-[var(--border-strong)] bg-[var(--bg-surface)] p-5 shadow-[var(--shadow-md)]"
      >
        <h2
          id="profile-editor-title"
          className="text-base font-semibold text-[var(--text-primary)]"
        >
          {initialProfile ? `Edit ${initialProfile.name}` : "New Profile"}
        </h2>

        <div className="mt-4 space-y-3.5">
          <div>
            <label
              htmlFor="profile-name"
              className="block text-xs font-medium text-[var(--text-secondary)]"
            >
              Name
            </label>
            <input
              id="profile-name"
              type="text"
              {...register("name")}
              className="mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 text-sm text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
            />
            {errors.name ? (
              <p className="mt-1 text-xs text-[var(--status-alarm)]">
                {errors.name.message}
              </p>
            ) : null}
          </div>

          <div>
            <label
              htmlFor="profile-description"
              className="block text-xs font-medium text-[var(--text-secondary)]"
            >
              Reminder note
            </label>
            <input
              id="profile-description"
              type="text"
              placeholder="e.g. Stand up, stretch shoulders, drink water"
              {...register("description")}
              className="mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 text-sm text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
            />
          </div>

          <div>
            <span className="block text-xs font-medium text-[var(--text-secondary)]">
              Interval Duration (HH : MM : SS)
            </span>
            <div className="mt-1 grid grid-cols-3 gap-2">
              <div>
                <label htmlFor="profile-hours" className="sr-only">
                  Hours
                </label>
                <input
                  id="profile-hours"
                  type="number"
                  min={0}
                  max={23}
                  {...register("hours", { valueAsNumber: true })}
                  className="tabular-nums h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 text-sm text-[var(--text-primary)]"
                />
                <span className="mt-0.5 block text-[11px] text-[var(--text-muted)]">
                  Hours
                </span>
              </div>
              <div>
                <label htmlFor="profile-minutes" className="sr-only">
                  Minutes
                </label>
                <input
                  id="profile-minutes"
                  type="number"
                  min={0}
                  max={59}
                  {...register("minutes", { valueAsNumber: true })}
                  className="tabular-nums h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 text-sm text-[var(--text-primary)]"
                />
                <span className="mt-0.5 block text-[11px] text-[var(--text-muted)]">
                  Minutes
                </span>
              </div>
              <div>
                <label htmlFor="profile-seconds" className="sr-only">
                  Seconds
                </label>
                <input
                  id="profile-seconds"
                  type="number"
                  min={0}
                  max={59}
                  {...register("seconds", { valueAsNumber: true })}
                  className="tabular-nums h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 text-sm text-[var(--text-primary)]"
                />
                <span className="mt-0.5 block text-[11px] text-[var(--text-muted)]">
                  Seconds
                </span>
              </div>
            </div>
            {(errors.hours || errors.minutes || errors.seconds) && (
              <p className="mt-1 text-xs text-[var(--status-alarm)]">
                {errors.minutes?.message ??
                  errors.hours?.message ??
                  errors.seconds?.message}
              </p>
            )}
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label
                htmlFor="profile-alarm-duration"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                Alarm Duration (sec)
              </label>
              <input
                id="profile-alarm-duration"
                type="number"
                min={1}
                max={300}
                {...register("alarmDurationSecs", { valueAsNumber: true })}
                className="tabular-nums mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 text-sm text-[var(--text-primary)]"
              />
              {errors.alarmDurationSecs ? (
                <p className="mt-1 text-xs text-[var(--status-alarm)]">
                  {errors.alarmDurationSecs.message}
                </p>
              ) : null}
            </div>

            <div>
              <label
                htmlFor="profile-sound"
                className="block text-xs font-medium text-[var(--text-secondary)]"
              >
                Alarm Sound
              </label>
              <select
                id="profile-sound"
                {...register("soundId")}
                className="mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-sm text-[var(--text-primary)]"
              >
                {BUILT_IN_SOUNDS.map((sound) => (
                  <option key={sound.id} value={sound.id}>
                    {sound.label}
                  </option>
                ))}
                {customSounds.map((sound) => (
                  <option key={sound.id} value={sound.id}>
                    {sound.name} (Custom)
                  </option>
                ))}
              </select>
            </div>
          </div>

          <div>
            <div className="flex items-center justify-between text-xs">
              <label
                htmlFor="profile-volume"
                className="font-medium text-[var(--text-secondary)]"
              >
                Volume
              </label>
              <span className="tabular-nums text-[var(--text-secondary)]">
                {volumeValue}%
              </span>
            </div>
            <input
              id="profile-volume"
              type="range"
              min={0}
              max={100}
              {...register("volume", { valueAsNumber: true })}
              className="mt-1.5 h-1.5 w-full accent-[var(--accent)]"
            />
          </div>

          <div className="flex items-center justify-between gap-4 pt-1">
            <label className="flex items-center gap-2 text-xs font-medium text-[var(--text-primary)]">
              <input
                type="checkbox"
                {...register("repeatEnabled")}
                className="h-4 w-4 accent-[var(--accent)]"
              />
              Repeat automatically
            </label>

            <label className="flex items-center gap-2 text-xs font-medium text-[var(--text-primary)]">
              <input
                type="checkbox"
                {...register("notificationsEnabled")}
                className="h-4 w-4 accent-[var(--accent)]"
              />
              Desktop notification
            </label>
          </div>
        </div>

        <div className="mt-5 flex items-center justify-end gap-2">
          <Button variant="ghost" size="sm" onClick={onCancel}>
            Cancel
          </Button>
          <Button variant="primary" size="sm" type="submit" disabled={isSubmitting}>
            Save Profile
          </Button>
        </div>
      </form>
    </div>
  );
}
