import { useCallback, useEffect, useRef, useState } from "react";
import { FeatureGraph } from "../../components/FeatureGraph";
import { FeatureTreeEditor } from "../../components/FeatureTreeEditor";
import { FeatureViewToggle, type FeatureViewMode } from "../../components/FeatureViewToggle";
import { ArrowLeftIcon, ArrowRightIcon, RefreshIcon } from "../../components/Icons";
import { JourneySteps } from "../../components/JourneySteps";
import { TopBar } from "../../components/TopBar";
import { Button, Spinner } from "../../components/ui";
import { api } from "../../lib/api";
import { useByom } from "../../lib/byom";
import { cn } from "../../lib/cn";
import { interpolate, useI18n } from "../../lib/i18n";
import { useToast } from "../../lib/toast";
import type { Feature, Roadmap, SubFeature } from "../../lib/types";
import { usePlan } from "../../state/plan-context";

/** Step 4 — generate, inspect, and edit the feature blueprint (Tree View + Blueprint Graph) before writing the PRD. */
export function RoadmapStep() {
  const { data, save, saveRoadmap, setStep, maxReachedStep, nextStep, prevStep, updateLocal } = usePlan();
  const { t } = useI18n();
  const { loaded: byomLoaded, isConfigured, setDrawerOpen } = useByom();
  const toast = useToast();
  const planId = data.plan.id;
  const roadmap = data.plan.roadmap;

  const [generating, setGenerating] = useState(!roadmap);
  const [error, setError] = useState<string | null>(null);
  const [leaving, setLeaving] = useState(false);
  const [view, setView] = useState<FeatureViewMode>("tree");
  const [saveState, setSaveState] = useState<"idle" | "saving" | "saved" | "error">("idle");
  const ranOnce = useRef(false);
  const saveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const generate = useCallback(async () => {
    if (!isConfigured) {
      setDrawerOpen(true);
      toast.info(t.home.byomMissing);
      setGenerating(false);
      return;
    }
    setGenerating(true);
    setError(null);
    try {
      const res = await api.startRoadmap(planId);
      if (res.status === "error") {
        setError(res.error || t.roadmap.generateError);
        setGenerating(false);
        return;
      }
      const next: Roadmap = {
        title: res.title ?? data.plan.title ?? "Spec",
        features: res.features,
        subFeatures: res.subFeatures,
      };
      updateLocal({ roadmap: next, title: next.title });
      setGenerating(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : t.roadmap.generateError);
      setGenerating(false);
    }
  }, [planId, isConfigured, setDrawerOpen, toast, t.home.byomMissing, updateLocal, data.plan.title, t.roadmap.generateError]);

  useEffect(() => {
    if (ranOnce.current || !byomLoaded) return;
    ranOnce.current = true;
    if (!roadmap) void generate();
  }, [byomLoaded, roadmap, generate]);

  useEffect(
    () => () => {
      if (saveTimer.current) clearTimeout(saveTimer.current);
    },
    [],
  );

  const handleRoadmapChange = useCallback(
    (next: Roadmap) => {
      updateLocal({ roadmap: next, title: next.title });
      setSaveState("saving");
      if (saveTimer.current) clearTimeout(saveTimer.current);
      saveTimer.current = setTimeout(async () => {
        try {
          await saveRoadmap(next);
          setSaveState("saved");
          setTimeout(() => setSaveState((s) => (s === "saved" ? "idle" : s)), 2000);
        } catch {
          setSaveState("error");
          toast.error(t.roadmap.saveTreeError);
        }
      }, 450);
    },
    [saveRoadmap, t.roadmap.saveTreeError, toast, updateLocal],
  );

  const proceed = async () => {
    if (generating || error || leaving) return;
    setLeaving(true);
    try {
      if (saveTimer.current && data.plan.roadmap) {
        clearTimeout(saveTimer.current);
        saveTimer.current = null;
        await saveRoadmap(data.plan.roadmap);
      }
      await save({ step: Math.max(5, data.plan.step ?? 5) });
      nextStep();
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t.roadmap.generateError);
      setLeaving(false);
    }
  };

  const title = data.plan.roadmap?.title ?? data.plan.title ?? null;
  const features: Feature[] = data.plan.roadmap?.features ?? [];
  const subFeatures: SubFeature[] = data.plan.roadmap?.subFeatures ?? [];

  return (
    <div className="flex h-dvh flex-col overflow-hidden">
      <TopBar
        breadcrumb={title || t.roadmap.drafting}
        center={<JourneySteps active="blueprint" maxReachedStep={maxReachedStep} onSelectStep={setStep} />}
        rightExtra={<FeatureViewToggle value={view} onChange={setView} />}
      />

      {error && (
        <div className="flex shrink-0 items-center justify-between gap-3 border-b border-destructive/40 bg-destructive/10 px-5 py-2.5 text-sm text-destructive">
          <span>{error}</span>
          <Button type="button" variant="outline" size="sm" onClick={generate}>
            {t.roadmap.retry}
          </Button>
        </div>
      )}

      <div className="relative min-h-0 flex-1 bg-background">
        {generating && features.length === 0 ? (
          <div className="flex h-full flex-col items-center justify-center gap-3 p-6 text-center">
            <Spinner className="size-7 text-primary" />
            <p className="text-sm text-muted-foreground">{t.roadmap.loadingTree}</p>
          </div>
        ) : view === "tree" && roadmap ? (
          <FeatureTreeEditor roadmap={roadmap} onChange={handleRoadmapChange} saveState={saveState} />
        ) : (
          <FeatureGraph title={title} features={features} subFeatures={subFeatures} generating={generating} view="graph" />
        )}
      </div>

      <footer className="flex shrink-0 items-center justify-between gap-3 border-t border-border bg-surface px-4 py-3 sm:px-6">
        <div className="flex items-center gap-2">
          <Button type="button" variant="ghost" onClick={prevStep} disabled={leaving}>
            <ArrowLeftIcon className="size-4" />
            {t.nav.back}
          </Button>
          <Button type="button" variant="outline" size="sm" onClick={generate} disabled={generating || leaving}>
            <RefreshIcon className={cn("size-3.5", generating && "animate-spin")} />
            {t.roadmap.regenerate}
          </Button>
        </div>

        <p className="hidden font-mono text-xs text-muted-foreground tabular-nums md:block">
          {interpolate(t.roadmap.featuresCount, { features: features.length, subs: subFeatures.length })}
        </p>

        <Button type="button" onClick={proceed} disabled={generating || !!error || leaving || features.length === 0}>
          {leaving ? (
            <>
              <Spinner className="size-4" />
              {t.roadmap.processing}
            </>
          ) : (
            <>
              {t.roadmap.proceed}
              <ArrowRightIcon className="size-4" />
            </>
          )}
        </Button>
      </footer>
    </div>
  );
}
