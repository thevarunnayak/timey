export type TimerStatus = "idle" | "running" | "paused" | "alarm" | "stopped";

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

export interface PersistedAppData {
  schemaVersion: number;
  settings: AppSettings;
  profiles: TimerProfile[];
  activeProfileId: string;
  customSounds: CustomSound[];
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
