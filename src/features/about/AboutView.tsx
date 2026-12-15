import { ShieldCheck, Timer } from "lucide-react";
import { Card } from "../../components/ui/Card";
import { useIntervalStore } from "../../stores/intervalStore";

export function AboutView() {
  const metadata = useIntervalStore((s) => s.metadata);

  return (
    <div className="space-y-4">
      <Card className="flex items-start gap-3.5">
        <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-[var(--radius-md)] bg-[var(--accent-soft)] text-[var(--accent)]">
          <Timer className="h-5 w-5" aria-hidden="true" />
        </div>
        <div>
          <h1 className="text-base font-semibold text-[var(--text-primary)]">Timey</h1>
          <p className="tabular-nums text-xs text-[var(--text-secondary)]">
            Version {metadata?.version ?? "1.0.0"} · {metadata?.license ?? "MIT License"}
          </p>
          <p className="mt-2 text-xs leading-relaxed text-[var(--text-secondary)]">
            A calm, offline-first desktop utility for recurring focus intervals, movement
            breaks, hydration reminders, and eye rest.
          </p>
        </div>
      </Card>

      <Card className="space-y-2.5">
        <div className="flex items-center gap-2 text-xs font-semibold text-[var(--text-primary)]">
          <ShieldCheck className="h-4 w-4 text-[var(--accent)]" aria-hidden="true" />
          Privacy & Offline Guarantee
        </div>
        <p className="text-xs leading-relaxed text-[var(--text-secondary)]">
          Timey runs 100% locally on your computer with zero accounts, zero cloud sync,
          zero telemetry, and zero remote audio or network dependencies.
        </p>
        <div className="border-t border-[var(--border-subtle)] pt-2 text-xs text-[var(--text-muted)]">
          <p>
            Repository:{" "}
            <span className="font-mono text-[var(--text-secondary)]">
              {metadata?.repositoryUrl ?? "https://github.com/thevarunnayak/timey"}
            </span>
          </p>
          <p className="mt-1">
            OS behavior note: Timers do not fire while the computer is asleep or after
            forced process termination; configured sleep/wake policies reconcile missed
            intervals upon wake or restart.
          </p>
        </div>
      </Card>
    </div>
  );
}
