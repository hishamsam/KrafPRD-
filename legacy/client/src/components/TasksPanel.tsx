import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { CheckIcon, CopyIcon, DownloadIcon, RefreshIcon, TerminalIcon } from "./Icons";
import { Button, Spinner } from "./ui";
import { buildBatchPrompt, buildConnectedCliCommand, buildTaskPrompt } from "../lib/agent-handoff";
import { api } from "../lib/api";
import { useByom } from "../lib/byom";
import { cn } from "../lib/cn";
import { useI18n } from "../lib/i18n";
import { useToast } from "../lib/toast";
import type { GenerateJob, GeneratedFeature, GeneratedTask, Roadmap, TechStack } from "../lib/types";

type TaskStatus = "todo" | "in_progress" | "done";

function tasksChanged(prev: GeneratedTask[], next: GeneratedTask[]): boolean {
  if (prev.length !== next.length) return true;
  for (let i = 0; i < prev.length; i++) {
    const a = prev[i];
    const b = next[i];
    if (a.id !== b.id || a.status !== b.status || a.title !== b.title || a.description !== b.description || a.featureId !== b.featureId) {
      return true;
    }
  }
  return false;
}

interface TasksPanelProps {
  planId: string;
  planTitle?: string | null;
  techStack?: TechStack;
  roadmap?: Roadmap | null;
  prdContent?: string | null;
  features: GeneratedFeature[];
  tasks: GeneratedTask[];
  onTasksChange: (tasks: GeneratedTask[]) => void;
  autoStartIfEmpty?: boolean;
}

/**
 * Reusable engineering task board & list with feature filtering, live status sync,
 * and universal coding agent handoff (Context7 enabled automatically in background).
 */
export function TasksPanel({
  planId,
  planTitle,
  techStack,
  roadmap,
  prdContent,
  features,
  tasks,
  onTasksChange,
  autoStartIfEmpty = false,
}: TasksPanelProps) {
  const { lang, t } = useI18n();
  const { loaded: byomLoaded, isConfigured, setDrawerOpen } = useByom();
  const toast = useToast();
  const lastToastedErrorId = useRef<string | null>(null);
  const autoStartedRef = useRef(false);
  const tasksRef = useRef(tasks);
  tasksRef.current = tasks;
  const onTasksChangeRef = useRef(onTasksChange);
  onTasksChangeRef.current = onTasksChange;

  const [job, setJob] = useState<GenerateJob | null>(null);
  const [view, setView] = useState<"board" | "list">("board");
  const [selectedFeature, setSelectedFeature] = useState<string>("__all__");

  const topFeatures = useMemo(() => features.filter((f) => !f.parentId), [features]);

  const applyLatestTasks = useCallback((next: GeneratedTask[]) => {
    if (tasksChanged(tasksRef.current, next)) {
      onTasksChangeRef.current(next);
    }
  }, []);

  const refreshTasks = useCallback(() => {
    if (!planId) return;
    api
      .listTasks(planId)
      .then((r) => applyLatestTasks(r.tasks))
      .catch(() => {});
  }, [planId, applyLatestTasks]);

  // Live SSE subscription (generation progress + real-time external agent task status updates)
  useEffect(() => {
    if (!planId) return;
    refreshTasks();
    const close = api.subscribeGeneration(
      planId,
      (j) => {
        setJob(j);
        if (j.status === "done") {
          refreshTasks();
        } else if (j.status === "error" && j.error && lastToastedErrorId.current !== j.id) {
          lastToastedErrorId.current = j.id;
          toast.error(j.error);
        }
      },
      applyLatestTasks,
    );

    const onVisible = () => {
      if (document.visibilityState === "visible") refreshTasks();
    };
    window.addEventListener("focus", refreshTasks);
    document.addEventListener("visibilitychange", onVisible);
    const poll = setInterval(() => {
      if (document.visibilityState === "visible") refreshTasks();
    }, 5000);

    return () => {
      close();
      window.removeEventListener("focus", refreshTasks);
      document.removeEventListener("visibilitychange", onVisible);
      clearInterval(poll);
    };
  }, [planId, refreshTasks, applyLatestTasks, toast]);

  const startGeneration = useCallback(async () => {
    if (!planId) return;
    if (!isConfigured) {
      setDrawerOpen(true);
      toast.info(t.home.byomMissing);
      return;
    }
    setJob({
      id: "pending",
      planId,
      status: "running",
      doneFeatures: 0,
      totalFeatures: topFeatures.length,
      error: null,
      steps: [],
    });
    try {
      await api.startGeneration(planId);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t.prd.tasksError);
      setJob(null);
    }
  }, [planId, isConfigured, setDrawerOpen, toast, t.home.byomMissing, t.prd.tasksError, topFeatures.length]);

  useEffect(() => {
    if (autoStartedRef.current || !autoStartIfEmpty || !byomLoaded) return;
    if (tasks.length === 0) {
      autoStartedRef.current = true;
      void startGeneration();
    }
  }, [autoStartIfEmpty, byomLoaded, tasks.length, startGeneration]);

  const changeTaskStatus = async (task: GeneratedTask, nextStatus: TaskStatus) => {
    if (task.status === nextStatus) return;
    const prevStatus = task.status;
    onTasksChange(tasks.map((item) => (item.id === task.id ? { ...item, status: nextStatus } : item)));
    try {
      await api.updateSingleTaskStatus(task.id, nextStatus);
    } catch {
      onTasksChange(tasks.map((item) => (item.id === task.id ? { ...item, status: prevStatus } : item)));
      toast.error("Failed to update task status");
    }
  };

  const featureById = useMemo(() => {
    const map = new Map<string, string>();
    for (const f of topFeatures) map.set(f.id, f.name);
    return map;
  }, [topFeatures]);

  const filteredTasks = useMemo(() => {
    if (selectedFeature === "__all__") return tasks;
    if (selectedFeature === "__general__") return tasks.filter((item) => !item.featureId);
    return tasks.filter((item) => item.featureId === selectedFeature);
  }, [tasks, selectedFeature]);

  const columns = useMemo(() => {
    const todo: GeneratedTask[] = [];
    const inProgress: GeneratedTask[] = [];
    const done: GeneratedTask[] = [];
    for (const item of filteredTasks) {
      if (item.status === "done") done.push(item);
      else if (item.status === "in_progress") inProgress.push(item);
      else todo.push(item);
    }
    return { todo, inProgress, done };
  }, [filteredTasks]);

  const origin = typeof window !== "undefined" ? window.location.origin : "http://localhost:8787";
  const connectedCli = buildConnectedCliCommand({
    planId,
    origin,
    includeContext7: true,
  });

  const copyText = async (text: string, message: string) => {
    await navigator.clipboard.writeText(text);
    toast.success(message);
  };

  const downloadTasksMd = () => {
    const content = buildBatchPrompt({
      tasks,
      featureById,
      planId,
      planTitle,
      techStack,
      roadmap,
      prdContent,
      includeContext7: true,
      lang,
      origin,
    });
    const blob = new Blob([content], { type: "text/markdown" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${(planTitle || "speckraf").toLowerCase().replace(/[^a-z0-9]+/g, "-")}-tasks.md`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const generating = job?.status === "running";

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-background">
      {/* Universal Agent Handoff Toolbar (Context7 active in background) */}
      <section className="shrink-0 border-b border-border bg-surface/70 px-4 py-3 sm:px-6">
        <div className="mx-auto flex max-w-7xl flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2">
              {tasks.length > 0 && (
                <>
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() =>
                      copyText(
                        buildBatchPrompt({
                          tasks,
                          featureById,
                          planId,
                          planTitle,
                          techStack,
                          roadmap,
                          prdContent,
                          includeContext7: true,
                          lang,
                          origin,
                        }),
                        t.tasksPage.copiedBatchToast,
                      )
                    }
                  >
                    <CopyIcon className="size-3.5" />
                    <span>{t.tasksPage.copyAllPrompt}</span>
                  </Button>
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() => copyText(connectedCli, t.tasksPage.copiedConnectedCliToast)}
                  >
                    <TerminalIcon className="size-3.5" />
                    <span>{t.tasksPage.copyConnectedCli}</span>
                  </Button>
                  <Button type="button" size="sm" variant="ghost" onClick={downloadTasksMd}>
                    <DownloadIcon className="size-3.5" />
                    <span>{t.tasksPage.downloadTasksMd}</span>
                  </Button>
                </>
              )}
            </div>

            <Button type="button" size="sm" variant="primary" onClick={startGeneration} disabled={generating}>
              <RefreshIcon className={cn("size-3.5", generating && "animate-spin")} />
              <span>{generating ? t.prd.generatingTasksBtn : t.tasksPage.regenerate}</span>
            </Button>
          </div>

          {/* Feature Filters + View Toggle */}
          {(generating || tasks.length > 0) && (
            <div className="flex flex-wrap items-center justify-between gap-2 pt-0.5">
              <div className="flex flex-wrap items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => setSelectedFeature("__all__")}
                  className={cn(
                    "cursor-pointer rounded-full border px-2.5 py-1 text-xs font-medium transition-colors",
                    selectedFeature === "__all__"
                      ? "border-primary bg-primary/10 text-primary"
                      : "border-border bg-card text-muted-foreground hover:text-foreground",
                  )}
                >
                  {t.tasksPage.allFeatures} ({tasks.length})
                </button>
                {topFeatures.map((f) => {
                  const count = tasks.filter((item) => item.featureId === f.id).length;
                  if (count === 0) return null;
                  return (
                    <button
                      key={f.id}
                      type="button"
                      onClick={() => setSelectedFeature(f.id)}
                      className={cn(
                        "cursor-pointer rounded-full border px-2.5 py-1 text-xs font-medium transition-colors",
                        selectedFeature === f.id
                          ? "border-primary bg-primary/10 text-primary"
                          : "border-border bg-card text-muted-foreground hover:text-foreground",
                      )}
                    >
                      {f.name} ({count})
                    </button>
                  );
                })}
              </div>

              <div className="inline-flex h-8 shrink-0 items-center rounded-lg border border-border bg-card p-0.5">
                {(["board", "list"] as const).map((mode) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => setView(mode)}
                    className={cn(
                      "inline-flex h-6.5 shrink-0 cursor-pointer items-center whitespace-nowrap rounded-md px-2.5 text-xs font-medium transition-colors",
                      view === mode ? "bg-accent text-foreground" : "text-muted-foreground hover:text-foreground",
                    )}
                  >
                    {mode === "board" ? t.tasksPage.viewBoard : t.tasksPage.viewList}
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>
      </section>

      {/* Main Board / List Content */}
      <div className="scrollbar-custom flex-1 overflow-y-auto">
        <div className="mx-auto w-full max-w-7xl p-4 sm:p-6">
          {generating && tasks.length === 0 ? (
            <div className="flex flex-col items-center justify-center gap-3 py-20 text-center">
              <Spinner className="size-7 text-primary" />
              <p className="text-sm font-medium text-foreground">{t.tasksPage.generating}</p>
              {job?.steps?.length ? (
                <ul className="mt-2 flex flex-wrap justify-center gap-4">
                  {job.steps.map((s, i) => (
                    <li key={i} className="flex items-center gap-2 text-xs text-muted-foreground">
                      <span
                        className={cn(
                          "size-2 rounded-full",
                          s.state === "done" ? "bg-success" : s.state === "error" ? "bg-destructive" : "bg-warning animate-pulse",
                        )}
                      />
                      {s.label}
                    </li>
                  ))}
                </ul>
              ) : null}
            </div>
          ) : tasks.length === 0 ? (
            <div className="mx-auto my-8 max-w-md rounded-2xl border border-dashed border-border bg-card p-8 text-center">
              <p className="text-base font-semibold text-foreground">{t.tasksPage.emptyTitle}</p>
              <p className="mt-1.5 text-sm text-muted-foreground">{t.tasksPage.emptySubtitle}</p>
              <Button type="button" className="mt-5" onClick={startGeneration} disabled={generating}>
                {t.tasksPage.generateNow}
              </Button>
            </div>
          ) : view === "board" ? (
            <div className="grid grid-cols-1 gap-4 lg:grid-cols-3">
              <KanbanColumn
                title={t.tasksPage.colTodo}
                tone="todo"
                tasks={columns.todo}
                featureById={featureById}
                onStatusChange={changeTaskStatus}
                onCopyPrompt={(task) =>
                  copyText(
                    buildTaskPrompt({
                      task,
                      featureName: task.featureId ? featureById.get(task.featureId) : null,
                      planId,
                      planTitle,
                      techStack,
                      prdContent,
                      includeContext7: true,
                      lang,
                      origin,
                    }),
                    t.tasksPage.copiedPromptToast,
                  )
                }
              />
              <KanbanColumn
                title={t.tasksPage.colInProgress}
                tone="in_progress"
                tasks={columns.inProgress}
                featureById={featureById}
                onStatusChange={changeTaskStatus}
                onCopyPrompt={(task) =>
                  copyText(
                    buildTaskPrompt({
                      task,
                      featureName: task.featureId ? featureById.get(task.featureId) : null,
                      planId,
                      planTitle,
                      techStack,
                      prdContent,
                      includeContext7: true,
                      lang,
                      origin,
                    }),
                    t.tasksPage.copiedPromptToast,
                  )
                }
              />
              <KanbanColumn
                title={t.tasksPage.colDone}
                tone="done"
                tasks={columns.done}
                featureById={featureById}
                onStatusChange={changeTaskStatus}
                onCopyPrompt={(task) =>
                  copyText(
                    buildTaskPrompt({
                      task,
                      featureName: task.featureId ? featureById.get(task.featureId) : null,
                      planId,
                      planTitle,
                      techStack,
                      prdContent,
                      includeContext7: true,
                      lang,
                      origin,
                    }),
                    t.tasksPage.copiedPromptToast,
                  )
                }
              />
            </div>
          ) : (
            <div className="space-y-2.5">
              {filteredTasks.map((task) => (
                <TaskCard
                  key={task.id}
                  task={task}
                  featureName={task.featureId ? featureById.get(task.featureId) : undefined}
                  onStatusChange={changeTaskStatus}
                  onCopyPrompt={() =>
                    copyText(
                      buildTaskPrompt({
                        task,
                        featureName: task.featureId ? featureById.get(task.featureId) : null,
                        planId,
                        planTitle,
                        techStack,
                        prdContent,
                        includeContext7: true,
                        lang,
                        origin,
                      }),
                      t.tasksPage.copiedPromptToast,
                    )
                  }
                />
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

function KanbanColumn({
  title,
  tone,
  tasks,
  featureById,
  onStatusChange,
  onCopyPrompt,
}: {
  title: string;
  tone: TaskStatus;
  tasks: GeneratedTask[];
  featureById: Map<string, string>;
  onStatusChange: (task: GeneratedTask, next: TaskStatus) => void;
  onCopyPrompt: (task: GeneratedTask) => void;
}) {
  const dotClass = tone === "done" ? "bg-success" : tone === "in_progress" ? "bg-warning" : "bg-primary";

  return (
    <section className="flex flex-col rounded-2xl border border-border bg-surface/55 p-3.5">
      <div className="mb-3 flex items-center justify-between px-1">
        <div className="flex items-center gap-2">
          <span className={cn("size-2.5 rounded-full", dotClass)} />
          <h2 className="text-sm font-bold text-foreground">{title}</h2>
        </div>
        <span className="rounded-md border border-border bg-card px-2 py-0.5 font-mono text-xs font-semibold text-muted-foreground tabular-nums">
          {tasks.length}
        </span>
      </div>

      <div className="space-y-2.5">
        {tasks.map((task) => (
          <TaskCard
            key={task.id}
            task={task}
            featureName={task.featureId ? featureById.get(task.featureId) : undefined}
            onStatusChange={onStatusChange}
            onCopyPrompt={() => onCopyPrompt(task)}
          />
        ))}
      </div>
    </section>
  );
}

function TaskCard({
  task,
  featureName,
  onStatusChange,
  onCopyPrompt,
}: {
  task: GeneratedTask;
  featureName?: string;
  onStatusChange: (task: GeneratedTask, next: TaskStatus) => void;
  onCopyPrompt: () => void;
}) {
  const { t } = useI18n();
  const status = (task.status as TaskStatus) || "todo";

  return (
    <article
      className={cn(
        "rounded-xl border bg-card p-3.5 transition-colors",
        status === "done" ? "border-success/35 bg-success/4" : status === "in_progress" ? "border-warning/45" : "border-border",
      )}
    >
      <div className="flex items-start justify-between gap-2">
        {featureName ? (
          <span className="rounded-md bg-surface px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
            {featureName}
          </span>
        ) : (
          <span className="rounded-md bg-surface px-2 py-0.5 text-[11px] font-medium text-muted-foreground">
            {t.tasksPage.generalFeature}
          </span>
        )}
        <div className="inline-flex items-center gap-1 rounded-lg border border-border bg-surface p-0.5">
          {(
            [
              { id: "todo", label: t.tasksPage.moveToTodo },
              { id: "in_progress", label: t.tasksPage.moveToProgress },
              { id: "done", label: t.tasksPage.moveToDone },
            ] as const
          ).map((opt) => (
            <button
              key={opt.id}
              type="button"
              onClick={() => onStatusChange(task, opt.id)}
              className={cn(
                "cursor-pointer rounded-md px-2 py-0.5 text-[10px] font-semibold transition-colors",
                status === opt.id
                  ? opt.id === "done"
                    ? "bg-success text-white"
                    : opt.id === "in_progress"
                      ? "bg-warning text-white"
                      : "bg-primary text-primary-foreground"
                  : "text-muted-foreground hover:text-foreground",
              )}
            >
              {opt.id === "done" && status === "done" ? <CheckIcon className="mr-0.5 inline size-2.5" /> : null}
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      <h3 className={cn("mt-2.5 text-sm font-semibold leading-snug", status === "done" ? "line-through text-muted-foreground" : "text-foreground")}>
        {task.title}
      </h3>
      {task.description && <p className="mt-1.5 text-xs leading-relaxed text-muted-foreground">{task.description}</p>}

      <div className="mt-3 flex flex-wrap items-center gap-1.5 border-t border-border/70 pt-2.5">
        <button
          type="button"
          onClick={onCopyPrompt}
          className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-border bg-surface px-2 py-1 text-[11px] font-medium text-foreground transition-colors hover:border-primary/40 hover:text-primary"
        >
          <CopyIcon className="size-3" />
          <span>{t.tasksPage.copyTaskPrompt}</span>
        </button>
      </div>
    </article>
  );
}
