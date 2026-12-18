import {
  BellOff,
  Maximize2,
  Minimize2,
  Pause,
  Pin,
  PinOff,
  Play,
  RotateCcw,
  X,
} from "lucide-react";
import { useEffect } from "react";
import { formatDurationMs } from "../../services/formatTime";
import { useIntervalStore } from "../../stores/intervalStore";

export function FloatingTimerView() {
  const timer = useIntervalStore((s) => s.timer);
  const appData = useIntervalStore((s) => s.appData);
  const startTimer = useIntervalStore((s) => s.startTimer);
  const pauseTimer = useIntervalStore((s) => s.pauseTimer);
  const resumeTimer = useIntervalStore((s) => s.resumeTimer);
  const restartTimer = useIntervalStore((s) => s.restartTimer);
  const dismissAlarm = useIntervalStore((s) => s.dismissAlarm);
  const toggleFloatingWindow = useIntervalStore((s) => s.toggleFloatingWindow);
  const setFloatingAlwaysOnTop = useIntervalStore((s) => s.setFloatingAlwaysOnTop);
  const setFloatingSize = useIntervalStore((s) => s.setFloatingSize);
  const showMainWindow = useIntervalStore((s) => s.showMainWindow);

  useEffect(() => {
    document.body.classList.add("floating-window");
    return () => document.body.classList.remove("floating-window");
  }, []);

  if (!timer || !appData) {
    return (
      <div className="flex h-full items-center justify-center rounded-[var(--radius-lg)] border border-[var(--border-strong)] bg-[var(--bg-floating)] text-xs text-[var(--text-secondary)]">
        Syncing...
      </div>
    );
  }

  const isCompact = appData.settings.floatingSize === "compact";
  const isAlarm = timer.status === "alarm";
  const isRunning = timer.status === "running";
  const isPaused = timer.status === "paused";
  const opacity = Math.max(0.5, Math.min(1, appData.settings.floatingOpacity / 100));

  const dotColor = isAlarm
    ? "bg-[var(--status-alarm)]"
    : isRunning
      ? "bg-[var(--status-running)]"
      : isPaused
        ? "bg-[var(--status-paused)]"
        : "bg-[var(--status-idle)]";

  return (
    <div
      style={opacity < 1 ? { opacity } : undefined}
      className="flex h-full w-full flex-col justify-between rounded-[var(--radius-lg)] border border-[var(--border-strong)] bg-[var(--bg-surface)] px-3 py-2.5"
    >
      {/* Drag bar */}
      <div
        data-tauri-drag-region
        className="flex cursor-grab items-center justify-between gap-2 active:cursor-grabbing"
      >
        <div data-tauri-drag-region className="flex min-w-0 items-center gap-1.5">
          <span
            className={`inline-block h-2 w-2 shrink-0 rounded-full ${dotColor}`}
            aria-hidden="true"
          />
          <button
            type="button"
            onClick={() => void showMainWindow()}
            className="truncate text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            title="Open main Timey window"
          >
            {isAlarm
              ? `Alarm · ${formatDurationMs(timer.alarmRemainingMs)}`
              : timer.sessionSource === "schedule"
                ? `Schedule · ${timer.activeProfileName}`
                : timer.activeProfileName}
          </button>
        </div>

        <div className="flex items-center gap-0.5">
          <button
            type="button"
            onClick={() =>
              void setFloatingAlwaysOnTop(!appData.settings.floatingAlwaysOnTop)
            }
            aria-label={
              appData.settings.floatingAlwaysOnTop
                ? "Unpin floating window"
                : "Pin floating window on top"
            }
            className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--text-primary)]"
          >
            {appData.settings.floatingAlwaysOnTop ? (
              <Pin className="h-3 w-3 text-[var(--accent)]" />
            ) : (
              <PinOff className="h-3 w-3" />
            )}
          </button>
          <button
            type="button"
            onClick={() => void setFloatingSize(isCompact ? "standard" : "compact")}
            aria-label={isCompact ? "Expand floating window" : "Compact floating window"}
            className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--text-primary)]"
          >
            {isCompact ? (
              <Maximize2 className="h-3 w-3" />
            ) : (
              <Minimize2 className="h-3 w-3" />
            )}
          </button>
          <button
            type="button"
            onClick={() => void toggleFloatingWindow(false)}
            aria-label="Hide floating mini timer"
            className="rounded p-1 text-[var(--text-muted)] hover:bg-[var(--bg-subtle-hover)] hover:text-[var(--text-primary)]"
          >
            <X className="h-3 w-3" />
          </button>
        </div>
      </div>

      {/* Countdown & Controls */}
      <div className="flex items-center justify-between gap-2">
        <span
          className={`tabular-nums font-semibold tracking-tight text-[var(--text-primary)] ${
            isCompact ? "text-xl" : "text-3xl"
          }`}
        >
          {formatDurationMs(
            isAlarm && !timer.repeatEnabled ? timer.alarmRemainingMs : timer.remainingMs,
          )}
        </span>

        <div className="flex items-center gap-1">
          {isAlarm ? (
            <button
              type="button"
              onClick={() => void dismissAlarm()}
              aria-label="Dismiss alarm"
              className="flex h-7 items-center gap-1 rounded-[var(--radius-sm)] bg-[var(--status-alarm)] px-2 text-xs font-medium text-white hover:opacity-90"
            >
              <BellOff className="h-3.5 w-3.5" />
              Dismiss
            </button>
          ) : isRunning ? (
            <button
              type="button"
              onClick={() => void pauseTimer()}
              aria-label="Pause timer"
              className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--accent)] text-[var(--text-on-accent)] hover:bg-[var(--accent-hover)]"
            >
              <Pause className="h-3.5 w-3.5" />
            </button>
          ) : (
            <button
              type="button"
              onClick={() => void (isPaused ? resumeTimer() : startTimer())}
              aria-label={isPaused ? "Resume timer" : "Start timer"}
              className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--accent)] text-[var(--text-on-accent)] hover:bg-[var(--accent-hover)]"
            >
              <Play className="h-3.5 w-3.5" />
            </button>
          )}

          <button
            type="button"
            onClick={() => void restartTimer()}
            aria-label="Restart interval"
            className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-elevated)] hover:text-[var(--text-primary)]"
          >
            <RotateCcw className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>
    </div>
  );
}
