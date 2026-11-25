import { useI18n } from "../lib/i18n";
import { cn } from "../lib/cn";
import { CheckIcon } from "./Icons";

export type JourneyStage = "idea" | "discovery" | "tech" | "blueprint" | "studio";

const STAGE_STEPS: { key: JourneyStage; stepNumber: number }[] = [
  { key: "idea", stepNumber: 1 },
  { key: "discovery", stepNumber: 2 },
  { key: "tech", stepNumber: 3 },
  { key: "blueprint", stepNumber: 4 },
  { key: "studio", stepNumber: 5 },
];

/** 5-stage clickable workflow indicator: Idea → Discovery → Tech Stack → Blueprint → PRD Studio */
export function JourneySteps({
  active,
  maxReachedStep = 2,
  onSelectStep,
  className,
}: {
  active: JourneyStage;
  maxReachedStep?: number;
  onSelectStep?: (step: number) => void;
  className?: string;
}) {
  const { t } = useI18n();
  const labels: Record<JourneyStage, string> = {
    idea: t.nav.stepIdea,
    discovery: t.nav.stepDiscovery,
    tech: t.nav.stepTech,
    blueprint: t.nav.stepBlueprint,
    studio: t.nav.stepStudio,
  };

  const activeIndex = STAGE_STEPS.findIndex((s) => s.key === active);

  return (
    <ol className={cn("flex items-center", className)} aria-label={t.nav.stepsAria}>
      {STAGE_STEPS.map((stage, i) => {
        const state = i < activeIndex ? "done" : i === activeIndex ? "active" : "upcoming";
        const isDone = state === "done" || (stage.stepNumber < maxReachedStep && state !== "active");
        const clickable = Boolean(onSelectStep && stage.stepNumber >= 2 && stage.stepNumber <= maxReachedStep && state !== "active");

        const pill = (
          <div className="flex items-center gap-1.5">
            {isDone ? (
              <span className="flex size-4.5 shrink-0 items-center justify-center rounded-full bg-primary text-primary-foreground">
                <CheckIcon className="size-2.5" />
              </span>
            ) : (
              <span
                className={cn(
                  "size-2 shrink-0 rounded-full transition-colors",
                  state === "active" ? "bg-primary ring-3 ring-primary/20" : "bg-border",
                )}
              />
            )}
            <span
              className={cn(
                "text-xs font-medium whitespace-nowrap transition-colors",
                state === "active"
                  ? "font-semibold text-foreground"
                  : isDone
                    ? "text-foreground/85"
                    : "text-muted-foreground",
                clickable && "group-hover:text-primary",
              )}
            >
              {labels[stage.key]}
            </span>
          </div>
        );

        return (
          <li key={stage.key} className="flex items-center">
            {clickable ? (
              <button
                type="button"
                onClick={() => onSelectStep?.(stage.stepNumber)}
                className="group cursor-pointer rounded-md px-1 py-0.5 transition-colors hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50"
              >
                {pill}
              </button>
            ) : (
              <div className="px-0.5 py-0.5">{pill}</div>
            )}
            {i < STAGE_STEPS.length - 1 && (
              <span className={cn("mx-1.5 h-px w-4 shrink-0 lg:mx-2 lg:w-7", i < activeIndex ? "bg-primary" : "bg-border")} />
            )}
          </li>
        );
      })}
    </ol>
  );
}
