import { CalendarClock, Pause, Play, SkipForward } from "lucide-react";
import { useState } from "react";
import { Button } from "../../components/ui/Button";
import { Card } from "../../components/ui/Card";
import { Switch } from "../../components/ui/Switch";
import {
  formatMinutesOfDayClock,
  formatReminderClockTime,
  minutesToTimeInputValue,
  timeInputValueToMinutes,
} from "../../services/formatTime";
import {
  dailyScheduleSchema,
  MAX_SCHEDULE_INTERVAL_MINUTES,
  MIN_SCHEDULE_INTERVAL_MINUTES,
} from "../../services/validation";
import { useIntervalStore } from "../../stores/intervalStore";
import {
  SCHEDULE_INTERVAL_PRESET_MINUTES,
  SCHEDULE_WEEKDAYS,
  type DailySchedule,
  type ScheduleStatus,
  type ScheduleWeekday,
} from "../../types/interval";

const SCHEDULE_STATUS_META: Record<
  ScheduleStatus,
  { label: string; badgeClass: string }
> = {
  disabled: {
    label: "Disabled",
    badgeClass: "bg-[var(--bg-subtle)] text-[var(--text-muted)]",
  },
  waiting: {
    label: "Waiting",
    badgeClass: "bg-[var(--bg-subtle)] text-[var(--text-secondary)]",
  },
  active: {
    label: "Active",
    badgeClass: "bg-[var(--accent-soft)] text-[var(--accent)]",
  },
  paused: {
    label: "Paused",
    badgeClass: "bg-[var(--status-paused)]/15 text-[var(--status-paused)]",
  },
  completedToday: {
    label: "Completed Today",
    badgeClass: "bg-[var(--bg-subtle)] text-[var(--text-secondary)]",
  },
  skippedToday: {
    label: "Skipped Today",
    badgeClass: "bg-[var(--bg-subtle)] text-[var(--text-muted)]",
  },
};

export function DailySchedulePanel() {
  const scheduleState = useIntervalStore((s) => s.scheduleState);
  const appData = useIntervalStore((s) => s.appData);
  const persistedSchedule = scheduleState?.schedule ?? appData?.dailySchedule ?? null;

  if (!persistedSchedule) {
    return null;
  }

  const formKey = `${persistedSchedule.startMinutesLocal}-${persistedSchedule.endMinutesLocal}-${persistedSchedule.intervalMinutes}-${persistedSchedule.daysOfWeek.join(",")}`;
  return (
    <DailyScheduleForm
      key={formKey}
      persistedSchedule={persistedSchedule}
      runtime={scheduleState?.runtime}
    />
  );
}

function DailyScheduleForm({
  persistedSchedule,
  runtime,
}: {
  persistedSchedule: DailySchedule;
  runtime: ReturnType<typeof useIntervalStore.getState>["scheduleState"] extends infer S
    ? S extends { runtime: infer R }
      ? R | undefined
      : never
    : never;
}) {
  const updateDailySchedule = useIntervalStore((s) => s.updateDailySchedule);
  const setDailyScheduleEnabled = useIntervalStore((s) => s.setDailyScheduleEnabled);
  const setDailySchedulePaused = useIntervalStore((s) => s.setDailySchedulePaused);
  const skipDailyScheduleToday = useIntervalStore((s) => s.skipDailyScheduleToday);

  const [startValue, setStartValue] = useState(() =>
    minutesToTimeInputValue(persistedSchedule.startMinutesLocal),
  );
  const [endValue, setEndValue] = useState(() =>
    minutesToTimeInputValue(persistedSchedule.endMinutesLocal),
  );
  const [intervalMinutes, setIntervalMinutes] = useState(() =>
    String(persistedSchedule.intervalMinutes),
  );
  const [daysOfWeek, setDaysOfWeek] = useState<ScheduleWeekday[]>(
    () => persistedSchedule.daysOfWeek,
  );
  const [validationError, setValidationError] = useState<string | null>(null);
  const status: ScheduleStatus =
    runtime?.status ?? (persistedSchedule.enabled ? "waiting" : "disabled");
  const statusMeta = SCHEDULE_STATUS_META[status];
  const endClockText = formatMinutesOfDayClock(persistedSchedule.endMinutesLocal);
  const nextReminderText = formatReminderClockTime(runtime?.nextReminderEpochMs ?? null);
  const nextActivationText = formatReminderClockTime(
    runtime?.nextActivationEpochMs ?? null,
  );

  const parsedStart = timeInputValueToMinutes(startValue);
  const parsedEnd = timeInputValueToMinutes(endValue);
  const parsedInterval = Number(intervalMinutes);

  const hasUnsavedChanges =
    parsedStart !== persistedSchedule.startMinutesLocal ||
    parsedEnd !== persistedSchedule.endMinutesLocal ||
    parsedInterval !== persistedSchedule.intervalMinutes ||
    [...daysOfWeek].sort().join(",") !==
      [...persistedSchedule.daysOfWeek].sort().join(",");

  const buildCandidateSchedule = (
    overrides?: Partial<DailySchedule>,
  ): DailySchedule | null => {
    const startMin = timeInputValueToMinutes(startValue);
    const endMin = timeInputValueToMinutes(endValue);
    const intervalNum = Number(intervalMinutes);
    if (startMin === null || endMin === null) {
      setValidationError("Enter valid start and end times");
      return null;
    }
    const candidate: DailySchedule = {
      enabled: persistedSchedule.enabled,
      startMinutesLocal: startMin,
      endMinutesLocal: endMin,
      intervalMinutes: Number.isFinite(intervalNum) ? Math.floor(intervalNum) : -1,
      daysOfWeek,
      skippedDate: persistedSchedule.skippedDate,
      paused: persistedSchedule.paused,
      ...overrides,
    };
    const parsed = dailyScheduleSchema.safeParse(candidate);
    if (!parsed.success) {
      setValidationError(parsed.error.issues[0]?.message ?? "Invalid schedule settings");
      return null;
    }
    setValidationError(null);
    return parsed.data;
  };

  const handleSave = () => {
    const candidate = buildCandidateSchedule();
    if (!candidate) return;
    void updateDailySchedule(candidate);
  };

  const handleToggleEnabled = (checked: boolean) => {
    if (!checked) {
      setValidationError(null);
      void setDailyScheduleEnabled(false);
      return;
    }
    const candidate = buildCandidateSchedule({ enabled: true, paused: false });
    if (!candidate) return;
    void updateDailySchedule(candidate);
  };

  const toggleDay = (day: ScheduleWeekday) => {
    setValidationError(null);
    setDaysOfWeek((prev) =>
      prev.includes(day) ? prev.filter((d) => d !== day) : [...prev, day],
    );
  };

  const canPauseOrResume = status === "active" || status === "paused";
  const canSkipToday =
    persistedSchedule.enabled && status !== "skippedToday" && status !== "completedToday";

  return (
    <Card className="space-y-4">
      <div className="flex items-start justify-between gap-3">
        <div className="flex items-start gap-2.5">
          <CalendarClock
            className="mt-0.5 h-4 w-4 shrink-0 text-[var(--accent)]"
            aria-hidden="true"
          />
          <div>
            <div className="flex flex-wrap items-center gap-2">
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                Daily Schedule
              </h2>
              <span
                aria-live="polite"
                className={`rounded-[var(--radius-pill)] px-2 py-0.5 text-[11px] font-medium ${statusMeta.badgeClass}`}
              >
                {statusMeta.label}
              </span>
            </div>
            <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
              Automatically run interval reminders during your local working window.
            </p>
          </div>
        </div>
      </div>

      <Switch
        label="Enable daily schedule"
        description="Activates automatically on selected days without modifying manual timers"
        checked={persistedSchedule.enabled}
        onChange={handleToggleEnabled}
      />

      {/* Live status summary */}
      <div className="grid grid-cols-2 gap-2 rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs">
        <div>
          <span className="block text-[11px] text-[var(--text-muted)]">
            {status === "active" ? "Next reminder" : "Next activation"}
          </span>
          <span className="tabular-nums font-medium text-[var(--text-primary)]">
            {status === "active"
              ? (nextReminderText ?? "Final interval complete")
              : status === "waiting" ||
                  status === "completedToday" ||
                  status === "skippedToday"
                ? (nextActivationText ?? "—")
                : "—"}
          </span>
        </div>
        <div>
          <span className="block text-[11px] text-[var(--text-muted)]">
            Schedule ends
          </span>
          <span className="tabular-nums font-medium text-[var(--text-primary)]">
            {persistedSchedule.enabled ? endClockText : "—"}
          </span>
        </div>
      </div>

      {runtime?.manualPrecedence && (
        <div
          role="status"
          className="rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[var(--bg-subtle)] px-3 py-2 text-xs text-[var(--text-secondary)]"
        >
          Manual timer is active and takes precedence. The schedule will resume at the
          next cadence slot once your manual session ends.
        </div>
      )}

      {/* Time window pickers */}
      <div className="grid grid-cols-2 gap-3">
        <div>
          <label
            htmlFor="schedule-start-time"
            className="block text-xs font-medium text-[var(--text-secondary)]"
          >
            Start Time
          </label>
          <input
            id="schedule-start-time"
            type="time"
            value={startValue}
            onChange={(e) => {
              setValidationError(null);
              setStartValue(e.target.value);
            }}
            className="tabular-nums mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-sm text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
          />
        </div>
        <div>
          <label
            htmlFor="schedule-end-time"
            className="block text-xs font-medium text-[var(--text-secondary)]"
          >
            End Time
          </label>
          <input
            id="schedule-end-time"
            type="time"
            value={endValue}
            onChange={(e) => {
              setValidationError(null);
              setEndValue(e.target.value);
            }}
            className="tabular-nums mt-1 h-9 w-full rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-sm text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
          />
        </div>
      </div>

      {/* Reminder interval */}
      <div className="space-y-2">
        <div className="flex items-center justify-between gap-2">
          <label
            htmlFor="schedule-interval-minutes"
            className="text-xs font-medium text-[var(--text-secondary)]"
          >
            Reminder Interval (minutes)
          </label>
          <div className="flex flex-wrap gap-1">
            {SCHEDULE_INTERVAL_PRESET_MINUTES.map((mins) => {
              const selected = parsedInterval === mins;
              return (
                <button
                  key={mins}
                  type="button"
                  onClick={() => {
                    setValidationError(null);
                    setIntervalMinutes(String(mins));
                  }}
                  className={`tabular-nums rounded-[var(--radius-pill)] px-2 py-0.5 text-[11px] font-medium transition-colors ${
                    selected
                      ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "bg-[var(--bg-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  {mins}m
                </button>
              );
            })}
          </div>
        </div>
        <input
          id="schedule-interval-minutes"
          type="number"
          min={MIN_SCHEDULE_INTERVAL_MINUTES}
          max={MAX_SCHEDULE_INTERVAL_MINUTES}
          value={intervalMinutes}
          onChange={(e) => {
            setValidationError(null);
            setIntervalMinutes(e.target.value);
          }}
          className="tabular-nums h-9 w-36 rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-3 text-sm text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
        />
      </div>

      {/* Weekdays */}
      <div>
        <span className="block text-xs font-medium text-[var(--text-secondary)]">
          Repeat Days
        </span>
        <div
          className="mt-1.5 flex flex-wrap gap-1.5"
          role="group"
          aria-label="Schedule days of week"
        >
          {SCHEDULE_WEEKDAYS.map((day) => {
            const active = daysOfWeek.includes(day.id);
            return (
              <button
                key={day.id}
                type="button"
                aria-label={day.label}
                aria-pressed={active}
                onClick={() => toggleDay(day.id)}
                className={`rounded-[var(--radius-sm)] border px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${
                  active
                    ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {day.shortLabel}
              </button>
            );
          })}
        </div>
      </div>

      {validationError && (
        <p role="alert" className="text-xs font-medium text-[var(--status-alarm)]">
          {validationError}
        </p>
      )}

      {/* Actions */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3">
        <div className="flex flex-wrap items-center gap-2">
          {canPauseOrResume && (
            <Button
              variant="secondary"
              size="sm"
              onClick={() => void setDailySchedulePaused(status !== "paused")}
            >
              {status === "paused" ? (
                <>
                  <Play className="h-3.5 w-3.5" aria-hidden="true" />
                  Resume Schedule
                </>
              ) : (
                <>
                  <Pause className="h-3.5 w-3.5" aria-hidden="true" />
                  Pause Schedule
                </>
              )}
            </Button>
          )}
          {canSkipToday && (
            <Button
              variant="ghost"
              size="sm"
              onClick={() => void skipDailyScheduleToday()}
            >
              <SkipForward className="h-3.5 w-3.5" aria-hidden="true" />
              Skip Today
            </Button>
          )}
        </div>

        <Button
          variant="primary"
          size="sm"
          disabled={!hasUnsavedChanges}
          onClick={handleSave}
        >
          Save Schedule
        </Button>
      </div>
    </Card>
  );
}
