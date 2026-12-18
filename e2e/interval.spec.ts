import { expect, test } from "@playwright/test";

function injectMockScript(onboardingCompleted = true) {
  return `
    (() => {
      const profiles = [
        {
          id: "deep-work",
          name: "Deep Work",
          description: "Focused work block",
          isBuiltIn: true,
          intervalSeconds: 1800,
          alarmDurationSecs: 10,
          soundId: "gentle",
          volume: 70,
          repeatEnabled: true,
          notificationsEnabled: true
        },
        {
          id: "movement",
          name: "Movement",
          description: "Stand up and move",
          isBuiltIn: true,
          intervalSeconds: 2700,
          alarmDurationSecs: 10,
          soundId: "softBell",
          volume: 70,
          repeatEnabled: true,
          notificationsEnabled: true
        }
      ];
      let appData = {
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
          onboardingCompleted: ${onboardingCompleted},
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
            showHide: "CommandOrControl+Shift+I"
          }
        },
        profiles,
        dailySchedule: {
          enabled: false,
          startMinutesLocal: 600,
          endMinutesLocal: 900,
          intervalMinutes: 15,
          daysOfWeek: ["mon", "tue", "wed", "thu", "fri"],
          skippedDate: null,
          paused: false
        }
      };
      let timer = {
        status: "idle",
        activeProfileId: "deep-work",
        activeProfileName: "Deep Work",
        intervalDurationMs: 1800000,
        remainingMs: 1800000,
        elapsedMs: 0,
        progress: 0,
        alarmDurationSecs: 10,
        alarmRemainingMs: 0,
        repeatEnabled: true,
        soundId: "gentle",
        soundMuted: false,
        volume: 70,
        cycleCount: 0,
        nextReminderEpochMs: null,
        missedIntervalsCount: 0,
        sessionSource: "manual"
      };
      const tListeners = new Set();
      const dListeners = new Set();
      const emitTimer = () => tListeners.forEach((f) => f({ ...timer }));
      const emitData = () => dListeners.forEach((f) => f(structuredClone(appData)));

      window.__INTERVAL_IPC_MOCK__ = {
        getTimerState: async () => ({ ...timer }),
        timerStart: async () => { timer = { ...timer, status: "running" }; emitTimer(); return { ...timer }; },
        timerPause: async () => { timer = { ...timer, status: "paused" }; emitTimer(); return { ...timer }; },
        timerResume: async () => { timer = { ...timer, status: "running" }; emitTimer(); return { ...timer }; },
        timerRestart: async () => { timer = { ...timer, status: "running", remainingMs: timer.intervalDurationMs }; emitTimer(); return { ...timer }; },
        timerStop: async () => { timer = { ...timer, status: "stopped", remainingMs: timer.intervalDurationMs }; emitTimer(); return { ...timer }; },
        timerSkip: async () => { timer = { ...timer, status: "running", cycleCount: timer.cycleCount + 1 }; emitTimer(); return { ...timer }; },
        timerReset: async () => { timer = { ...timer, status: "idle", cycleCount: 0, remainingMs: timer.intervalDurationMs }; emitTimer(); return { ...timer }; },
        dismissAlarm: async () => { timer = { ...timer, status: "running" }; emitTimer(); return { ...timer }; },
        acknowledgeMissed: async () => { timer = { ...timer, missedIntervalsCount: 0 }; emitTimer(); return { ...timer }; },
        getAppData: async () => structuredClone(appData),
        getAppMetadata: async () => ({ version: "1.0.0", license: "MIT", repositoryUrl: "https://github.com/thevarunnayak/timey", platform: "macos" }),
        updateSettings: async (settings) => { appData = { ...appData, settings }; emitData(); return structuredClone(appData); },
        upsertProfile: async (profile) => {
          const idx = appData.profiles.findIndex((p) => p.id === profile.id);
          if (idx >= 0) appData.profiles[idx] = profile; else appData.profiles.push(profile);
          if (appData.activeProfileId === profile.id) {
            timer = { ...timer, intervalDurationMs: profile.intervalSeconds * 1000, remainingMs: profile.intervalSeconds * 1000 };
            emitTimer();
          }
          emitData();
          return structuredClone(appData);
        },
        deleteProfile: async (id) => { appData.profiles = appData.profiles.filter((p) => p.id !== id); emitData(); return structuredClone(appData); },
        switchProfile: async (id, force) => {
          if (timer.status === "running" && !force) return { switched: false, requiresConfirmation: true, appData: structuredClone(appData), timer: { ...timer } };
          appData.activeProfileId = id;
          const p = appData.profiles.find((x) => x.id === id);
          timer = { ...timer, status: "idle", activeProfileId: p.id, activeProfileName: p.name, intervalDurationMs: p.intervalSeconds * 1000, remainingMs: p.intervalSeconds * 1000 };
          emitTimer(); emitData();
          return { switched: true, requiresConfirmation: false, appData: structuredClone(appData), timer: { ...timer } };
        },
        applyQuickDuration: async (secs, force) => {
          if (timer.status === "running" && !force) {
            return { switched: false, requiresConfirmation: true, appData: structuredClone(appData), timer: { ...timer } };
          }
          const p = appData.profiles.find((x) => x.id === appData.activeProfileId);
          p.intervalSeconds = secs;
          timer = { ...timer, sessionSource: "manual", status: force ? "running" : "idle", intervalDurationMs: secs * 1000, remainingMs: secs * 1000 };
          emitTimer(); emitData();
          return { switched: true, requiresConfirmation: false, appData: structuredClone(appData), timer: { ...timer } };
        },
        previewSound: async () => {},
        stopSoundPreview: async () => {},
        toggleSoundMuted: async () => { timer = { ...timer, soundMuted: !timer.soundMuted }; emitTimer(); return structuredClone(appData); },
        pickAndImportSound: async () => null,
        deleteCustomSound: async () => structuredClone(appData),
        resetToDefaults: async () => structuredClone(appData),
        toggleFloatingWindow: async (v) => { appData.settings.floatingEnabled = v ?? !appData.settings.floatingEnabled; emitData(); return appData.settings.floatingEnabled; },
        setFloatingAlwaysOnTop: async () => {},
        setFloatingSize: async () => {},
        showMainWindow: async () => {},
        quitApp: async () => {},
        getScheduleState: async () => ({
          schedule: structuredClone(appData.dailySchedule),
          runtime: {
            status: "disabled",
            sessionSource: "manual",
            manualPrecedence: false,
            localDate: "2026-12-16",
            windowStartEpochMs: null,
            windowEndEpochMs: null,
            nextReminderEpochMs: null,
            nextActivationEpochMs: null,
            paused: false,
            skippedToday: false
          }
        }),
        updateDailySchedule: async (schedule) => ({ schedule, runtime: { status: "disabled", sessionSource: "manual", manualPrecedence: false, localDate: "2026-12-16", windowStartEpochMs: null, windowEndEpochMs: null, nextReminderEpochMs: null, nextActivationEpochMs: null, paused: false, skippedToday: false } }),
        setDailyScheduleEnabled: async () => ({ schedule: appData.dailySchedule, runtime: { status: "disabled", sessionSource: "manual", manualPrecedence: false, localDate: "2026-12-16", windowStartEpochMs: null, windowEndEpochMs: null, nextReminderEpochMs: null, nextActivationEpochMs: null, paused: false, skippedToday: false } }),
        setDailySchedulePaused: async () => ({ schedule: appData.dailySchedule, runtime: { status: "disabled", sessionSource: "manual", manualPrecedence: false, localDate: "2026-12-16", windowStartEpochMs: null, windowEndEpochMs: null, nextReminderEpochMs: null, nextActivationEpochMs: null, paused: false, skippedToday: false } }),
        skipDailyScheduleToday: async () => ({ schedule: appData.dailySchedule, runtime: { status: "disabled", sessionSource: "manual", manualPrecedence: false, localDate: "2026-12-16", windowStartEpochMs: null, windowEndEpochMs: null, nextReminderEpochMs: null, nextActivationEpochMs: null, paused: false, skippedToday: false } }),
        onTimerState: async (fn) => { tListeners.add(fn); return () => tListeners.delete(fn); },
        onAppDataUpdated: async (fn) => { dListeners.add(fn); return () => dListeners.delete(fn); },
        onMissedInterval: async () => () => {},
        onScheduleState: async () => () => {}
      };
    })();
  `;
}

test("completes onboarding, runs timer controls, and toggles dark theme", async ({
  page,
}) => {
  await page.addInitScript(injectMockScript(false));
  await page.goto("/");

  await expect(page.getByText("Welcome to Timey")).toBeVisible();
  await expect(page.getByText("Interval", { exact: true })).toBeVisible();
  await page.getByLabel("Duration unit").selectOption("sec");
  await page.getByLabel("Custom interval duration").fill("30");
  await page.getByRole("button", { name: "Open Timey" }).click();

  await expect(page.getByText("00:30")).toBeVisible();
  await page.getByRole("button", { name: "Start", exact: true }).click();
  await expect(page.getByText("Running")).toBeVisible();

  await page.getByRole("button", { name: "Settings" }).click();
  await page.getByRole("tab", { name: "Appearance" }).click();
  await page.getByLabel("Theme").selectOption("dark");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
});

test("renders floating mini timer route", async ({ page }) => {
  await page.addInitScript(injectMockScript(true));
  await page.goto("/?window=floating");

  await expect(page.getByText("30:00")).toBeVisible();
  await page.getByRole("button", { name: "Start timer" }).click();
  await expect(page.getByRole("button", { name: "Pause timer" })).toBeVisible();
});
