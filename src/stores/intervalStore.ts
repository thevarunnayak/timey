import { create } from "zustand";
import { getIpcClient, isTauriRuntime } from "../services/tauriClient";
import type {
  AppMetadata,
  AppSettings,
  MissedIntervalNotice,
  PersistedAppData,
  TimerProfile,
  TimerSnapshot,
} from "../types/interval";

export type AppRoute = "timer" | "profiles" | "settings" | "about";

interface PendingProfileSwitch {
  kind: "profile" | "duration";
  profileId?: string;
  profileName?: string;
  intervalSeconds?: number;
}

interface IntervalStoreState {
  route: AppRoute;
  initialized: boolean;
  loading: boolean;
  error: string | null;
  timer: TimerSnapshot | null;
  appData: PersistedAppData | null;
  metadata: AppMetadata | null;
  missedNotice: MissedIntervalNotice | null;
  pendingSwitch: PendingProfileSwitch | null;
  floatingVisible: boolean;

  setRoute: (route: AppRoute) => void;
  clearError: () => void;
  clearPendingSwitch: () => void;
  dismissMissedNotice: () => Promise<void>;
  initialize: () => Promise<() => void>;
  syncTimerState: () => Promise<void>;

  startTimer: () => Promise<void>;
  pauseTimer: () => Promise<void>;
  resumeTimer: () => Promise<void>;
  restartTimer: () => Promise<void>;
  stopTimer: () => Promise<void>;
  skipTimer: () => Promise<void>;
  resetTimer: () => Promise<void>;
  dismissAlarm: () => Promise<void>;

  updateSettings: (partial: Partial<AppSettings>) => Promise<void>;
  upsertProfile: (profile: TimerProfile) => Promise<void>;
  deleteProfile: (profileId: string) => Promise<void>;
  requestSwitchProfile: (profileId: string, force?: boolean) => Promise<void>;
  requestQuickDuration: (intervalSeconds: number, force?: boolean) => Promise<void>;
  confirmPendingSwitch: () => Promise<void>;
  toggleSoundMuted: () => Promise<void>;
  previewSound: (soundId: string, volume: number) => Promise<void>;
  stopSoundPreview: () => Promise<void>;
  importCustomSound: () => Promise<void>;
  deleteCustomSound: (soundId: string) => Promise<void>;
  resetToDefaults: () => Promise<void>;
  toggleFloatingWindow: (visible?: boolean) => Promise<void>;
  setFloatingAlwaysOnTop: (alwaysOnTop: boolean) => Promise<void>;
  setFloatingSize: (size: "compact" | "standard") => Promise<void>;
  showMainWindow: () => Promise<void>;
}

function getErrorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  if (typeof err === "string") return err;
  return "An unexpected error occurred";
}

function isSameTimerSnapshot(prev: TimerSnapshot | null, next: TimerSnapshot): boolean {
  if (!prev) return false;
  return (
    prev.status === next.status &&
    prev.remainingMs === next.remainingMs &&
    prev.alarmRemainingMs === next.alarmRemainingMs &&
    prev.activeProfileId === next.activeProfileId &&
    prev.activeProfileName === next.activeProfileName &&
    prev.intervalDurationMs === next.intervalDurationMs &&
    prev.repeatEnabled === next.repeatEnabled &&
    prev.soundId === next.soundId &&
    prev.soundMuted === next.soundMuted &&
    prev.volume === next.volume &&
    prev.cycleCount === next.cycleCount &&
    prev.missedIntervalsCount === next.missedIntervalsCount &&
    prev.nextReminderEpochMs === next.nextReminderEpochMs
  );
}

export const useIntervalStore = create<IntervalStoreState>((set, get) => ({
  route: "timer",
  initialized: false,
  loading: false,
  error: null,
  timer: null,
  appData: null,
  metadata: null,
  missedNotice: null,
  pendingSwitch: null,
  floatingVisible: false,

  setRoute: (route) => set({ route }),
  clearError: () => set({ error: null }),
  clearPendingSwitch: () => set({ pendingSwitch: null }),

  dismissMissedNotice: async () => {
    try {
      const timer = await getIpcClient().acknowledgeMissed();
      set({ missedNotice: null, timer });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  initialize: async () => {
    const client = getIpcClient();
    const hasMock = typeof window !== "undefined" && !!window.__INTERVAL_IPC_MOCK__;
    if (!isTauriRuntime() && !hasMock) {
      set({
        initialized: true,
        error:
          "Desktop backend not detected. Launch Timey as a Tauri desktop application.",
      });
      return () => {};
    }

    set({ loading: true, error: null });
    try {
      const [timer, appData, metadata] = await Promise.all([
        client.getTimerState(),
        client.getAppData(),
        client.getAppMetadata(),
      ]);

      set({
        timer,
        appData,
        metadata,
        floatingVisible: appData.settings.floatingEnabled,
        initialized: true,
        loading: false,
      });

      const unlistenTimer = await client.onTimerState((snapshot) => {
        if (!isSameTimerSnapshot(get().timer, snapshot)) {
          set({ timer: snapshot });
        }
      });
      const unlistenData = await client.onAppDataUpdated((updated) => {
        set({
          appData: updated,
          floatingVisible: updated.settings.floatingEnabled,
        });
      });
      const unlistenMissed = await client.onMissedInterval((notice) => {
        set({ missedNotice: notice });
      });

      return () => {
        unlistenTimer();
        unlistenData();
        unlistenMissed();
      };
    } catch (err) {
      set({
        initialized: true,
        loading: false,
        error: getErrorMessage(err),
      });
      return () => {};
    }
  },

  syncTimerState: async () => {
    const client = getIpcClient();
    const hasMock = typeof window !== "undefined" && !!window.__INTERVAL_IPC_MOCK__;
    if (!isTauriRuntime() && !hasMock) {
      return;
    }
    try {
      const snapshot = await client.getTimerState();
      if (!isSameTimerSnapshot(get().timer, snapshot)) {
        set({ timer: snapshot });
      }
    } catch {
      // Non-fatal background resync; active commands surface errors explicitly.
    }
  },

  startTimer: async () => {
    try {
      const timer = await getIpcClient().timerStart();
      set({ timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  pauseTimer: async () => {
    try {
      const timer = await getIpcClient().timerPause();
      set({ timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  resumeTimer: async () => {
    try {
      const timer = await getIpcClient().timerResume();
      set({ timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  restartTimer: async () => {
    try {
      const timer = await getIpcClient().timerRestart();
      set({ timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  stopTimer: async () => {
    try {
      const timer = await getIpcClient().timerStop();
      set({ timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  skipTimer: async () => {
    try {
      const timer = await getIpcClient().timerSkip();
      set({ timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  resetTimer: async () => {
    try {
      const timer = await getIpcClient().timerReset();
      set({ timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  dismissAlarm: async () => {
    try {
      const timer = await getIpcClient().dismissAlarm();
      set({ timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  updateSettings: async (partial) => {
    const current = get().appData;
    if (!current) return;
    try {
      const nextSettings: AppSettings = { ...current.settings, ...partial };
      const appData = await getIpcClient().updateSettings(nextSettings);
      set({
        appData,
        floatingVisible: appData.settings.floatingEnabled,
        error: null,
      });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  upsertProfile: async (profile) => {
    try {
      const appData = await getIpcClient().upsertProfile(profile);
      const timer = await getIpcClient().getTimerState();
      set({ appData, timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  deleteProfile: async (profileId) => {
    try {
      const appData = await getIpcClient().deleteProfile(profileId);
      const timer = await getIpcClient().getTimerState();
      set({ appData, timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  requestSwitchProfile: async (profileId, force = false) => {
    try {
      const res = await getIpcClient().switchProfile(profileId, force);
      if (res.requiresConfirmation) {
        const target = res.appData.profiles.find((p) => p.id === profileId);
        set({
          pendingSwitch: {
            kind: "profile",
            profileId,
            profileName: target?.name ?? profileId,
          },
        });
        return;
      }
      set({
        appData: res.appData,
        timer: res.timer,
        pendingSwitch: null,
        error: null,
      });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  requestQuickDuration: async (intervalSeconds, force = false) => {
    try {
      const res = await getIpcClient().applyQuickDuration(intervalSeconds);
      if (res.requiresConfirmation && !force) {
        set({
          pendingSwitch: {
            kind: "duration",
            intervalSeconds,
          },
        });
        return;
      }
      if (force && res.requiresConfirmation) {
        await getIpcClient().timerReset();
        const forced = await getIpcClient().applyQuickDuration(intervalSeconds);
        set({
          appData: forced.appData,
          timer: forced.timer,
          pendingSwitch: null,
          error: null,
        });
        return;
      }
      set({
        appData: res.appData,
        timer: res.timer,
        pendingSwitch: null,
        error: null,
      });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  confirmPendingSwitch: async () => {
    const pending = get().pendingSwitch;
    if (!pending) return;
    if (pending.kind === "profile" && pending.profileId) {
      await get().requestSwitchProfile(pending.profileId, true);
    } else if (pending.kind === "duration" && pending.intervalSeconds !== undefined) {
      await get().requestQuickDuration(pending.intervalSeconds, true);
    }
  },

  toggleSoundMuted: async () => {
    try {
      const appData = await getIpcClient().toggleSoundMuted();
      const timer = await getIpcClient().getTimerState();
      set({ appData, timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  previewSound: async (soundId, volume) => {
    try {
      await getIpcClient().previewSound(soundId, volume);
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  stopSoundPreview: async () => {
    try {
      await getIpcClient().stopSoundPreview();
    } catch {
      // ignore preview stop noise
    }
  },

  importCustomSound: async () => {
    try {
      const sound = await getIpcClient().pickAndImportSound();
      if (!sound) return;
      const appData = await getIpcClient().getAppData();
      set({ appData, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  deleteCustomSound: async (soundId) => {
    try {
      const appData = await getIpcClient().deleteCustomSound(soundId);
      const timer = await getIpcClient().getTimerState();
      set({ appData, timer, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  resetToDefaults: async () => {
    try {
      const appData = await getIpcClient().resetToDefaults();
      const timer = await getIpcClient().getTimerState();
      set({ appData, timer, pendingSwitch: null, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  toggleFloatingWindow: async (visible) => {
    try {
      const nowVisible = await getIpcClient().toggleFloatingWindow(visible);
      const appData = await getIpcClient().getAppData();
      set({ floatingVisible: nowVisible, appData, error: null });
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },

  setFloatingAlwaysOnTop: async (alwaysOnTop) => {
    await get().updateSettings({ floatingAlwaysOnTop: alwaysOnTop });
  },

  setFloatingSize: async (size) => {
    await get().updateSettings({ floatingSize: size });
  },

  showMainWindow: async () => {
    try {
      await getIpcClient().showMainWindow();
    } catch (err) {
      set({ error: getErrorMessage(err) });
    }
  },
}));
