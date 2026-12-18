import { z } from "zod";
import { hmsToTotalSeconds } from "./formatTime";

export const MIN_INTERVAL_SECONDS = 5;
export const MAX_INTERVAL_SECONDS = 24 * 60 * 60; // 24 hours
export const MIN_ALARM_SECONDS = 1;
export const MAX_ALARM_SECONDS = 300; // 5 minutes

export const profileFormSchema = z
  .object({
    name: z
      .string()
      .trim()
      .min(1, "Profile name is required")
      .max(40, "Profile name must be 40 characters or fewer"),
    description: z
      .string()
      .trim()
      .max(120, "Description must be 120 characters or fewer"),
    hours: z.number().int().min(0, "Hours cannot be negative").max(23, "Max 23 hours"),
    minutes: z
      .number()
      .int()
      .min(0, "Minutes cannot be negative")
      .max(59, "Max 59 minutes"),
    seconds: z
      .number()
      .int()
      .min(0, "Seconds cannot be negative")
      .max(59, "Max 59 seconds"),
    alarmDurationSecs: z
      .number()
      .int()
      .min(MIN_ALARM_SECONDS, `Alarm duration must be at least ${MIN_ALARM_SECONDS}s`)
      .max(MAX_ALARM_SECONDS, `Alarm duration cannot exceed ${MAX_ALARM_SECONDS}s`),
    soundId: z.string().min(1, "Select an alarm sound"),
    volume: z.number().int().min(0).max(100),
    repeatEnabled: z.boolean(),
    notificationsEnabled: z.boolean(),
  })
  .refine(
    (data) => {
      const total = hmsToTotalSeconds(data.hours, data.minutes, data.seconds);
      return total >= MIN_INTERVAL_SECONDS && total <= MAX_INTERVAL_SECONDS;
    },
    {
      message: `Interval must be at least ${MIN_INTERVAL_SECONDS} seconds`,
      path: ["minutes"],
    },
  );

export type ProfileFormValues = z.infer<typeof profileFormSchema>;

export const quickDurationSchema = z
  .object({
    hours: z.number().int().min(0).max(23),
    minutes: z.number().int().min(0).max(59),
    seconds: z.number().int().min(0).max(59),
  })
  .refine(
    (data) => {
      const total = hmsToTotalSeconds(data.hours, data.minutes, data.seconds);
      return total >= MIN_INTERVAL_SECONDS && total <= MAX_INTERVAL_SECONDS;
    },
    {
      message: `Interval duration must be between ${MIN_INTERVAL_SECONDS}s and 24h`,
      path: ["minutes"],
    },
  );

export const MIN_SCHEDULE_INTERVAL_MINUTES = 1;
export const MAX_SCHEDULE_INTERVAL_MINUTES = 720;

export const dailyScheduleSchema = z
  .object({
    enabled: z.boolean(),
    startMinutesLocal: z
      .number()
      .int()
      .min(0)
      .max(24 * 60 - 1),
    endMinutesLocal: z
      .number()
      .int()
      .min(1)
      .max(24 * 60 - 1),
    intervalMinutes: z
      .number()
      .int()
      .min(
        MIN_SCHEDULE_INTERVAL_MINUTES,
        `Reminder interval must be at least ${MIN_SCHEDULE_INTERVAL_MINUTES} minute`,
      )
      .max(
        MAX_SCHEDULE_INTERVAL_MINUTES,
        `Reminder interval cannot exceed ${MAX_SCHEDULE_INTERVAL_MINUTES} minutes`,
      ),
    daysOfWeek: z
      .array(z.enum(["mon", "tue", "wed", "thu", "fri", "sat", "sun"]))
      .min(1, "Select at least one day of the week"),
    skippedDate: z.string().nullable(),
    paused: z.boolean(),
  })
  .refine((data) => data.endMinutesLocal > data.startMinutesLocal, {
    message: "End time must be later than start time",
    path: ["endMinutesLocal"],
  });
