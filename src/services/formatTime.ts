/**
 * Formats milliseconds into `MM:SS` or `HH:MM:SS` for tabular countdown rendering.
 */
export function formatDurationMs(ms: number): string {
  const clamped = Math.max(0, Math.ceil(ms / 1000));
  const hours = Math.floor(clamped / 3600);
  const minutes = Math.floor((clamped % 3600) / 60);
  const seconds = clamped % 60;

  const mm = String(minutes).padStart(2, "0");
  const ss = String(seconds).padStart(2, "0");

  if (hours > 0) {
    const hh = String(hours).padStart(2, "0");
    return `${hh}:${mm}:${ss}`;
  }
  return `${mm}:${ss}`;
}

/**
 * Formats seconds into a compact human-readable label (e.g. `30m`, `1h 15m`, `45s`).
 */
export function formatCompactDurationSecs(totalSeconds: number): string {
  const safe = Math.max(0, Math.floor(totalSeconds));
  const hours = Math.floor(safe / 3600);
  const minutes = Math.floor((safe % 3600) / 60);
  const seconds = safe % 60;

  const parts: string[] = [];
  if (hours > 0) parts.push(`${hours}h`);
  if (minutes > 0) parts.push(`${minutes}m`);
  if (seconds > 0 || parts.length === 0) parts.push(`${seconds}s`);
  return parts.join(" ");
}

/**
 * Splits total seconds into whole hours, minutes, and seconds fields.
 */
export function splitSecondsToHms(totalSeconds: number): {
  hours: number;
  minutes: number;
  seconds: number;
} {
  const safe = Math.max(0, Math.floor(totalSeconds));
  return {
    hours: Math.floor(safe / 3600),
    minutes: Math.floor((safe % 3600) / 60),
    seconds: safe % 60,
  };
}

/**
 * Combines hours, minutes, and seconds into total integer seconds.
 */
export function hmsToTotalSeconds(
  hours: number,
  minutes: number,
  seconds: number,
): number {
  return (
    Math.max(0, Math.floor(hours)) * 3600 +
    Math.max(0, Math.floor(minutes)) * 60 +
    Math.max(0, Math.floor(seconds))
  );
}

/**
 * Formats an epoch timestamp in milliseconds as local short clock time (e.g. `10:15 AM`).
 */
export function formatReminderClockTime(epochMs: number | null): string | null {
  if (epochMs === null || !Number.isFinite(epochMs)) {
    return null;
  }
  return new Intl.DateTimeFormat(undefined, {
    hour: "numeric",
    minute: "2-digit",
  }).format(new Date(epochMs));
}

/**
 * Formats minutes since local midnight (0..1439) to HTML `<input type="time">` `HH:MM`.
 */
export function minutesToTimeInputValue(minutesOfDay: number): string {
  const clamped = Math.max(0, Math.min(24 * 60 - 1, Math.floor(minutesOfDay)));
  const hh = String(Math.floor(clamped / 60)).padStart(2, "0");
  const mm = String(clamped % 60).padStart(2, "0");
  return `${hh}:${mm}`;
}

/**
 * Parses `HH:MM` `<input type="time">` string into minutes since midnight, or `null` if invalid.
 */
export function timeInputValueToMinutes(value: string): number | null {
  const match = /^(\d{2}):(\d{2})$/.exec(value.trim());
  if (!match) return null;
  const hh = Number(match[1]);
  const mm = Number(match[2]);
  if (Number.isNaN(hh) || Number.isNaN(mm) || hh < 0 || hh > 23 || mm < 0 || mm > 59) {
    return null;
  }
  return hh * 60 + mm;
}

/**
 * Formats minutes since local midnight as human local clock time (e.g. `10:00 AM`).
 */
export function formatMinutesOfDayClock(minutesOfDay: number): string {
  const clamped = Math.max(0, Math.min(24 * 60 - 1, Math.floor(minutesOfDay)));
  const date = new Date(2000, 0, 1, Math.floor(clamped / 60), clamped % 60, 0, 0);
  return new Intl.DateTimeFormat(undefined, {
    hour: "numeric",
    minute: "2-digit",
  }).format(date);
}
