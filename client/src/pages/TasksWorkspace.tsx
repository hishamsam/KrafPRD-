import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useParams, useSearchParams } from "react-router-dom";
import {
  ArrowLeftIcon,
  CheckIcon,
  CopyIcon,
  DownloadIcon,
  RefreshIcon,
  TerminalIcon,
} from "../components/Icons";
import { TopBar } from "../components/TopBar";
import { Button, Spinner } from "../components/ui";
import {
  buildBatchPrompt,
  buildConnectedCliCommand,
  buildTaskCliCommand,
  buildTaskPrompt,
  CODING_AGENTS,
  CONTEXT7_MCP_JSON,
  type CodingAgentId,
} from "../lib/agent-handoff";
import { api } from "../lib/api";
import { useByom } from "../lib/byom";
import { cn } from "../lib/cn";
import { interpolate, useI18n } from "../lib/i18n";
import { useToast } from "../lib/toast";
import type { GenerateJob, GeneratedTask, PlanPayload } from "../lib/types";

const AGENT_STORAGE_KEY = "speckraf_coding_agent";
const CONTEXT7_STORAGE_KEY = "speckraf_auto_context7";

type TaskStatus = "todo" | "in_progress" | "done";

export function TasksWorkspace() {
  const { planId = "" } = useParams();
  const [search, setSearch] = useSearchParams();
  const { lang, t } = useI18n();
  const { loaded: byomLoaded, isConfigured, setDrawerOpen } = useByom();
  const toast = useToast();
  const lastToastedErrorId = useRef<string | null>(null);

  const [payload, setPayload] = useState<PlanPayload | null>(null);
  const [tasks, setTasks] = useState<GeneratedTask[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [job, setJob] = useState<GenerateJob | null>(null);
  const [view, setView] = useState<"board" | "list">("board");
  const [selectedFeature, setSelectedFeature] = useState<string>("__all__");
  const [showMcpSetup, setShowMcpSetup] = useState(false);

  const [agentId, setAgentId] = useState<CodingAgentId>(() => {
    try {
      const saved = localStorage.getItem(AGENT_STORAGE_KEY) as CodingAgentId | null;
      return CODING_AGENTS.some((a) => a.id === saved) && saved ? saved : "claude";
    } catch {
      return "claude";
    }
  });

  const [autoContext7, setAutoContext7] = useState<boolean>(() => {
    try {
      const saved = localStorage.getItem(CONTEXT7_STORAGE_KEY);
      return saved === null ? true : saved === "1";
    } catch {
      return true;
    }
  });

  const autoStartedRef = useRef(false);

  const load = useCallback(async () => {
    setError(null);
    try {
      const data = await api.getPlan(planId);
      setPayload(data);
      setTasks(data.tasks ?? []);
      return data;
    } catch (err) {
      setError(err instanceof Error ? err.message : t.wizard.notFoundTitle);
      return null;
    }
  }, [planId, t.wizard.notFoundTitle]);

  useEffect(() => {
    load();
  }, [load]);

  // SSE subscription for live generation progress
  useEffect(() => {
    if (!planId) return;
    const close = api.subscribeGeneration(planId, (j) => {
      setJob(j);
      if (j.status === "done") {
        api
          .listTasks(planId)
          .then((r) => setTasks(r.tasks))
          .catch(() => {});
      } else if (j.status === "error" && j.error && lastToastedErrorId.current !== j.id) {
        lastToastedErrorId.current = j.id;
        toast.error(j.error);
      }
    });
    return close;
  }, [planId, toast]);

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
      totalFeatures: payload?.features?.length ?? 0,
      error: null,
      steps: [],
    });
    try {
      await api.startGeneration(planId);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t.prd.tasksError);
      setJob(null);
    }
  }, [planId, isConfigured, setDrawerOpen, toast, t.home.byomMissing, t.prd.tasksError, payload?.features?.length]);

  // Auto-generate when opened from PrdStep with ?autostart=1 and zero existing tasks (wait for BYOM status!)
  useEffect(() => {
    if (autoStartedRef.current || !payload || !byomLoaded) return;
    if (search.get("autostart") === "1" && (payload.tasks?.length ?? 0) === 0) {
      autoStartedRef.current = true;
      setSearch({}, { replace: true });
      void startGeneration();
    }
  }, [payload, byomLoaded, search, setSearch, startGeneration]);

  const selectAgent = (id: CodingAgentId) => {
    setAgentId(id);
    try {
      localStorage.setItem(AGENT_STORAGE_KEY, id);
    } catch {
      /* ignore */
    }
  };

  const toggleContext7 = () => {
    setAutoContext7((prev) => {
      const next = !prev;
      try {
        localStorage.setItem(CONTEXT7_STORAGE_KEY, next ? "1" : "0");
      } catch {
        /* ignore */
      }
      return next;
    });
  };

  const changeTaskStatus = async (task: GeneratedTask, nextStatus: TaskStatus) => {
    if (task.status === nextStatus) return;
    const prevStatus = task.status;
    setTasks((prev) => prev.map((item) => (item.id === task.id ? { ...item, status: nextStatus } : item)));
    try {
      await api.updateSingleTaskStatus(task.id, nextStatus);
    } catch {
      setTasks((prev) => prev.map((item) => (item.id === task.id ? { ...item, status: prevStatus } : item)));
      toast.error("Failed to update task status");
    }
  };

  const featureById = useMemo(() => {
    const map = new Map<string, string>();
    for (const f of payload?.features ?? []) map.set(f.id, f.name);
    return map;
  }, [payload?.features]);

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

  const activeAgent = CODING_AGENTS.find((a) => a.id === agentId) ?? CODING_AGENTS[0];
  const origin = typeof window !== "undefined" ? window.location.origin : "http://localhost:8787";
  const connectedCli = buildConnectedCliCommand({
    agentId,
    planId,
    origin,
    includeContext7: autoContext7,
  });

  const copyText = async (text: string, message: string) => {
    await navigator.clipboard.writeText(text);
    toast.success(message);
  };

  const downloadTasksMd = () => {
    const content = buildBatchPrompt({
      tasks,
      featureById,
      planTitle: payload?.plan.title,
      techStack: payload?.plan.techStack,
      includeContext7: autoContext7,
      lang,
    });
    const blob = new Blob([content], { type: "text/markdown" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${(payload?.plan.title || "speckraf").toLowerCase().replace(/[^a-z0-9]+/g, "-")}-tasks.md`;
    a.click();
    URL.revokeObjectURL(url);
  };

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

  const generating = job?.status === "running";

  return (
    <div className="flex min-h-dvh flex-col bg-background">
      <TopBar
        breadcrumb={`${payload.plan.title || t.prd.untitled} / ${t.tasksPage.pageTitle}`}
        rightExtra={
          <Link
            to={`/plans/${planId}?step=5`}
            className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-border bg-card px-2.5 text-xs font-medium text-foreground hover:bg-accent"
          >
            <ArrowLeftIcon className="size-3.5" />
            <span className="hidden sm:inline">{t.tasksPage.backToPrd}</span>
          </Link>
        }
      />

      {/* Agent Handoff + Context7 Toolbar */}
      <section className="border-b border-border bg-surface/70 px-4 py-3.5 sm:px-6">
        <div className="mx-auto flex max-w-7xl flex-col gap-3">
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-2.5">
              <label className="flex items-center gap-2 text-xs font-semibold text-foreground">
                <TerminalIcon className="size-4 text-primary" />
                <span>{t.tasksPage.agentLabel}</span>
                <select
                  value={agentId}
                  onChange={(e) => selectAgent(e.target.value as CodingAgentId)}
                  className="h-8.5 cursor-pointer rounded-lg border border-border bg-card px-2.5 text-xs font-semibold text-foreground focus:border-primary focus:outline-none"
                >
                  {CODING_AGENTS.map((agent) => (
                    <option key={agent.id} value={agent.id}>
                      {agent.name}
                    </option>
                  ))}
                </select>
              </label>

              {/* Auto Context7 Toggle */}
              <button
                type="button"
                onClick={toggleContext7}
                aria-pressed={autoContext7}
                title={t.tasksPage.context7Hint}
                className={cn(
                  "inline-flex h-8.5 cursor-pointer items-center gap-2 rounded-lg border px-3 text-xs font-semibold transition-colors",
                  autoContext7
                    ? "border-primary/50 bg-primary/10 text-primary"
                    : "border-border bg-card text-muted-foreground hover:text-foreground",
                )}
              >
                <span className={cn("size-2 rounded-full", autoContext7 ? "bg-success" : "bg-border")} />
                <span>{t.tasksPage.context7Auto}</span>
              </button>

              <button
                type="button"
                onClick={() => setShowMcpSetup((v) => !v)}
                className="cursor-pointer text-xs font-medium text-muted-foreground hover:text-primary hover:underline"
              >
                {t.tasksPage.setupContext7Btn}
              </button>
            </div>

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
                          planTitle: payload.plan.title,
                          techStack: payload.plan.techStack,
                          includeContext7: autoContext7,
                          lang,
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

              <Button type="button" size="sm" variant="primary" onClick={startGeneration} disabled={generating}>
                <RefreshIcon className={cn("size-3.5", generating && "animate-spin")} />
                <span>{generating ? t.prd.generatingTasksBtn : t.tasksPage.regenerate}</span>
              </Button>
            </div>
          </div>

          {/* Expandable Context7 MCP & Connected CLI Info */}
          {showMcpSetup && (
            <div className="grid gap-3 rounded-xl border border-border bg-card p-4 md:grid-cols-2">
              <div className="space-y-2">
                <p className="text-xs font-semibold text-foreground">
                  {interpolate(t.tasksPage.mcpConfigTitle, { agent: activeAgent.name })}
                </p>
                <div className="flex items-center gap-2">
                  <code className="flex-1 overflow-x-auto rounded-lg border border-border bg-surface px-3 py-2 font-mono text-[11px] text-foreground">
                    {activeAgent.context7InstallCmd}
                  </code>
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() => copyText(activeAgent.context7InstallCmd, t.tasksPage.copiedCliToast)}
                  >
                    <CopyIcon className="size-3.5" />
                  </Button>
                </div>
                <p className="text-[11px] text-muted-foreground">{t.tasksPage.mcpJsonLabel}</p>
                <pre className="overflow-x-auto rounded-lg border border-border bg-surface p-2.5 font-mono text-[11px] text-foreground">
                  {CONTEXT7_MCP_JSON}
                </pre>
              </div>
              <div className="space-y-2">
                <p className="text-xs font-semibold text-foreground">{t.tasksPage.connectedCliTitle}</p>
                <p className="text-[11px] leading-relaxed text-muted-foreground">{t.tasksPage.connectedCliDesc}</p>
                <div className="flex items-start gap-2">
                  <code className="flex-1 overflow-x-auto rounded-lg border border-border bg-surface px-3 py-2 font-mono text-[11px] text-foreground">
                    {connectedCli}
                  </code>
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    onClick={() => copyText(connectedCli, t.tasksPage.copiedConnectedCliToast)}
                  >
                    <CopyIcon className="size-3.5" />
                  </Button>
                </div>
              </div>
            </div>
          )}

          {/* Live SSE Steps + Filters */}
          {(generating || tasks.length > 0) && (
            <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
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
                {(payload.features ?? []).map((f) => {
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

              <div className="inline-flex h-8 items-center rounded-lg border border-border bg-card p-0.5">
                {(["board", "list"] as const).map((mode) => (
                  <button
                    key={mode}
                    type="button"
                    onClick={() => setView(mode)}
                    className={cn(
                      "h-6.5 cursor-pointer rounded-md px-2.5 text-xs font-medium transition-colors",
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
      <main className="mx-auto w-full max-w-7xl flex-1 p-4 sm:p-6">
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
          <div className="mx-auto max-w-md rounded-2xl border border-dashed border-border bg-card p-8 text-center">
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
              agent={activeAgent}
              onStatusChange={changeTaskStatus}
              onCopyPrompt={(task) =>
                copyText(
                  buildTaskPrompt({
                    task,
                    featureName: task.featureId ? featureById.get(task.featureId) : null,
                    planTitle: payload.plan.title,
                    techStack: payload.plan.techStack,
                    includeContext7: autoContext7,
                    lang,
                    origin,
                  }),
                  t.tasksPage.copiedPromptToast,
                )
              }
              onCopyCli={(task) =>
                copyText(
                  buildTaskCliCommand({
                    agentId,
                    task,
                    featureName: task.featureId ? featureById.get(task.featureId) : null,
                    planTitle: payload.plan.title,
                    techStack: payload.plan.techStack,
                    includeContext7: autoContext7,
                    lang,
                    origin,
                  }),
                  t.tasksPage.copiedCliToast,
                )
              }
            />
            <KanbanColumn
              title={t.tasksPage.colInProgress}
              tone="in_progress"
              tasks={columns.inProgress}
              featureById={featureById}
              agent={activeAgent}
              onStatusChange={changeTaskStatus}
              onCopyPrompt={(task) =>
                copyText(
                  buildTaskPrompt({
                    task,
                    featureName: task.featureId ? featureById.get(task.featureId) : null,
                    planTitle: payload.plan.title,
                    techStack: payload.plan.techStack,
                    includeContext7: autoContext7,
                    lang,
                    origin,
                  }),
                  t.tasksPage.copiedPromptToast,
                )
              }
              onCopyCli={(task) =>
                copyText(
                  buildTaskCliCommand({
                    agentId,
                    task,
                    featureName: task.featureId ? featureById.get(task.featureId) : null,
                    planTitle: payload.plan.title,
                    techStack: payload.plan.techStack,
                    includeContext7: autoContext7,
                    lang,
                    origin,
                  }),
                  t.tasksPage.copiedCliToast,
                )
              }
            />
            <KanbanColumn
              title={t.tasksPage.colDone}
              tone="done"
              tasks={columns.done}
              featureById={featureById}
              agent={activeAgent}
              onStatusChange={changeTaskStatus}
              onCopyPrompt={(task) =>
                copyText(
                  buildTaskPrompt({
                    task,
                    featureName: task.featureId ? featureById.get(task.featureId) : null,
                    planTitle: payload.plan.title,
                    techStack: payload.plan.techStack,
                    includeContext7: autoContext7,
                    lang,
                    origin,
                  }),
                  t.tasksPage.copiedPromptToast,
                )
              }
              onCopyCli={(task) =>
                copyText(
                  buildTaskCliCommand({
                    agentId,
                    task,
                    featureName: task.featureId ? featureById.get(task.featureId) : null,
                    planTitle: payload.plan.title,
                    techStack: payload.plan.techStack,
                    includeContext7: autoContext7,
                    lang,
                    origin,
                  }),
                  t.tasksPage.copiedCliToast,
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
                agentName={activeAgent.name}
                onStatusChange={changeTaskStatus}
                onCopyPrompt={() =>
                  copyText(
                    buildTaskPrompt({
                      task,
                      featureName: task.featureId ? featureById.get(task.featureId) : null,
                      planTitle: payload.plan.title,
                      techStack: payload.plan.techStack,
                      includeContext7: autoContext7,
                      lang,
                      origin,
                    }),
                    t.tasksPage.copiedPromptToast,
                  )
                }
                onCopyCli={() =>
                  copyText(
                    buildTaskCliCommand({
                      agentId,
                      task,
                      featureName: task.featureId ? featureById.get(task.featureId) : null,
                      planTitle: payload.plan.title,
                      techStack: payload.plan.techStack,
                      includeContext7: autoContext7,
                      lang,
                      origin,
                    }),
                    t.tasksPage.copiedCliToast,
                  )
                }
              />
            ))}
          </div>
        )}
      </main>
    </div>
  );
}

function KanbanColumn({
  title,
  tone,
  tasks,
  featureById,
  agent,
  onStatusChange,
  onCopyPrompt,
  onCopyCli,
}: {
  title: string;
  tone: TaskStatus;
  tasks: GeneratedTask[];
  featureById: Map<string, string>;
  agent: { name: string };
  onStatusChange: (task: GeneratedTask, next: TaskStatus) => void;
  onCopyPrompt: (task: GeneratedTask) => void;
  onCopyCli: (task: GeneratedTask) => void;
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
            agentName={agent.name}
            onStatusChange={onStatusChange}
            onCopyPrompt={() => onCopyPrompt(task)}
            onCopyCli={() => onCopyCli(task)}
          />
        ))}
      </div>
    </section>
  );
}

function TaskCard({
  task,
  featureName,
  agentName,
  onStatusChange,
  onCopyPrompt,
  onCopyCli,
}: {
  task: GeneratedTask;
  featureName?: string;
  agentName: string;
  onStatusChange: (task: GeneratedTask, next: TaskStatus) => void;
  onCopyPrompt: () => void;
  onCopyCli: () => void;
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
              {opt.id === "done" && status === "done" ? <CheckIcon className="inline size-2.5 mr-0.5" /> : null}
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
        <button
          type="button"
          onClick={onCopyCli}
          title={`${t.tasksPage.copyTaskCli} (${agentName})`}
          className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-border bg-surface px-2 py-1 font-mono text-[11px] font-medium text-foreground transition-colors hover:border-primary/40 hover:text-primary"
        >
          <TerminalIcon className="size-3" />
          <span>{t.tasksPage.copyTaskCli}</span>
        </button>
      </div>
    </article>
  );
}
