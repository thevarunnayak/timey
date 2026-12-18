import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AppMetadata,
  AppSettings,
  CustomSound,
  DailySchedule,
  DailyScheduleState,
  MissedIntervalNotice,
  PersistedAppData,
  SwitchProfileResult,
  TimerProfile,
  TimerSnapshot,
} from "../types/interval";

export function isTauriRuntime(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

export interface IntervalIpcClient {
  getTimerState(): Promise<TimerSnapshot>;
  timerStart(): Promise<TimerSnapshot>;
  timerPause(): Promise<TimerSnapshot>;
  timerResume(): Promise<TimerSnapshot>;
  timerRestart(): Promise<TimerSnapshot>;
  timerStop(): Promise<TimerSnapshot>;
  timerSkip(): Promise<TimerSnapshot>;
  timerReset(): Promise<TimerSnapshot>;
  dismissAlarm(): Promise<TimerSnapshot>;
  acknowledgeMissed(): Promise<TimerSnapshot>;
  getAppData(): Promise<PersistedAppData>;
  getAppMetadata(): Promise<AppMetadata>;
  updateSettings(settings: AppSettings): Promise<PersistedAppData>;
  upsertProfile(profile: TimerProfile): Promise<PersistedAppData>;
  deleteProfile(profileId: string): Promise<PersistedAppData>;
  switchProfile(profileId: string, force: boolean): Promise<SwitchProfileResult>;
  applyQuickDuration(
    intervalSeconds: number,
    force?: boolean,
  ): Promise<SwitchProfileResult>;
  previewSound(soundId: string, volume: number): Promise<void>;
  stopSoundPreview(): Promise<void>;
  toggleSoundMuted(): Promise<PersistedAppData>;
  pickAndImportSound(): Promise<CustomSound | null>;
  deleteCustomSound(soundId: string): Promise<PersistedAppData>;
  resetToDefaults(): Promise<PersistedAppData>;
  toggleFloatingWindow(visible?: boolean): Promise<boolean>;
  setFloatingAlwaysOnTop(alwaysOnTop: boolean): Promise<void>;
  setFloatingSize(size: "compact" | "standard"): Promise<void>;
  showMainWindow(): Promise<void>;
  quitApp(): Promise<void>;
  getScheduleState(): Promise<DailyScheduleState>;
  updateDailySchedule(schedule: DailySchedule): Promise<DailyScheduleState>;
  setDailyScheduleEnabled(enabled: boolean): Promise<DailyScheduleState>;
  setDailySchedulePaused(paused: boolean): Promise<DailyScheduleState>;
  skipDailyScheduleToday(): Promise<DailyScheduleState>;
  onTimerState(handler: (snapshot: TimerSnapshot) => void): Promise<UnlistenFn>;
  onAppDataUpdated(handler: (data: PersistedAppData) => void): Promise<UnlistenFn>;
  onMissedInterval(handler: (notice: MissedIntervalNotice) => void): Promise<UnlistenFn>;
  onScheduleState(handler: (state: DailyScheduleState) => void): Promise<UnlistenFn>;
}

const tauriIpcClient: IntervalIpcClient = {
  getTimerState: () => invoke<TimerSnapshot>("get_timer_state"),
  timerStart: () => invoke<TimerSnapshot>("timer_start"),
  timerPause: () => invoke<TimerSnapshot>("timer_pause"),
  timerResume: () => invoke<TimerSnapshot>("timer_resume"),
  timerRestart: () => invoke<TimerSnapshot>("timer_restart"),
  timerStop: () => invoke<TimerSnapshot>("timer_stop"),
  timerSkip: () => invoke<TimerSnapshot>("timer_skip"),
  timerReset: () => invoke<TimerSnapshot>("timer_reset"),
  dismissAlarm: () => invoke<TimerSnapshot>("dismiss_alarm"),
  acknowledgeMissed: () => invoke<TimerSnapshot>("acknowledge_missed"),
  getAppData: () => invoke<PersistedAppData>("get_app_data"),
  getAppMetadata: () => invoke<AppMetadata>("get_app_metadata"),
  updateSettings: (settings) => invoke<PersistedAppData>("update_settings", { settings }),
  upsertProfile: (profile) => invoke<PersistedAppData>("upsert_profile", { profile }),
  deleteProfile: (profileId) => invoke<PersistedAppData>("delete_profile", { profileId }),
  switchProfile: (profileId, force) =>
    invoke<SwitchProfileResult>("switch_profile", { profileId, force }),
  applyQuickDuration: (intervalSeconds, force = false) =>
    invoke<SwitchProfileResult>("apply_quick_duration", { intervalSeconds, force }),
  previewSound: (soundId, volume) => invoke<void>("preview_sound", { soundId, volume }),
  stopSoundPreview: () => invoke<void>("stop_sound_preview"),
  toggleSoundMuted: () => invoke<PersistedAppData>("toggle_sound_muted"),
  async pickAndImportSound() {
    const selected = await open({
      multiple: false,
      directory: false,
      title: "Import Custom Alarm Sound",
      filters: [
        {
          name: "Audio Files",
          extensions: ["wav", "mp3", "ogg", "flac"],
        },
      ],
    });
    if (!selected || Array.isArray(selected)) {
      return null;
    }
    return invoke<CustomSound>("import_custom_sound", { sourcePath: selected });
  },
  deleteCustomSound: (soundId) =>
    invoke<PersistedAppData>("delete_custom_sound", { soundId }),
  resetToDefaults: () => invoke<PersistedAppData>("reset_to_defaults"),
  toggleFloatingWindow: (visible) =>
    invoke<boolean>("toggle_floating_window", { visible: visible ?? null }),
  setFloatingAlwaysOnTop: (alwaysOnTop) =>
    invoke<void>("set_floating_always_on_top", { alwaysOnTop }),
  setFloatingSize: (size) => invoke<void>("set_floating_size", { size }),
  showMainWindow: () => invoke<void>("show_main_window"),
  quitApp: () => invoke<void>("quit_app"),
  getScheduleState: () => invoke<DailyScheduleState>("get_schedule_state"),
  updateDailySchedule: (schedule) =>
    invoke<DailyScheduleState>("update_daily_schedule", { schedule }),
  setDailyScheduleEnabled: (enabled) =>
    invoke<DailyScheduleState>("set_daily_schedule_enabled", { enabled }),
  setDailySchedulePaused: (paused) =>
    invoke<DailyScheduleState>("set_daily_schedule_paused", { paused }),
  skipDailyScheduleToday: () => invoke<DailyScheduleState>("skip_daily_schedule_today"),
  onTimerState: (handler) =>
    listen<TimerSnapshot>("timer:state", (event) => handler(event.payload)),
  onAppDataUpdated: (handler) =>
    listen<PersistedAppData>("app:data-updated", (event) => handler(event.payload)),
  onMissedInterval: (handler) =>
    listen<MissedIntervalNotice>("app:missed-interval", (event) =>
      handler(event.payload),
    ),
  onScheduleState: (handler) =>
    listen<DailyScheduleState>("schedule:state", (event) => handler(event.payload)),
};

declare global {
  interface Window {
    __INTERVAL_IPC_MOCK__?: IntervalIpcClient;
  }
}

export function getIpcClient(): IntervalIpcClient {
  if (typeof window !== "undefined" && window.__INTERVAL_IPC_MOCK__) {
    return window.__INTERVAL_IPC_MOCK__;
  }
  return tauriIpcClient;
}
