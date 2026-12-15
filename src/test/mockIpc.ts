import type { IntervalIpcClient } from "../services/tauriClient";
import type {
  AppMetadata,
  AppSettings,
  CustomSound,
  MissedIntervalNotice,
  PersistedAppData,
  TimerProfile,
  TimerSnapshot,
} from "../types/interval";

export function createDefaultMockAppData(onboardingCompleted = true): PersistedAppData {
  return {
    schemaVersion: 1,
    activeProfileId: "deep-work",
    customSounds: [],
    settings: {
      theme: "system",
      accentColor: "slate",
      compactMode: false,
      startOnLogin: false,
      closeToTray: true,
      launchMinimized: false,
      restoreSession: true,
      defaultProfileId: "deep-work",
      onboardingCompleted,
      sleepWakePolicy: "notify_once",
      soundEnabled: true,
      notificationsEnabled: true,
      notifyOnAlarm: true,
      notifyOnMissedInterval: true,
      notifyOnSessionRestored: true,
      prominentAlarmOverlay: true,
      floatingEnabled: false,
      floatingAlwaysOnTop: true,
      floatingSize: "standard",
      floatingOpacity: 95,
      floatingPosition: null,
      shortcuts: {
        startPause: "CommandOrControl+Shift+Space",
        restart: "CommandOrControl+Shift+R",
        skip: "CommandOrControl+Shift+S",
        showHide: "CommandOrControl+Shift+I",
      },
    },
    profiles: [
      {
        id: "deep-work",
        name: "Deep Work",
        description: "Focused work block with gentle interval chime",
        isBuiltIn: true,
        intervalSeconds: 1800,
        alarmDurationSecs: 10,
        soundId: "gentle",
        volume: 70,
        repeatEnabled: true,
        notificationsEnabled: true,
      },
      {
        id: "movement",
        name: "Movement",
        description: "Stand up and move around regularly",
        isBuiltIn: true,
        intervalSeconds: 2700,
        alarmDurationSecs: 10,
        soundId: "softBell",
        volume: 70,
        repeatEnabled: true,
        notificationsEnabled: true,
      },
    ],
  };
}

export function createMockIpcClient(options?: {
  onboardingCompleted?: boolean;
  initialStatus?: TimerSnapshot["status"];
}) {
  let appData = createDefaultMockAppData(options?.onboardingCompleted ?? true);
  const activeProfile = () =>
    appData.profiles.find((p) => p.id === appData.activeProfileId) ??
    appData.profiles[0]!;

  let timer: TimerSnapshot = {
    status: options?.initialStatus ?? "idle",
    activeProfileId: activeProfile().id,
    activeProfileName: activeProfile().name,
    intervalDurationMs: activeProfile().intervalSeconds * 1000,
    remainingMs:
      options?.initialStatus === "alarm" && !activeProfile().repeatEnabled
        ? 0
        : activeProfile().intervalSeconds * 1000,
    elapsedMs:
      options?.initialStatus === "alarm" && !activeProfile().repeatEnabled
        ? activeProfile().intervalSeconds * 1000
        : 0,
    progress:
      options?.initialStatus === "alarm" && !activeProfile().repeatEnabled ? 1 : 0,
    alarmDurationSecs: activeProfile().alarmDurationSecs,
    alarmRemainingMs:
      options?.initialStatus === "alarm" ? activeProfile().alarmDurationSecs * 1000 : 0,
    repeatEnabled: activeProfile().repeatEnabled,
    soundId: activeProfile().soundId,
    soundMuted: false,
    volume: activeProfile().volume,
    cycleCount: options?.initialStatus === "alarm" ? 1 : 0,
    nextReminderEpochMs: null,
    missedIntervalsCount: 0,
  };

  const timerListeners = new Set<(s: TimerSnapshot) => void>();
  const dataListeners = new Set<(d: PersistedAppData) => void>();
  const missedListeners = new Set<(n: MissedIntervalNotice) => void>();

  const emitTimer = () => {
    for (const fn of timerListeners) fn({ ...timer });
  };
  const emitData = () => {
    for (const fn of dataListeners) fn(structuredClone(appData));
  };

  const syncTimerToProfile = (reset: boolean) => {
    const p = activeProfile();
    timer = {
      ...timer,
      activeProfileId: p.id,
      activeProfileName: p.name,
      intervalDurationMs: p.intervalSeconds * 1000,
      remainingMs: reset ? p.intervalSeconds * 1000 : timer.remainingMs,
      elapsedMs: reset ? 0 : timer.elapsedMs,
      progress: reset ? 0 : timer.progress,
      alarmDurationSecs: p.alarmDurationSecs,
      repeatEnabled: p.repeatEnabled,
      soundId: p.soundId,
      volume: p.volume,
      status: reset ? "idle" : timer.status,
    };
  };

  const metadata: AppMetadata = {
    version: "1.0.0",
    license: "MIT",
    repositoryUrl: "https://github.com/thevarunnayak/timey",
    platform: "macos",
  };

  const client: IntervalIpcClient = {
    getTimerState: async () => ({ ...timer }),
    timerStart: async () => {
      timer = {
        ...timer,
        status: "running",
        remainingMs: timer.intervalDurationMs,
        elapsedMs: 0,
        progress: 0,
        nextReminderEpochMs: Date.now() + timer.intervalDurationMs,
      };
      emitTimer();
      return { ...timer };
    },
    timerPause: async () => {
      timer = { ...timer, status: "paused", nextReminderEpochMs: null };
      emitTimer();
      return { ...timer };
    },
    timerResume: async () => {
      timer = {
        ...timer,
        status: "running",
        nextReminderEpochMs: Date.now() + timer.remainingMs,
      };
      emitTimer();
      return { ...timer };
    },
    timerRestart: async () => {
      timer = {
        ...timer,
        status: "running",
        remainingMs: timer.intervalDurationMs,
        elapsedMs: 0,
        progress: 0,
        alarmRemainingMs: 0,
      };
      emitTimer();
      return { ...timer };
    },
    timerStop: async () => {
      timer = {
        ...timer,
        status: "stopped",
        remainingMs: timer.intervalDurationMs,
        alarmRemainingMs: 0,
        nextReminderEpochMs: null,
      };
      emitTimer();
      return { ...timer };
    },
    timerSkip: async () => {
      timer = {
        ...timer,
        status: "running",
        cycleCount: timer.cycleCount + 1,
        remainingMs: timer.intervalDurationMs,
        elapsedMs: 0,
        alarmRemainingMs: 0,
      };
      emitTimer();
      return { ...timer };
    },
    timerReset: async () => {
      timer = {
        ...timer,
        status: "idle",
        cycleCount: 0,
        remainingMs: timer.intervalDurationMs,
        elapsedMs: 0,
        progress: 0,
        alarmRemainingMs: 0,
        nextReminderEpochMs: null,
      };
      emitTimer();
      return { ...timer };
    },
    dismissAlarm: async () => {
      timer = {
        ...timer,
        status: timer.repeatEnabled ? "running" : "stopped",
        alarmRemainingMs: 0,
        remainingMs: timer.repeatEnabled ? timer.remainingMs : timer.intervalDurationMs,
      };
      emitTimer();
      return { ...timer };
    },
    acknowledgeMissed: async () => {
      timer = { ...timer, missedIntervalsCount: 0 };
      emitTimer();
      return { ...timer };
    },
    getAppData: async () => structuredClone(appData),
    getAppMetadata: async () => metadata,
    updateSettings: async (settings: AppSettings) => {
      appData = { ...appData, settings };
      emitData();
      return structuredClone(appData);
    },
    upsertProfile: async (profile: TimerProfile) => {
      const idx = appData.profiles.findIndex((p) => p.id === profile.id);
      if (idx >= 0) {
        appData.profiles[idx] = profile;
      } else {
        appData.profiles.push(profile);
      }
      if (appData.activeProfileId === profile.id) {
        const isInactive = timer.status === "idle" || timer.status === "stopped";
        syncTimerToProfile(isInactive);
        emitTimer();
      }
      emitData();
      return structuredClone(appData);
    },
    deleteProfile: async (profileId: string) => {
      appData.profiles = appData.profiles.filter((p) => p.id !== profileId);
      if (appData.activeProfileId === profileId && appData.profiles[0]) {
        appData.activeProfileId = appData.profiles[0].id;
        syncTimerToProfile(true);
        emitTimer();
      }
      emitData();
      return structuredClone(appData);
    },
    switchProfile: async (profileId: string, force: boolean) => {
      const active =
        timer.status === "running" ||
        timer.status === "paused" ||
        timer.status === "alarm";
      if (active && !force && appData.activeProfileId !== profileId) {
        return {
          switched: false,
          requiresConfirmation: true,
          appData: structuredClone(appData),
          timer: { ...timer },
        };
      }
      appData.activeProfileId = profileId;
      syncTimerToProfile(true);
      emitTimer();
      emitData();
      return {
        switched: true,
        requiresConfirmation: false,
        appData: structuredClone(appData),
        timer: { ...timer },
      };
    },
    applyQuickDuration: async (intervalSeconds: number) => {
      const active =
        timer.status === "running" ||
        timer.status === "paused" ||
        timer.status === "alarm";
      if (active) {
        return {
          switched: false,
          requiresConfirmation: true,
          appData: structuredClone(appData),
          timer: { ...timer },
        };
      }
      const p = activeProfile();
      p.intervalSeconds = intervalSeconds;
      syncTimerToProfile(true);
      emitTimer();
      emitData();
      return {
        switched: true,
        requiresConfirmation: false,
        appData: structuredClone(appData),
        timer: { ...timer },
      };
    },
    previewSound: async () => {},
    stopSoundPreview: async () => {},
    toggleSoundMuted: async () => {
      timer = { ...timer, soundMuted: !timer.soundMuted };
      emitTimer();
      emitData();
      return structuredClone(appData);
    },
    pickAndImportSound: async (): Promise<CustomSound | null> => null,
    deleteCustomSound: async (soundId: string) => {
      appData.customSounds = appData.customSounds.filter((s) => s.id !== soundId);
      emitData();
      return structuredClone(appData);
    },
    resetToDefaults: async () => {
      appData = createDefaultMockAppData(true);
      syncTimerToProfile(true);
      emitTimer();
      emitData();
      return structuredClone(appData);
    },
    toggleFloatingWindow: async (visible?: boolean) => {
      const next = visible ?? !appData.settings.floatingEnabled;
      appData.settings.floatingEnabled = next;
      emitData();
      return next;
    },
    setFloatingAlwaysOnTop: async () => {},
    setFloatingSize: async () => {},
    showMainWindow: async () => {},
    quitApp: async () => {},
    onTimerState: async (handler) => {
      timerListeners.add(handler);
      return () => timerListeners.delete(handler);
    },
    onAppDataUpdated: async (handler) => {
      dataListeners.add(handler);
      return () => dataListeners.delete(handler);
    },
    onMissedInterval: async (handler) => {
      missedListeners.add(handler);
      return () => missedListeners.delete(handler);
    },
  };

  return { client };
}
