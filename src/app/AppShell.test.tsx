import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Profiler } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AppShell } from "../app/AppShell";
import { SettingsView } from "../features/settings/SettingsView";
import { useIntervalStore } from "../stores/intervalStore";
import { createMockIpcClient } from "../test/mockIpc";

describe("Interval AppShell integration", () => {
  beforeEach(() => {
    window.history.replaceState({}, "", "/");
    useIntervalStore.setState({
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
    });
  });

  afterEach(() => {
    cleanup();
    delete window.__INTERVAL_IPC_MOCK__;
  });

  it("guides first-run onboarding with Interval label and custom numeric input", async () => {
    const user = userEvent.setup();
    const { client } = createMockIpcClient({ onboardingCompleted: false });
    window.__INTERVAL_IPC_MOCK__ = client;

    render(<AppShell />);

    expect(await screen.findByText("Welcome to Timey")).toBeInTheDocument();
    expect(screen.getByText("Interval")).toBeInTheDocument();
    expect(screen.queryByText("Default Interval")).not.toBeInTheDocument();

    const customInput = screen.getByLabelText("Custom interval duration");
    await user.selectOptions(screen.getByLabelText("Duration unit"), "sec");
    await user.clear(customInput);
    await user.type(customInput, "30");
    await user.click(screen.getByRole("button", { name: /Open Timey/i }));

    expect(await screen.findByText("00:30")).toBeInTheDocument();
  });

  it("supports custom numeric interval input on the main timer screen", async () => {
    const user = userEvent.setup();
    const { client } = createMockIpcClient({ onboardingCompleted: true });
    window.__INTERVAL_IPC_MOCK__ = client;

    render(<AppShell />);
    await screen.findByText("30:00");

    await user.click(screen.getByRole("button", { name: "Custom" }));
    const input = screen.getByLabelText("Custom interval duration");
    await user.selectOptions(screen.getByLabelText("Duration unit"), "sec");
    await user.clear(input);
    await user.type(input, "45");
    await user.click(screen.getByRole("button", { name: "Set" }));

    expect(await screen.findByText("00:45")).toBeInTheDocument();
  });

  it("drives start, pause, resume, skip, and stop transitions cleanly", async () => {
    const user = userEvent.setup();
    const { client } = createMockIpcClient({ onboardingCompleted: true });
    window.__INTERVAL_IPC_MOCK__ = client;

    render(<AppShell />);
    expect(await screen.findByText("30:00")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Start" }));
    expect(await screen.findByText("Running")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Pause" }));
    expect(await screen.findByText("Paused")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Resume" }));
    expect(await screen.findByText("Running")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Skip/i }));
    expect(await screen.findByText(/Cycle #2/i)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Stop/i }));
    expect(await screen.findByText("Stopped")).toBeInTheDocument();
  });

  it("requires confirmation before switching profiles during an active timer", async () => {
    const user = userEvent.setup();
    const { client } = createMockIpcClient({ onboardingCompleted: true });
    window.__INTERVAL_IPC_MOCK__ = client;

    render(<AppShell />);
    await screen.findByText("30:00");

    await user.click(screen.getByRole("button", { name: "Start" }));
    await screen.findByText("Running");

    await user.selectOptions(screen.getByLabelText("Active profile"), "movement");
    expect(await screen.findByText("Replace active timer?")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Switch & Reset/i }));
    await waitFor(() => {
      expect(screen.getByText("45:00")).toBeInTheDocument();
    });
  });

  it("renders nonblocking alarm notice and allows immediate dismissal", async () => {
    const user = userEvent.setup();
    const { client } = createMockIpcClient({
      onboardingCompleted: true,
      initialStatus: "alarm",
    });
    window.__INTERVAL_IPC_MOCK__ = client;

    render(<AppShell />);
    expect(await screen.findByText("Deep Work complete")).toBeInTheDocument();

    const dismissButtons = screen.getAllByRole("button", { name: /Dismiss/i });
    await user.click(dismissButtons[0]!);
    expect(await screen.findByText("Running")).toBeInTheDocument();
  });

  it("creates a custom profile with Zod validation and updates theme in Settings", async () => {
    const user = userEvent.setup();
    const { client } = createMockIpcClient({ onboardingCompleted: true });
    window.__INTERVAL_IPC_MOCK__ = client;

    render(<AppShell />);
    await screen.findByText("30:00");

    // Navigate to Profiles
    await user.click(screen.getByRole("button", { name: /Profiles/i }));
    await user.click(screen.getByRole("button", { name: /New Profile/i }));

    await user.type(screen.getByLabelText("Name"), "Posture Check");
    await user.click(screen.getByRole("button", { name: "Save Profile" }));

    expect(await screen.findByText("Posture Check")).toBeInTheDocument();

    // Navigate to Settings -> Appearance and switch to Dark theme
    await user.click(screen.getByRole("button", { name: /Settings/i }));
    await user.click(screen.getByRole("tab", { name: "Appearance" }));
    await user.selectOptions(screen.getByLabelText("Theme"), "dark");

    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
  });

  it("renders synchronized floating mini timer view", async () => {
    const user = userEvent.setup();
    const { client } = createMockIpcClient({ onboardingCompleted: true });
    window.__INTERVAL_IPC_MOCK__ = client;
    window.history.replaceState({}, "", "/?window=floating");

    render(<AppShell />);
    expect(await screen.findByText("30:00")).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Start timer" }));
    expect(
      await screen.findByRole("button", { name: "Pause timer" }),
    ).toBeInTheDocument();
  });

  it("registers keydown listener once across timer ticks and handles shortcuts", async () => {
    const user = userEvent.setup();
    const { client } = createMockIpcClient({ onboardingCompleted: true });
    window.__INTERVAL_IPC_MOCK__ = client;

    const addSpy = vi.spyOn(window, "addEventListener");
    const removeSpy = vi.spyOn(window, "removeEventListener");

    try {
      render(<AppShell />);
      await screen.findByText("30:00");

      const initialKeydownAdds = addSpy.mock.calls.filter(
        ([event]) => event === "keydown",
      ).length;
      expect(initialKeydownAdds).toBe(1);

      // Start via Space shortcut
      await user.keyboard(" ");
      expect(await screen.findByText("Running")).toBeInTheDocument();

      // Simulate multiple countdown ticks updating timer state
      for (const remMs of [1_799_000, 1_798_000, 1_797_000]) {
        act(() => {
          const prev = useIntervalStore.getState().timer;
          if (prev) {
            useIntervalStore.setState({
              timer: { ...prev, remainingMs: remMs },
            });
          }
        });
      }

      expect(addSpy.mock.calls.filter(([event]) => event === "keydown").length).toBe(
        initialKeydownAdds,
      );
      expect(removeSpy.mock.calls.filter(([event]) => event === "keydown").length).toBe(
        0,
      );

      // Pause via Space shortcut still works
      await user.keyboard(" ");
      expect(await screen.findByText("Paused")).toBeInTheDocument();
    } finally {
      addSpy.mockRestore();
      removeSpy.mockRestore();
    }
  });

  it("resyncs fresh timer state on focus/visibility and deduplicates identical snapshots", async () => {
    const { client } = createMockIpcClient({ onboardingCompleted: true });
    let handlerRef:
      | ((
          snapshot: ReturnType<typeof useIntervalStore.getState>["timer"] & object,
        ) => void)
      | null = null;
    const origOnTimerState = client.onTimerState;
    client.onTimerState = async (handler) => {
      handlerRef = (snap) => handler(snap);
      return origOnTimerState(handler);
    };
    const getTimerStateSpy = vi.spyOn(client, "getTimerState");
    window.__INTERVAL_IPC_MOCK__ = client;

    try {
      render(<AppShell />);
      await screen.findByText("30:00");

      const baseSnap = useIntervalStore.getState().timer!;
      let storeNotifications = 0;
      const unsubscribe = useIntervalStore.subscribe(() => {
        storeNotifications += 1;
      });

      // Emit identical snapshot twice; second should not trigger state update
      act(() => {
        handlerRef?.({ ...baseSnap, remainingMs: 1_795_000 });
      });
      const countAfterFirst = storeNotifications;
      act(() => {
        handlerRef?.({ ...baseSnap, remainingMs: 1_795_000 });
      });
      expect(storeNotifications).toBe(countAfterFirst);
      unsubscribe();

      // Simulate stale state in a hidden window then showing/focusing it
      getTimerStateSpy.mockResolvedValueOnce({
        ...baseSnap,
        status: "running",
        remainingMs: 1_200_000,
      });
      act(() => {
        window.dispatchEvent(new Event("focus"));
      });

      expect(await screen.findByText("20:00")).toBeInTheDocument();
      expect(getTimerStateSpy).toHaveBeenCalledTimes(2);
    } finally {
      getTimerStateSpy.mockRestore();
    }
  });

  it("renders lightweight floating view without backdrop blur or animate-ping in alarm state", async () => {
    const { client } = createMockIpcClient({
      onboardingCompleted: true,
      initialStatus: "alarm",
    });
    window.__INTERVAL_IPC_MOCK__ = client;
    window.history.replaceState({}, "", "/?window=floating");

    const { container } = render(<AppShell />);
    expect(
      await screen.findByRole("button", { name: "Dismiss alarm" }),
    ).toBeInTheDocument();
    expect(container.querySelector(".backdrop-blur-md")).toBeNull();
    expect(container.querySelector(".animate-ping")).toBeNull();
  });

  it("does not re-render SettingsView during countdown timer updates", async () => {
    const { client } = createMockIpcClient({ onboardingCompleted: true });
    window.__INTERVAL_IPC_MOCK__ = client;

    const [appData, timer] = await Promise.all([
      client.getAppData(),
      client.getTimerState(),
    ]);
    useIntervalStore.setState({
      initialized: true,
      appData,
      timer,
    });

    const onRender = vi.fn();
    render(
      <Profiler id="settings-view" onRender={onRender}>
        <SettingsView />
      </Profiler>,
    );
    expect(await screen.findByRole("tab", { name: "General" })).toBeInTheDocument();
    const initialRenders = onRender.mock.calls.length;

    act(() => {
      const prev = useIntervalStore.getState().timer;
      if (prev) {
        useIntervalStore.setState({
          timer: { ...prev, status: "running", remainingMs: 1_794_000 },
        });
      }
    });
    act(() => {
      const prev = useIntervalStore.getState().timer;
      if (prev) {
        useIntervalStore.setState({
          timer: { ...prev, status: "running", remainingMs: 1_793_000 },
        });
      }
    });

    expect(onRender).toHaveBeenCalledTimes(initialRenders);
  });
});
