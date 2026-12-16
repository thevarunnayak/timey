import { Info, Layers, Settings, Timer, X } from "lucide-react";
import { useEffect } from "react";
import { ConfirmModal } from "../components/ui/ConfirmModal";
import { AboutView } from "../features/about/AboutView";
import { FloatingTimerView } from "../features/floating-window/FloatingTimerView";
import { OnboardingView } from "../features/onboarding/OnboardingView";
import { ProfilesView } from "../features/profiles/ProfilesView";
import { SettingsView } from "../features/settings/SettingsView";
import { MainTimerView } from "../features/timer/MainTimerView";
import { useThemeSync } from "../hooks/useThemeSync";
import { formatCompactDurationSecs } from "../services/formatTime";
import { type AppRoute, useIntervalStore } from "../stores/intervalStore";

const NAV_ITEMS: ReadonlyArray<{
  id: AppRoute;
  label: string;
  icon: typeof Timer;
}> = [
  { id: "timer", label: "Timer", icon: Timer },
  { id: "profiles", label: "Profiles", icon: Layers },
  { id: "settings", label: "Settings", icon: Settings },
  { id: "about", label: "About", icon: Info },
];

export function AppShell() {
  const isFloating =
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("window") === "floating";

  const initialize = useIntervalStore((s) => s.initialize);
  const initialized = useIntervalStore((s) => s.initialized);
  const error = useIntervalStore((s) => s.error);
  const clearError = useIntervalStore((s) => s.clearError);
  const route = useIntervalStore((s) => s.route);
  const setRoute = useIntervalStore((s) => s.setRoute);
  const appData = useIntervalStore((s) => s.appData);
  const syncTimerState = useIntervalStore((s) => s.syncTimerState);
  const pendingSwitch = useIntervalStore((s) => s.pendingSwitch);
  const clearPendingSwitch = useIntervalStore((s) => s.clearPendingSwitch);
  const confirmPendingSwitch = useIntervalStore((s) => s.confirmPendingSwitch);

  useThemeSync(appData?.settings.theme, appData?.settings.accentColor);

  useEffect(() => {
    let cleanup: (() => void) | undefined;
    let disposed = false;

    void initialize().then((unlisten) => {
      if (disposed) {
        unlisten();
      } else {
        cleanup = unlisten;
      }
    });

    return () => {
      disposed = true;
      cleanup?.();
    };
  }, [initialize]);

  // Refresh authoritative backend snapshot whenever a hidden/unfocused window becomes visible
  useEffect(() => {
    const handleVisibilityOrFocus = () => {
      if (document.visibilityState === "visible") {
        void syncTimerState();
      }
    };
    window.addEventListener("focus", handleVisibilityOrFocus);
    document.addEventListener("visibilitychange", handleVisibilityOrFocus);
    return () => {
      window.removeEventListener("focus", handleVisibilityOrFocus);
      document.removeEventListener("visibilitychange", handleVisibilityOrFocus);
    };
  }, [syncTimerState]);

  // Local keyboard shortcuts on main timer view (registered once without re-attaching per tick)
  useEffect(() => {
    if (isFloating) return;
    const onKeyDown = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const tag = target?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") {
        return;
      }
      const {
        route: currentRoute,
        timer: currentTimer,
        appData: currentAppData,
        pauseTimer,
        resumeTimer,
        startTimer,
        restartTimer,
        skipTimer,
      } = useIntervalStore.getState();
      if (
        currentRoute !== "timer" ||
        !currentTimer ||
        !currentAppData?.settings.onboardingCompleted
      ) {
        return;
      }
      if (e.code === "Space") {
        e.preventDefault();
        if (currentTimer.status === "running") {
          void pauseTimer();
        } else if (currentTimer.status === "paused") {
          void resumeTimer();
        } else if (currentTimer.status === "idle" || currentTimer.status === "stopped") {
          void startTimer();
        }
      } else if (
        (e.key === "r" || e.key === "R") &&
        !e.metaKey &&
        !e.ctrlKey &&
        !e.altKey
      ) {
        void restartTimer();
      } else if (
        (e.key === "s" || e.key === "S") &&
        !e.metaKey &&
        !e.ctrlKey &&
        !e.altKey &&
        currentTimer.status !== "idle" &&
        currentTimer.status !== "stopped"
      ) {
        void skipTimer();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [isFloating]);

  if (isFloating) {
    return <FloatingTimerView />;
  }

  if (!initialized) {
    return (
      <main className="flex h-full items-center justify-center p-6 text-xs text-[var(--text-secondary)]">
        Starting Timey...
      </main>
    );
  }

  if (!appData && error) {
    return (
      <main className="flex h-full flex-col items-center justify-center p-6 text-center">
        <h1 className="text-base font-semibold text-[var(--text-primary)]">Timey</h1>
        <p className="mt-2 max-w-sm text-xs leading-relaxed text-[var(--text-secondary)]">
          {error}
        </p>
      </main>
    );
  }

  if (appData && !appData.settings.onboardingCompleted) {
    return <OnboardingView />;
  }

  const compact = appData?.settings.compactMode ?? false;

  const switchDescription =
    pendingSwitch?.kind === "profile"
      ? `A timer is currently active. Switching to "${pendingSwitch.profileName}" will stop the current cycle and reset the countdown.`
      : pendingSwitch?.intervalSeconds !== undefined
        ? `A timer is currently active. Applying ${formatCompactDurationSecs(
            pendingSwitch.intervalSeconds,
          )} will reset the current countdown.`
        : "";

  return (
    <div
      className={`flex h-full flex-col bg-[var(--bg-canvas)] ${
        compact ? "p-3.5" : "p-5"
      }`}
    >
      {/* Top navigation pill bar */}
      <header className="mb-4 flex items-center justify-between gap-2">
        <nav
          aria-label="Primary navigation"
          className="flex w-full items-center justify-between rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1 shadow-[var(--shadow-sm)]"
        >
          {NAV_ITEMS.map((item) => {
            const Icon = item.icon;
            const active = route === item.id;
            return (
              <button
                key={item.id}
                type="button"
                aria-current={active ? "page" : undefined}
                onClick={() => setRoute(item.id)}
                className={`flex flex-1 items-center justify-center gap-1.5 rounded-[var(--radius-sm)] py-1.5 text-xs font-medium transition-colors focus-visible:outline-2 focus-visible:outline-[var(--accent)] ${
                  active
                    ? "bg-[var(--bg-elevated)] text-[var(--text-primary)] shadow-2xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                <Icon className="h-3.5 w-3.5" aria-hidden="true" />
                <span>{item.label}</span>
              </button>
            );
          })}
        </nav>
      </header>

      {/* Error banner */}
      {error && (
        <div
          role="alert"
          className="mb-3 flex items-center justify-between gap-2 rounded-[var(--radius-md)] border border-[var(--status-alarm)]/40 bg-[var(--status-alarm)]/10 px-3 py-2 text-xs text-[var(--text-primary)]"
        >
          <span className="truncate">{error}</span>
          <button
            type="button"
            onClick={clearError}
            aria-label="Dismiss error"
            className="rounded p-0.5 text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {/* Active view */}
      <main className="min-h-0 flex-1 overflow-y-auto">
        {route === "timer" && <MainTimerView />}
        {route === "profiles" && <ProfilesView />}
        {route === "settings" && <SettingsView />}
        {route === "about" && <AboutView />}
      </main>

      <ConfirmModal
        open={pendingSwitch !== null}
        title="Replace active timer?"
        description={switchDescription}
        confirmLabel="Switch & Reset"
        onCancel={clearPendingSwitch}
        onConfirm={() => void confirmPendingSwitch()}
      />
    </div>
  );
}
