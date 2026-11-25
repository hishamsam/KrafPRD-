import { useState, type ReactNode } from "react";
import { CloudIcon, DatabaseIcon, LayoutIcon, ServerIcon, SlidersIcon, SparklesIcon } from "../../components/Icons";
import { StepShell } from "../../components/StepShell";
import { TechCombobox } from "../../components/TechCombobox";
import { Button, Spinner } from "../../components/ui";
import { api } from "../../lib/api";
import { useByom } from "../../lib/byom";
import { cn } from "../../lib/cn";
import { interpolate, useI18n } from "../../lib/i18n";
import { techLayers } from "../../lib/tech-options";
import { useToast } from "../../lib/toast";
import { usePlan } from "../../state/plan-context";

const LAYER_ICONS: Record<"frontend" | "backend" | "database" | "deployment", ReactNode> = {
  frontend: <LayoutIcon className="size-4.5" />,
  backend: <ServerIcon className="size-4.5" />,
  database: <DatabaseIcon className="size-4.5" />,
  deployment: <CloudIcon className="size-4.5" />,
};

/** Step 3 — tech preference (informed by discovery answers), then advance to Feature Blueprint. */
export function TechStep() {
  const { data, updateTech, save, nextStep } = usePlan();
  const { t } = useI18n();
  const { isConfigured, setDrawerOpen } = useByom();
  const toast = useToast();

  const [busy, setBusy] = useState(false);
  const [recommending, setRecommending] = useState(false);
  const [rationale, setRationale] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const allAi = (["frontend", "backend", "database", "deployment"] as const).every(
    (k) => !data.plan.techStack[k] || data.plan.techStack[k] === "ai-pilih",
  );
  const [mode, setMode] = useState<"ai" | "manual">(allAi ? "ai" : "manual");

  const chosen = (["frontend", "backend", "database", "deployment"] as const).filter(
    (k) => data.plan.techStack[k] && data.plan.techStack[k] !== "ai-pilih",
  ).length;

  const chooseAi = () => {
    setMode("ai");
    setRationale(null);
    (["frontend", "backend", "database", "deployment"] as const).forEach((k) => updateTech(k, "ai-pilih"));
  };

  const requestRecommendation = async () => {
    if (recommending) return;
    if (!isConfigured) {
      setDrawerOpen(true);
      toast.info(t.home.byomMissing);
      return;
    }
    setRecommending(true);
    setError(null);
    try {
      const rec = await api.recommendTech(data.plan.id);
      setMode("manual");
      if (rec.frontend) updateTech("frontend", rec.frontend);
      if (rec.backend) updateTech("backend", rec.backend);
      if (rec.database) updateTech("database", rec.database);
      if (rec.deployment) updateTech("deployment", rec.deployment);
      if (rec.rationale) setRationale(rec.rationale);
    } catch (err) {
      const msg = err instanceof Error ? err.message : t.tech.recommendError;
      setError(msg);
      toast.error(msg);
    } finally {
      setRecommending(false);
    }
  };

  const submit = async () => {
    if (busy || recommending) return;
    setBusy(true);
    setError(null);
    try {
      await save({
        techStack: data.plan.techStack,
        extras: data.plan.extras,
        step: Math.max(4, data.plan.step ?? 4),
      });
      nextStep();
    } catch (err) {
      const msg = err instanceof Error ? err.message : t.tech.recommendError;
      setError(msg);
      toast.error(msg);
      setBusy(false);
    }
  };

  return (
    <StepShell
      active="tech"
      nextLabel={
        busy ? (
          <span className="inline-flex items-center gap-2">
            <Spinner className="size-4" />
            {t.questions.processing}
          </span>
        ) : (
          t.tech.nextAction
        )
      }
      onNext={submit}
      nextDisabled={busy || recommending}
      backDisabled={busy || recommending}
    >
      <fieldset disabled={busy} className="space-y-8">
        {error && (
          <div className="rounded-xl border border-destructive/40 bg-destructive/10 p-3.5 text-sm text-destructive">{error}</div>
        )}
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-foreground sm:text-3xl">{t.tech.title}</h1>
          <p className="mt-2 text-sm leading-relaxed text-muted-foreground sm:text-base">{t.tech.subtitle}</p>
        </div>

        <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
          <ModeCard
            active={mode === "ai"}
            onClick={chooseAi}
            icon={<SparklesIcon className="size-4.5" />}
            title={t.tech.aiTitle}
            desc={t.tech.aiDesc}
          />
          <ModeCard
            active={mode === "manual"}
            onClick={() => setMode("manual")}
            icon={<SlidersIcon className="size-4.5" />}
            title={t.tech.manualTitle}
            desc={t.tech.manualDesc}
          />
        </div>

        {mode === "manual" && (
          <div className="space-y-4">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2.5">
                <p className="text-sm font-medium text-muted-foreground">{t.tech.layerHeading}</p>
                {chosen > 0 && (
                  <span className="rounded-md bg-primary/10 px-2 py-0.5 font-mono text-xs font-semibold text-primary tabular-nums">
                    {interpolate(t.tech.chosenCount, { count: chosen })}
                  </span>
                )}
              </div>
              <Button
                type="button"
                size="sm"
                variant="outline"
                onClick={requestRecommendation}
                disabled={recommending}
              >
                {recommending ? <Spinner className="size-3.5" /> : <SparklesIcon className="size-3.5" />}
                <span>{recommending ? t.tech.recommending : t.tech.recommendBtn}</span>
              </Button>
            </div>

            {rationale && (
              <div className="rounded-xl border border-primary/30 bg-primary/6 px-4 py-3 text-xs leading-relaxed text-foreground">
                {rationale}
              </div>
            )}

            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              {techLayers.map((layer) => {
                const layerMeta = t.tech.layers[layer.key];
                return (
                  <TechCombobox
                    key={layer.key}
                    icon={LAYER_ICONS[layer.key]}
                    label={layerMeta.label}
                    description={layerMeta.desc}
                    options={layer.options}
                    value={data.plan.techStack[layer.key] === "ai-pilih" ? "" : data.plan.techStack[layer.key]}
                    onChange={(v) => updateTech(layer.key, v)}
                    placeholder={`${t.tech.placeholderPrefix} ${layerMeta.label.toLowerCase()}...`}
                    accent={layer.accent}
                  />
                );
              })}
            </div>
          </div>
        )}
      </fieldset>
    </StepShell>
  );
}

function ModeCard({
  active,
  onClick,
  icon,
  title,
  desc,
}: {
  active: boolean;
  onClick: () => void;
  icon: ReactNode;
  title: string;
  desc: string;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={cn(
        "flex cursor-pointer flex-col items-start rounded-xl border p-5 text-left transition-colors",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50",
        active ? "border-primary bg-primary/6" : "border-border bg-card hover:border-primary/40 hover:bg-surface/60",
      )}
    >
      <div
        className={cn(
          "mb-3 flex size-9 items-center justify-center rounded-lg",
          active ? "bg-primary text-primary-foreground" : "bg-surface text-muted-foreground",
        )}
      >
        {icon}
      </div>
      <div className="text-base font-semibold text-foreground">{title}</div>
      <div className="mt-1 text-sm leading-relaxed text-muted-foreground">{desc}</div>
    </button>
  );
}
