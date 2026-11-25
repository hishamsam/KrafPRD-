import { useEffect, useState } from "react";
import { useNavigate } from "react-router-dom";
import { api } from "../lib/api";
import { interpolate, useI18n } from "../lib/i18n";
import { useToast } from "../lib/toast";
import type { Plan } from "../lib/types";
import { cn } from "../lib/cn";
import { CloseIcon, TrashIcon } from "./Icons";
import { Button, Spinner } from "./ui";

export function PlansHistory({ open, onOpenChange }: { open: boolean; onOpenChange: (v: boolean) => void }) {
  const navigate = useNavigate();
  const { t, formatDate } = useI18n();
  const toast = useToast();
  const [plans, setPlans] = useState<Plan[] | null>(null);

  useEffect(() => {
    if (!open) return;
    setPlans(null);
    api
      .listPlans()
      .then(({ plans }) => setPlans(plans))
      .catch(() => setPlans([]));
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onOpenChange(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onOpenChange]);

  const remove = async (id: string) => {
    try {
      await api.deletePlan(id);
      setPlans((prev) => (prev ? prev.filter((p) => p.id !== id) : prev));
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Error");
    }
  };

  if (!open) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4" role="dialog" aria-modal="true" aria-labelledby="history-title">
      <div className="fixed inset-0 bg-black/45 backdrop-blur-[1px]" onClick={() => onOpenChange(false)} />
      <div className="relative z-10 flex max-h-[82vh] w-full max-w-xl flex-col overflow-hidden rounded-2xl border border-border bg-card shadow-2xl">
        <div className="flex items-center justify-between border-b border-border bg-surface px-5 py-3.5">
          <div>
            <h2 id="history-title" className="text-sm font-bold text-foreground">
              {t.history.title}
            </h2>
            <p className="text-xs text-muted-foreground">{t.history.subtitle}</p>
          </div>
          <Button type="button" variant="ghost" size="icon" onClick={() => onOpenChange(false)} aria-label={t.history.closeAria}>
            <CloseIcon className="size-4" />
          </Button>
        </div>

        <div className="scrollbar-custom min-h-[10rem] flex-1 space-y-2 overflow-y-auto p-4">
          {!plans ? (
            <div className="flex justify-center py-12">
              <Spinner className="size-5 text-primary" />
            </div>
          ) : plans.length === 0 ? (
            <p className="py-12 text-center text-sm text-muted-foreground">{t.history.empty}</p>
          ) : (
            plans.map((p) => (
              <div
                key={p.id}
                className="group flex items-center justify-between gap-3 rounded-xl border border-border bg-background p-3 transition-colors hover:border-primary/40 hover:bg-surface/60"
              >
                <button
                  type="button"
                  onClick={() => {
                    onOpenChange(false);
                    navigate(`/plans/${p.id}?step=${Math.max(2, Math.min(5, p.step ?? 2))}`);
                  }}
                  className="flex min-w-0 flex-1 cursor-pointer flex-col items-start gap-1.5 text-left"
                >
                  <span className="line-clamp-1 text-sm font-semibold text-foreground">{p.title || p.idea}</span>
                  <span className="flex flex-wrap items-center gap-2 text-[11px] text-muted-foreground tabular-nums">
                    <StatusBadge status={p.status} />
                    <span className="rounded bg-surface px-1.5 py-0.5 font-mono text-[10px] uppercase">
                      {p.language === "en" ? "EN" : "BM"}
                    </span>
                    {p.modelName && <span className="font-mono text-[10px] text-muted-foreground">{p.modelName}</span>}
                    <span>{interpolate(t.history.stepLabel, { step: p.step ?? 2 })}</span>
                    <span>{formatDate(p.updatedAt)}</span>
                  </span>
                </button>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon"
                  onClick={() => remove(p.id)}
                  className="size-8 shrink-0 text-muted-foreground opacity-60 hover:text-destructive group-hover:opacity-100"
                  aria-label={t.history.deleteAria}
                >
                  <TrashIcon className="size-3.5" />
                </Button>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

export function StatusBadge({ status }: { status: string }) {
  const { t } = useI18n();
  const label =
    status === "completed"
      ? t.history.statuses.completed
      : status === "generating"
        ? t.history.statuses.generating
        : status === "ready"
          ? t.history.statuses.ready
          : status === "error"
            ? t.history.statuses.error
            : t.history.statuses.draft;
  const color =
    status === "completed"
      ? "bg-success/15 text-success"
      : status === "generating"
        ? "bg-warning/15 text-warning"
        : status === "error"
          ? "bg-destructive/15 text-destructive"
          : "bg-accent text-accent-foreground";
  return <span className={cn("rounded px-1.5 py-0.5 font-medium", color)}>{label}</span>;
}
