import { useCallback, useEffect, useState } from "react";
import { Link, useParams, useSearchParams } from "react-router-dom";
import { ArrowLeftIcon } from "../components/Icons";
import { TasksPanel } from "../components/TasksPanel";
import { TopBar } from "../components/TopBar";
import { Spinner } from "../components/ui";
import { api } from "../lib/api";
import { useI18n } from "../lib/i18n";
import type { GeneratedTask, PlanPayload } from "../lib/types";

export function TasksWorkspace() {
  const { planId = "" } = useParams();
  const [search, setSearch] = useSearchParams();
  const { t } = useI18n();

  const [payload, setPayload] = useState<PlanPayload | null>(null);
  const [tasks, setTasks] = useState<GeneratedTask[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [autoStart] = useState(() => search.get("autostart") === "1");

  const load = useCallback(async () => {
    setError(null);
    try {
      const data = await api.getPlan(planId);
      setPayload(data);
      setTasks(data.tasks ?? []);
    } catch (err) {
      setError(err instanceof Error ? err.message : t.wizard.notFoundTitle);
    }
  }, [planId, t.wizard.notFoundTitle]);

  useEffect(() => {
    load();
  }, [load]);

  useEffect(() => {
    if (payload && search.get("autostart") === "1") {
      setSearch({}, { replace: true });
    }
  }, [payload, search, setSearch]);

  if (error) {
    return (
      <div className="flex h-dvh items-center justify-center px-4">
        <div className="space-y-3 text-center">
          <p className="text-lg font-semibold text-foreground">{t.wizard.notFoundTitle}</p>
          <p className="text-sm text-muted-foreground">{error}</p>
          <Link to="/" className="inline-block text-sm font-medium text-primary hover:underline">
            {t.wizard.notFoundAction}
          </Link>
        </div>
      </div>
    );
  }

  if (!payload) {
    return (
      <div className="flex h-dvh items-center justify-center">
        <div className="flex flex-col items-center gap-3">
          <Spinner className="size-7 text-primary" />
          <p className="text-sm text-muted-foreground">{t.wizard.loading}</p>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-dvh flex-col overflow-hidden bg-background">
      <TopBar
        breadcrumb={`${payload.plan.title || t.prd.untitled} / ${t.tasksPage.pageTitle}`}
        rightExtra={
          <Link
            to={`/plans/${planId}?step=5&tab=tasks`}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-border bg-card px-2.5 text-xs font-medium text-foreground hover:bg-accent"
          >
            <ArrowLeftIcon className="size-3.5" />
            <span className="hidden sm:inline">{t.tasksPage.backToPrd}</span>
          </Link>
        }
      />

      <TasksPanel
        planId={planId}
        planTitle={payload.plan.title}
        techStack={payload.plan.techStack}
        roadmap={payload.plan.roadmap}
        prdContent={payload.plan.generatedPrd}
        features={payload.features ?? []}
        tasks={tasks}
        onTasksChange={setTasks}
        autoStartIfEmpty={autoStart}
      />
    </div>
  );
}
