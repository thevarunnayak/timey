import {
  BellOff,
  Pause,
  PictureInPicture2,
  Play,
  RotateCcw,
  SkipForward,
  Square,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useState } from "react";
import { Button } from "../../components/ui/Button";
import { CustomDurationInput } from "../../components/ui/CustomDurationInput";
import { StatusBadge } from "../../components/ui/StatusBadge";
import {
  formatCompactDurationSecs,
  formatDurationMs,
  formatReminderClockTime,
} from "../../services/formatTime";
import { useIntervalStore } from "../../stores/intervalStore";
import { DURATION_PRESET_MINUTES } from "../../types/interval";
import { CountdownRing } from "./CountdownRing";

export function MainTimerView() {
  const timer = useIntervalStore((s) => s.timer);
  const appData = useIntervalStore((s) => s.appData);
  const scheduleState = useIntervalStore((s) => s.scheduleState);
  const missedNotice = useIntervalStore((s) => s.missedNotice);
  const floatingVisible = useIntervalStore((s) => s.floatingVisible);
  const startTimer = useIntervalStore((s) => s.startTimer);
  const pauseTimer = useIntervalStore((s) => s.pauseTimer);
  const resumeTimer = useIntervalStore((s) => s.resumeTimer);
  const restartTimer = useIntervalStore((s) => s.restartTimer);
  const stopTimer = useIntervalStore((s) => s.stopTimer);
  const skipTimer = useIntervalStore((s) => s.skipTimer);
  const resetTimer = useIntervalStore((s) => s.resetTimer);
  const dismissAlarm = useIntervalStore((s) => s.dismissAlarm);
  const dismissMissedNotice = useIntervalStore((s) => s.dismissMissedNotice);
  const requestSwitchProfile = useIntervalStore((s) => s.requestSwitchProfile);
  const requestQuickDuration = useIntervalStore((s) => s.requestQuickDuration);
  const toggleSoundMuted = useIntervalStore((s) => s.toggleSoundMuted);
  const toggleFloatingWindow = useIntervalStore((s) => s.toggleFloatingWindow);

  const [showCustomInput, setShowCustomInput] = useState(false);

  if (!timer || !appData) {
    return null;
  }

  const compact = appData.settings.compactMode;
  const isIdleOrStopped = timer.status === "idle" || timer.status === "stopped";
  const isRunning = timer.status === "running";
  const isPaused = timer.status === "paused";
  const isAlarm = timer.status === "alarm";
  const activeSeconds = Math.round(timer.intervalDurationMs / 1000);
  const nextReminderText = formatReminderClockTime(timer.nextReminderEpochMs);
  const effectiveMuted = !appData.settings.soundEnabled || timer.soundMuted;

  const isPresetMatch = DURATION_PRESET_MINUTES.some(
    (mins) => mins * 60 === activeSeconds,
  );
  const isScheduleSession = timer.sessionSource === "schedule";
  const primaryDisplayMs =
    isAlarm && !timer.repeatEnabled ? timer.alarmRemainingMs : timer.remainingMs;

  return (
    <div className="flex h-full flex-col justify-between gap-4">
      {/* Top profile bar + quick actions */}
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <label htmlFor="active-profile-select" className="sr-only">
            Active profile
          </label>
          <select
            id="active-profile-select"
            aria-label="Active profile"
            value={timer.activeProfileId}
            onChange={(e) => void requestSwitchProfile(e.target.value)}
            className="h-8 max-w-[190px] truncate rounded-[var(--radius-pill)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-xs font-medium text-[var(--text-primary)] shadow-[var(--shadow-sm)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)]"
          >
            {appData.profiles.map((p) => (
              <option key={p.id} value={p.id}>
                {p.name} ({formatCompactDurationSecs(p.intervalSeconds)})
              </option>
            ))}
          </select>
          <StatusBadge status={timer.status} />
          {isScheduleSession && (
            <span className="rounded-[var(--radius-pill)] bg-[var(--accent-soft)] px-2 py-0.5 text-[11px] font-medium text-[var(--accent)]">
              Daily Schedule
            </span>
          )}
        </div>

        <div className="flex items-center gap-1">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => void toggleSoundMuted()}
            aria-label={effectiveMuted ? "Unmute alarm sound" : "Mute alarm sound"}
            title={effectiveMuted ? "Unmute sound" : "Mute sound"}
          >
            {effectiveMuted ? (
              <VolumeX className="h-4 w-4 text-[var(--text-muted)]" />
            ) : (
              <Volume2 className="h-4 w-4" />
            )}
          </Button>
          <Button
            variant={floatingVisible ? "secondary" : "ghost"}
            size="sm"
            onClick={() => void toggleFloatingWindow()}
            aria-label={
              floatingVisible ? "Hide floating mini timer" : "Show floating mini timer"
            }
            title="Toggle floating mini timer"
          >
            <PictureInPicture2 className="h-4 w-4" />
          </Button>
        </div>
      </div>

      {/* Manual session vs schedule notice */}
      {scheduleState?.runtime.manualPrecedence && (
        <div
          role="status"
          className="rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2 text-xs text-[var(--text-secondary)]"
        >
          Manual timer active · Daily schedule resumes after this session ends
        </div>
      )}

      {/* Missed interval recovery banner */}
      {(missedNotice || timer.missedIntervalsCount > 0) && (
        <div
          role="status"
          className="flex items-center justify-between gap-3 rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-xs shadow-[var(--shadow-sm)]"
        >
          <p className="text-[var(--text-secondary)]">
            {missedNotice?.message ??
              `${timer.missedIntervalsCount} interval reminder missed while away.`}
          </p>
          <Button variant="ghost" size="sm" onClick={() => void dismissMissedNotice()}>
            Dismiss
          </Button>
        </div>
      )}

      {/* Nonblocking alarm notice */}
      {isAlarm && appData.settings.prominentAlarmOverlay && (
        <div
          role="alert"
          className="flex items-center justify-between gap-3 rounded-[var(--radius-lg)] border border-[var(--status-alarm)]/35 bg-[var(--status-alarm)]/10 px-4 py-3"
        >
          <div className="min-w-0">
            <p className="text-sm font-semibold text-[var(--text-primary)]">
              {timer.activeProfileName} complete
            </p>
            <p className="tabular-nums text-xs text-[var(--text-secondary)]">
              Alarm auto-stops in {formatDurationMs(timer.alarmRemainingMs)}
              {timer.repeatEnabled ? " · Next interval counting down" : ""}
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            <Button variant="danger" size="sm" onClick={() => void dismissAlarm()}>
              <BellOff className="h-3.5 w-3.5" aria-hidden="true" />
              Dismiss
            </Button>
          </div>
        </div>
      )}

      {/* Centerpiece countdown */}
      <div className="flex flex-1 flex-col items-center justify-center py-2">
        <CountdownRing
          progress={isAlarm && !timer.repeatEnabled ? 1 : timer.progress}
          status={timer.status}
          compact={compact}
        >
          <span className="tabular-nums mt-1 text-xs font-medium tracking-wider text-[var(--text-muted)] uppercase">
            {isAlarm
              ? timer.repeatEnabled
                ? `Alarm (${formatDurationMs(timer.alarmRemainingMs)})`
                : "Alarm Active"
              : isScheduleSession
                ? "Daily Schedule"
                : timer.activeProfileName}
          </span>
          <div
            className={`tabular-nums mt-1 font-semibold tracking-[-0.03em] text-[var(--text-primary)] ${
              compact ? "text-4xl" : "text-5xl"
            }`}
            aria-label={`Remaining time ${formatDurationMs(primaryDisplayMs)}`}
          >
            {formatDurationMs(primaryDisplayMs)}
          </div>
          <div className="tabular-nums mt-2 flex items-center gap-2 text-xs text-[var(--text-secondary)]">
            <span>Elapsed {formatDurationMs(timer.elapsedMs)}</span>
            {nextReminderText && (isRunning || (isAlarm && timer.repeatEnabled)) ? (
              <>
                <span aria-hidden="true">·</span>
                <span>Next {nextReminderText}</span>
              </>
            ) : null}
          </div>
        </CountdownRing>

        {/* Quick duration presets + Custom numeric input */}
        <div className="mt-5 flex flex-col items-center gap-2.5">
          <div
            className="flex flex-wrap items-center justify-center gap-1.5"
            role="group"
            aria-label="Quick interval presets"
          >
            {DURATION_PRESET_MINUTES.map((mins) => {
              const secs = mins * 60;
              const selected = activeSeconds === secs;
              return (
                <button
                  key={mins}
                  type="button"
                  onClick={() => {
                    setShowCustomInput(false);
                    void requestQuickDuration(secs);
                  }}
                  className={`tabular-nums rounded-[var(--radius-pill)] px-3 py-1 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)] ${
                    selected
                      ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "bg-[var(--bg-subtle)] text-[var(--text-secondary)] hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  {mins}m
                </button>
              );
            })}
            <button
              type="button"
              aria-expanded={showCustomInput}
              onClick={() => setShowCustomInput((v) => !v)}
              className={`tabular-nums rounded-[var(--radius-pill)] px-3 py-1 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--accent)] ${
                showCustomInput || !isPresetMatch
                  ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "bg-[var(--bg-subtle)] text-[var(--text-secondary)] hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--text-primary)]"
              }`}
            >
              {!isPresetMatch
                ? `Custom (${formatCompactDurationSecs(activeSeconds)})`
                : "Custom"}
            </button>
          </div>

          {showCustomInput && (
            <div className="rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-2 shadow-[var(--shadow-sm)]">
              <CustomDurationInput
                key={activeSeconds}
                initialSeconds={activeSeconds}
                inputId="main-custom-interval"
                onApply={(secs) => {
                  void requestQuickDuration(secs);
                  setShowCustomInput(false);
                }}
              />
            </div>
          )}
        </div>
      </div>

      {/* Primary controls */}
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-center gap-2">
          {isIdleOrStopped && (
            <Button
              variant="primary"
              size="lg"
              className="min-w-[132px]"
              onClick={() => void startTimer()}
            >
              <Play className="h-4 w-4" aria-hidden="true" />
              Start
            </Button>
          )}

          {isRunning && (
            <Button
              variant="primary"
              size="lg"
              className="min-w-[132px]"
              onClick={() => void pauseTimer()}
            >
              <Pause className="h-4 w-4" aria-hidden="true" />
              Pause
            </Button>
          )}

          {isPaused && (
            <Button
              variant="primary"
              size="lg"
              className="min-w-[132px]"
              onClick={() => void resumeTimer()}
            >
              <Play className="h-4 w-4" aria-hidden="true" />
              Resume
            </Button>
          )}

          {isAlarm && (
            <Button
              variant="danger"
              size="lg"
              className="min-w-[140px]"
              onClick={() => void dismissAlarm()}
            >
              <BellOff className="h-4 w-4" aria-hidden="true" />
              Dismiss Alarm
            </Button>
          )}

          <Button
            variant="secondary"
            size="lg"
            onClick={() => void restartTimer()}
            aria-label="Restart interval"
            title="Restart current interval"
          >
            <RotateCcw className="h-4 w-4" aria-hidden="true" />
            Restart
          </Button>

          {!isIdleOrStopped && (
            <>
              <Button
                variant="secondary"
                size="lg"
                onClick={() => void skipTimer()}
                aria-label="Skip to next interval"
                title="Skip to next interval"
              >
                <SkipForward className="h-4 w-4" aria-hidden="true" />
                Skip
              </Button>
              <Button
                variant="ghost"
                size="lg"
                onClick={() => void stopTimer()}
                aria-label="Stop timer"
                title="Stop timer"
              >
                <Square className="h-4 w-4" aria-hidden="true" />
                Stop
              </Button>
            </>
          )}

          {timer.status === "stopped" && (
            <Button
              variant="ghost"
              size="lg"
              onClick={() => void resetTimer()}
              aria-label="Reset timer"
            >
              Reset
            </Button>
          )}
        </div>

        {/* Quiet footer metadata */}
        <div className="flex items-center justify-between border-t border-[var(--border-subtle)] pt-3 text-xs text-[var(--text-muted)]">
          <span className="tabular-nums">
            Cycle #{timer.cycleCount + 1} ·{" "}
            {timer.repeatEnabled ? "Repeat on" : "Single run"}
          </span>
          <span className="tabular-nums">
            Alarm {timer.alarmDurationSecs}s ·{" "}
            {effectiveMuted ? "Muted" : `${timer.volume}%`}
          </span>
        </div>
      </div>
    </div>
  );
}
