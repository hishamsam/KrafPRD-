import { cn } from "../lib/cn";
import { useI18n } from "../lib/i18n";

export type FeatureViewMode = "tree" | "graph";

/** Segmented toggle between the editable Tree View and Blueprint Graph view. */
export function FeatureViewToggle({
  value,
  onChange,
}: {
  value: FeatureViewMode;
  onChange: (mode: FeatureViewMode) => void;
}) {
  const { t } = useI18n();

  return (
    <div
      className="inline-flex h-8 shrink-0 items-center rounded-lg border border-border bg-card p-0.5"
      role="group"
      aria-label={t.nav.stepBlueprint}
    >
      {(["tree", "graph"] as const).map((mode) => (
        <button
          key={mode}
          type="button"
          onClick={() => onChange(mode)}
          aria-pressed={value === mode}
          className={cn(
            "inline-flex h-6.5 shrink-0 cursor-pointer items-center whitespace-nowrap rounded-md px-2.5 text-xs font-medium transition-colors",
            value === mode ? "bg-accent text-foreground" : "text-muted-foreground hover:text-foreground",
          )}
        >
          {mode === "tree" ? t.roadmap.viewTree : t.roadmap.viewGraph}
        </button>
      ))}
    </div>
  );
}
