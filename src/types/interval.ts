export type TimerStatus = "idle" | "running" | "paused" | "alarm" | "stopped";
export type SessionSource = "manual" | "schedule";
export type ScheduleWeekday = "mon" | "tue" | "wed" | "thu" | "fri" | "sat" | "sun";
export type ScheduleStatus =
  "disabled" | "waiting" | "active" | "paused" | "completedToday" | "skippedToday";

export type ThemePreference = "system" | "light" | "dark";
export type AccentColor = "slate" | "teal" | "amber" | "rose" | "mono";
export type SleepWakePolicy = "notify_once" | "skip_missed" | "restart_fresh";
export type FloatingSize = "compact" | "standard";

export type BuiltInSoundId = "gentle" | "classic" | "digital" | "softBell" | "silent";

export interface TimerSnapshot {
  status: TimerStatus;
  activeProfileId: string;
  activeProfileName: string;
  intervalDurationMs: number;
  remainingMs: number;
  elapsedMs: number;
  progress: number;
  alarmDurationSecs: number;
  alarmRemainingMs: number;
  repeatEnabled: boolean;
  soundId: string;
  soundMuted: boolean;
  volume: number;
  cycleCount: number;
  nextReminderEpochMs: number | null;
  missedIntervalsCount: number;
  sessionSource: SessionSource;
}

export interface TimerProfile {
  id: string;
  name: string;
  description: string;
  isBuiltIn: boolean;
  intervalSeconds: number;
  alarmDurationSecs: number;
  soundId: string;
  volume: number;
  repeatEnabled: boolean;
  notificationsEnabled: boolean;
}

export interface CustomSound {
  id: string;
  name: string;
  fileName: string;
  filePath: string;
  missing: boolean;
}

export interface ShortcutConfig {
  startPause: string;
  restart: string;
  skip: string;
  showHide: string;
}

export interface WindowPosition {
  x: number;
  y: number;
}

export interface AppSettings {
  theme: ThemePreference;
  accentColor: AccentColor;
  compactMode: boolean;
  startOnLogin: boolean;
  closeToTray: boolean;
  launchMinimized: boolean;
  restoreSession: boolean;
  defaultProfileId: string;
  onboardingCompleted: boolean;
  sleepWakePolicy: SleepWakePolicy;
  soundEnabled: boolean;
  notificationsEnabled: boolean;
  notifyOnAlarm: boolean;
  notifyOnMissedInterval: boolean;
  notifyOnSessionRestored: boolean;
  prominentAlarmOverlay: boolean;
  floatingEnabled: boolean;
  floatingAlwaysOnTop: boolean;
  floatingSize: FloatingSize;
  floatingOpacity: number;
  floatingPosition: WindowPosition | null;
  shortcuts: ShortcutConfig;
}

export interface DailySchedule {
  enabled: boolean;
  startMinutesLocal: number;
  endMinutesLocal: number;
  intervalMinutes: number;
  daysOfWeek: ScheduleWeekday[];
  skippedDate: string | null;
  paused: boolean;
}

export interface ScheduleRuntimeSnapshot {
  status: ScheduleStatus;
  sessionSource: SessionSource;
  manualPrecedence: boolean;
  localDate: string;
  windowStartEpochMs: number | null;
  windowEndEpochMs: number | null;
  nextReminderEpochMs: number | null;
  nextActivationEpochMs: number | null;
  paused: boolean;
  skippedToday: boolean;
}

export interface DailyScheduleState {
  schedule: DailySchedule;
  runtime: ScheduleRuntimeSnapshot;
}

export interface PersistedAppData {
  schemaVersion: number;
  settings: AppSettings;
  profiles: TimerProfile[];
  activeProfileId: string;
  customSounds: CustomSound[];
  dailySchedule: DailySchedule;
}

export interface SwitchProfileResult {
  switched: boolean;
  requiresConfirmation: boolean;
  appData: PersistedAppData;
  timer: TimerSnapshot;
}

export interface MissedIntervalNotice {
  missedCount: number;
  policy: SleepWakePolicy;
  message: string;
}

export interface AppMetadata {
  version: string;
  license: string;
  repositoryUrl: string;
  platform: string;
}

export const BUILT_IN_SOUNDS: ReadonlyArray<{
  id: BuiltInSoundId;
  label: string;
  description: string;
}> = [
  { id: "gentle", label: "Gentle", description: "Warm harmonic chime" },
  { id: "classic", label: "Classic", description: "Clean double bell tone" },
  { id: "digital", label: "Digital", description: "Crisp modern pulse" },
  { id: "softBell", label: "Soft Bell", description: "Calm resonant bell" },
  { id: "silent", label: "Silent", description: "Visual & notification only" },
];

export const DURATION_PRESET_MINUTES = [15, 30, 45, 60] as const;

export const SCHEDULE_INTERVAL_PRESET_MINUTES = [15, 20, 30, 45, 60] as const;

export const SCHEDULE_WEEKDAYS: ReadonlyArray<{
  id: ScheduleWeekday;
  shortLabel: string;
  label: string;
}> = [
  { id: "mon", shortLabel: "Mon", label: "Monday" },
  { id: "tue", shortLabel: "Tue", label: "Tuesday" },
  { id: "wed", shortLabel: "Wed", label: "Wednesday" },
  { id: "thu", shortLabel: "Thu", label: "Thursday" },
  { id: "fri", shortLabel: "Fri", label: "Friday" },
  { id: "sat", shortLabel: "Sat", label: "Saturday" },
  { id: "sun", shortLabel: "Sun", label: "Sunday" },
];
