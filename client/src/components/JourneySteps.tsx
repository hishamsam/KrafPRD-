import { useI18n } from "../lib/i18n";
import { cn } from "../lib/cn";
import { CheckIcon } from "./Icons";

/** Journey indicator: Idea → PRD → Tasks */
export function JourneySteps({
  active,
  className,
  done = [],
}: {
  active: "struktur" | "rencana" | "fitur";
  className?: string;
  done?: string[];
}) {
  const { t } = useI18n();
  const steps = [
    { key: "struktur", label: t.nav.stepIdea },
    { key: "rencana", label: t.nav.stepPrd },
    { key: "fitur", label: t.nav.stepTasks },
  ] as const;

  const activeIndex = steps.findIndex((s) => s.key === active);
  return (
    <ol className={cn("flex items-center", className)} aria-label={t.nav.stepsAria}>
      {steps.map((step, i) => {
        const state = i < activeIndex ? "done" : i === activeIndex ? "active" : "upcoming";
        const isDone = state === "done" || done.includes(step.key);
        return (
          <li key={step.key} className="flex items-center">
            <div className="flex items-center gap-1.5">
              {isDone ? (
                <span className="flex size-5 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground">
                  <CheckIcon className="size-3" />
                </span>
              ) : (
                <span
                  className={cn(
                    "size-2 shrink-0 rounded-full transition-colors",
                    state === "active" ? "bg-primary" : "bg-border",
                  )}
                />
              )}
              <span
                className={cn(
                  "text-xs font-medium transition-colors",
                  state === "active" ? "text-foreground" : state === "done" ? "text-foreground" : "text-muted-foreground",
                )}
              >
                {step.label}
              </span>
            </div>
            {i < steps.length - 1 && (
              <span className={cn("mx-2.5 h-px w-8 shrink-0 sm:w-12", i < activeIndex ? "bg-primary" : "bg-border")} />
            )}
          </li>
        );
      })}
    </ol>
  );
}
