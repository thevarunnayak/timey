import type { TimerStatus } from "../../types/interval";

interface StatusBadgeProps {
  status: TimerStatus;
}

const STATUS_META: Record<TimerStatus, { label: string; dotClass: string }> = {
  idle: { label: "Ready", dotClass: "bg-[var(--status-idle)]" },
  running: {
    label: "Running",
    dotClass: "bg-[var(--status-running)] animate-pulse",
  },
  paused: { label: "Paused", dotClass: "bg-[var(--status-paused)]" },
  alarm: {
    label: "Alarm",
    dotClass: "bg-[var(--status-alarm)] animate-ping",
  },
  stopped: { label: "Stopped", dotClass: "bg-[var(--status-idle)]" },
};

export function StatusBadge({ status }: StatusBadgeProps) {
  const meta = STATUS_META[status];
  return (
    <span
      className="inline-flex items-center gap-2 rounded-[var(--radius-pill)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-xs font-medium text-[var(--text-secondary)]"
      aria-live="polite"
    >
      <span className="relative flex h-2 w-2">
        <span
          className={`inline-flex h-2 w-2 rounded-full ${meta.dotClass}`}
          aria-hidden="true"
        />
      </span>
      {meta.label}
    </span>
  );
}
