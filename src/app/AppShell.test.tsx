import { cleanup, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { AppShell } from "../app/AppShell";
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
});
