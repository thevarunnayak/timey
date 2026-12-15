import { useState } from "react";
import { MAX_INTERVAL_SECONDS, MIN_INTERVAL_SECONDS } from "../../services/validation";
import { Button } from "./Button";

export type DurationUnit = "sec" | "min";

interface CustomDurationInputProps {
  initialSeconds: number;
  onApply: (seconds: number) => void;
  applyLabel?: string;
  autoApply?: boolean;
  inputId?: string;
}

function deriveInitial(seconds: number): { amount: number; unit: DurationUnit } {
  if (seconds > 0 && seconds % 60 === 0) {
    return { amount: Math.round(seconds / 60), unit: "min" };
  }
  return { amount: Math.max(MIN_INTERVAL_SECONDS, seconds), unit: "sec" };
}

export function CustomDurationInput({
  initialSeconds,
  onApply,
  applyLabel = "Set",
  autoApply = false,
  inputId = "custom-interval-amount",
}: CustomDurationInputProps) {
  const initial = deriveInitial(initialSeconds);
  const [amountStr, setAmountStr] = useState(String(initial.amount));
  const [unit, setUnit] = useState<DurationUnit>(initial.unit);
  const [error, setError] = useState<string | null>(null);

  const parseToSeconds = (rawAmount: string, nextUnit: DurationUnit): number | null => {
    const num = Number(rawAmount);
    if (!Number.isFinite(num) || !Number.isInteger(num) || num <= 0) {
      setError("Enter a whole positive number");
      return null;
    }
    const totalSeconds = nextUnit === "min" ? num * 60 : num;
    if (totalSeconds < MIN_INTERVAL_SECONDS) {
      setError(`Minimum interval is ${MIN_INTERVAL_SECONDS} seconds`);
      return null;
    }
    if (totalSeconds > MAX_INTERVAL_SECONDS) {
      setError("Maximum interval is 24 hours");
      return null;
    }
    setError(null);
    return totalSeconds;
  };

  const handleCommit = () => {
    const seconds = parseToSeconds(amountStr, unit);
    if (seconds !== null) {
      onApply(seconds);
    }
  };

  return (
    <div className="space-y-1">
      <div className="flex items-center gap-1.5">
        <label htmlFor={inputId} className="sr-only">
          Custom interval duration
        </label>
        <input
          id={inputId}
          type="number"
          min={unit === "sec" ? MIN_INTERVAL_SECONDS : 1}
          max={unit === "sec" ? MAX_INTERVAL_SECONDS : 1440}
          value={amountStr}
          onChange={(e) => {
            const next = e.target.value;
            setAmountStr(next);
            if (autoApply) {
              const secs = parseToSeconds(next, unit);
              if (secs !== null) onApply(secs);
            } else {
              setError(null);
            }
          }}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !autoApply) {
              e.preventDefault();
              handleCommit();
            }
          }}
          className="tabular-nums h-8 w-20 rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2.5 text-xs text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
        />

        <label htmlFor={`${inputId}-unit`} className="sr-only">
          Duration unit
        </label>
        <select
          id={`${inputId}-unit`}
          aria-label="Duration unit"
          value={unit}
          onChange={(e) => {
            const nextUnit = e.target.value as DurationUnit;
            setUnit(nextUnit);
            if (autoApply) {
              const secs = parseToSeconds(amountStr, nextUnit);
              if (secs !== null) onApply(secs);
            } else {
              setError(null);
            }
          }}
          className="h-8 rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2 text-xs text-[var(--text-primary)] focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
        >
          <option value="min">min</option>
          <option value="sec">sec</option>
        </select>

        {!autoApply && (
          <Button variant="primary" size="sm" onClick={handleCommit}>
            {applyLabel}
          </Button>
        )}
      </div>
      {error ? <p className="text-[11px] text-[var(--status-alarm)]">{error}</p> : null}
    </div>
  );
}
