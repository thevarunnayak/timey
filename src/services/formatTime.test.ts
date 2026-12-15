import { describe, expect, it } from "vitest";
import {
  formatCompactDurationSecs,
  formatDurationMs,
  hmsToTotalSeconds,
  splitSecondsToHms,
} from "./formatTime";
import { profileFormSchema } from "./validation";

describe("formatTime utilities", () => {
  it("formats milliseconds into MM:SS and HH:MM:SS", () => {
    expect(formatDurationMs(0)).toBe("00:00");
    expect(formatDurationMs(500)).toBe("00:01");
    expect(formatDurationMs(65_000)).toBe("01:05");
    expect(formatDurationMs(1_800_000)).toBe("30:00");
    expect(formatDurationMs(3_661_000)).toBe("01:01:01");
  });

  it("formats compact duration seconds", () => {
    expect(formatCompactDurationSecs(0)).toBe("0s");
    expect(formatCompactDurationSecs(45)).toBe("45s");
    expect(formatCompactDurationSecs(1800)).toBe("30m");
    expect(formatCompactDurationSecs(4500)).toBe("1h 15m");
  });

  it("splits and combines HMS accurately", () => {
    expect(splitSecondsToHms(3665)).toEqual({ hours: 1, minutes: 1, seconds: 5 });
    expect(hmsToTotalSeconds(1, 1, 5)).toBe(3665);
  });
});

describe("profileFormSchema validation", () => {
  const validBase = {
    name: "Pomodoro",
    description: "Focus session",
    hours: 0,
    minutes: 25,
    seconds: 0,
    alarmDurationSecs: 10,
    soundId: "gentle",
    volume: 70,
    repeatEnabled: true,
    notificationsEnabled: true,
  };

  it("accepts a valid profile", () => {
    expect(profileFormSchema.safeParse(validBase).success).toBe(true);
  });

  it("rejects zero-length intervals", () => {
    const res = profileFormSchema.safeParse({
      ...validBase,
      hours: 0,
      minutes: 0,
      seconds: 0,
    });
    expect(res.success).toBe(false);
  });

  it("rejects empty profile names", () => {
    const res = profileFormSchema.safeParse({ ...validBase, name: "   " });
    expect(res.success).toBe(false);
  });

  it("rejects out-of-range alarm durations", () => {
    const res = profileFormSchema.safeParse({ ...validBase, alarmDurationSecs: 0 });
    expect(res.success).toBe(false);
  });
});
