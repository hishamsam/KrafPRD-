import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link, useSearchParams } from "react-router-dom";
import { FeatureGraph } from "../../components/FeatureGraph";
import { FeatureTreeEditor } from "../../components/FeatureTreeEditor";
import { FeatureViewToggle } from "../../components/FeatureViewToggle";
import {
  ArrowUpIcon,
  CopyIcon,
  DownloadIcon,
  EditIcon,
  ExternalLinkIcon,
  EyeIcon,
  FileTextIcon,
  ListTodoIcon,
  MessageIcon,
  RefreshIcon,
  TreeIcon,
} from "../../components/Icons";
import { JourneySteps } from "../../components/JourneySteps";
import { cleanPrdMarkdown, Markdown } from "../../components/Markdown";
import { TasksPanel } from "../../components/TasksPanel";
import { TopBar } from "../../components/TopBar";
import { Button, Spinner } from "../../components/ui";
import { api } from "../../lib/api";
import { useByom } from "../../lib/byom";
import { cn } from "../../lib/cn";
import { interpolate, useI18n } from "../../lib/i18n";
import { useToast } from "../../lib/toast";
import type { ChatMessage, GeneratedTask, Roadmap } from "../../lib/types";
import { usePlan } from "../../state/plan-context";

type Turn = { role: "user" | "assistant"; text: string };
type StudioTab = "prd" | "tree" | "tasks";

/** Step 5 — Post-PRD Studio with separated tabs for PRD Document, Editable Feature Tree, and Task List. */
export function PrdStep({ planId }: { planId: string }) {
  const {
    data,
    maxReachedStep,
    setStep,
    saveDocumentVersion,
    saveRoadmap,
    reviseWithChat,
    reload,
    updateLocal,
  } = usePlan();
  const { t, formatDate } = useI18n();
  const { activeDisplayName, loaded: byomLoaded } = useByom();
  const toast = useToast();
  const [search, setSearch] = useSearchParams();

  const rawTab = search.get("tab");
  const activeTab: StudioTab = rawTab === "tree" || rawTab === "tasks" ? rawTab : "prd";

  const switchTab = (tab: StudioTab) => {
    const next = new URLSearchParams(search);
    next.set("step", "5");
    if (tab === "prd") next.delete("tab");
    else next.set("tab", tab);
    setSearch(next, { replace: true });
  };

  const [content, setContent] = useState(data.plan.generatedPrd ?? "");
  const [streaming, setStreaming] = useState(false);
  const [generateError, setGenerateError] = useState<string | null>(null);
  const [revising, setRevising] = useState(false);
  const [mode, setMode] = useState<"preview" | "edit">("preview");
  const [versions, setVersions] = useState(data.plan.versions ?? []);
  const [versionIndex, setVersionIndex] = useState(0);
  const [showVersions, setShowVersions] = useState(false);
  const [turns, setTurns] = useState<Turn[]>(() =>
    (data.chatMessages ?? []).map((m) => ({ role: m.role, text: m.content.map((c) => c.text).join("") })),
  );
  const [chatInput, setChatInput] = useState("");
  const [chatOpen, setChatOpen] = useState(false);

  // Feature Tree state
  const [treeViewMode, setTreeViewMode] = useState<"tree" | "graph">("tree");
  const [treeSaveState, setTreeSaveState] = useState<"idle" | "saving" | "saved" | "error">("idle");
  const [treeEditedAfterPrd, setTreeEditedAfterPrd] = useState(false);
  const treeSaveTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Local tasks list synchronized with context reload/SSE
  const [tasksList, setTasksList] = useState<GeneratedTask[]>(data.tasks ?? []);
  const [autoStartTasks, setAutoStartTasks] = useState(false);

  const startedRef = useRef(false);
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (data.plan.generatedPrd) setContent(data.plan.generatedPrd);
  }, [data.plan.generatedPrd]);

  useEffect(() => {
    setVersions(data.plan.versions ?? []);
  }, [data.plan.versions]);

  useEffect(() => {
    setTurns((data.chatMessages ?? []).map((m) => ({ role: m.role, text: m.content.map((c) => c.text).join("") })));
  }, [data.chatMessages]);

  useEffect(() => {
    setTasksList(data.tasks ?? []);
  }, [data.tasks]);

  useEffect(
    () => () => {
      if (treeSaveTimer.current) clearTimeout(treeSaveTimer.current);
    },
    [],
  );

  /* --- initial generation --- */
  const generate = useCallback(async () => {
    setStreaming(true);
    setGenerateError(null);
    let full = "";
    let cleared = false;
    try {
      await api.generatePrd(planId, (chunk) => {
        if (!cleared) {
          cleared = true;
          full = chunk;
        } else {
          full += chunk;
        }
        setContent(full);
      });
      if (!full.trim()) {
        throw new Error(t.prd.generateError);
      }
      const fresh = await api.getPlan(planId);
      updateLocal({ generatedPrd: fresh.plan.generatedPrd, title: fresh.plan.title, status: fresh.plan.status });
      setVersions(fresh.documents);
      setTurns(fresh.chatMessages.map((m: ChatMessage) => ({ role: m.role, text: m.content.map((c) => c.text).join("") })));
      setTreeEditedAfterPrd(false);
    } catch (err) {
      const message = err instanceof Error ? err.message : t.prd.generateError;
      setGenerateError(message);
      toast.error(message);
    } finally {
      setStreaming(false);
    }
  }, [planId, toast, updateLocal, t.prd.generateError]);

  useEffect(() => {
    if (startedRef.current || !byomLoaded) return;
    startedRef.current = true;
    if (!data.plan.generatedPrd && data.plan.status !== "generating") void generate();
  }, [byomLoaded, data.plan.generatedPrd, data.plan.status, generate]);

  /* --- auto-scroll while streaming --- */
  useEffect(() => {
    if (!streaming && !revising) return;
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [content, streaming, revising]);

  const handleTreeChange = useCallback(
    (next: Roadmap) => {
      updateLocal({ roadmap: next, title: next.title });
      setTreeSaveState("saving");
      setTreeEditedAfterPrd(true);
      if (treeSaveTimer.current) clearTimeout(treeSaveTimer.current);
      treeSaveTimer.current = setTimeout(async () => {
        try {
          await saveRoadmap(next);
          setTreeSaveState("saved");
          setTimeout(() => setTreeSaveState((s) => (s === "saved" ? "idle" : s)), 2000);
        } catch {
          setTreeSaveState("error");
          toast.error(t.roadmap.saveTreeError);
        }
      }, 450);
    },
    [saveRoadmap, t.roadmap.saveTreeError, toast, updateLocal],
  );

  const taskCountByFeatureName = useMemo(() => {
    const featureNameById = new Map<string, string>();
    for (const f of data.features ?? []) {
      if (!f.parentId) featureNameById.set(f.id, f.name);
    }
    const counts = new Map<string, number>();
    for (const task of tasksList) {
      if (!task.featureId) continue;
      const fname = featureNameById.get(task.featureId);
      if (!fname) continue;
      counts.set(fname, (counts.get(fname) ?? 0) + 1);
    }
    return counts;
  }, [data.features, tasksList]);

  const sendChat = async () => {
    const text = chatInput.trim();
    if (!text || revising) return;
    const history: Turn[] = [...turns, { role: "user", text }];
    setTurns(history);
    setChatInput("");
    setRevising(true);
    let announced = false;
    try {
      await reviseWithChat(
        history.map((turn, i) => ({
          id: String(i),
          planId,
          role: turn.role,
          content: [{ type: "text", text: turn.text }],
          createdAt: "",
        })),
        {
          onDelta: (chunk) => {
            if (!announced) {
              setContent(chunk);
              announced = true;
            } else {
              setContent((prev) => prev + chunk);
            }
          },
          onFinish: (prd) => {
            setContent(prd);
            void reload();
          },
        },
      );
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t.prd.chatError);
      setTurns((prev) => prev.slice(0, -1));
    } finally {
      setRevising(false);
    }
  };

  const persistEdit = async () => {
    try {
      await saveDocumentVersion(content);
      toast.success(t.prd.savedToast);
      setMode("preview");
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t.prd.saveError);
    }
  };

  const download = () => {
    const blob = new Blob([content], { type: "text/markdown" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${(data.plan.title || "prd").toLowerCase().replace(/[^a-z0-9]+/g, "-")}.md`;
    a.click();
    URL.revokeObjectURL(url);
  };

  const copy = async () => {
    await navigator.clipboard.writeText(content);
    toast.success(t.prd.copiedToast);
  };

  const headings = useMemo(() => {
    let inFence = false;
    const out: string[] = [];
    for (const line of cleanPrdMarkdown(content).split("\n")) {
      if (/^```/.test(line.trim())) {
        inFence = !inFence;
        continue;
      }
      if (inFence) continue;
      const m = line.match(/^##\s+(.+)$/);
      if (!m) continue;
      const clean = m[1]
        .replace(/[*_`]/g, "")
        .replace(/\[([^\]]+)\]\([^)]+\)/g, "$1")
        .trim();
      if (clean) out.push(clean);
    }
    return out;
  }, [content]);

  const busy = streaming || revising;
  const roadmap = data.plan.roadmap;
  const featuresCount = roadmap?.features?.length ?? 0;
  const tasksCount = tasksList.length;

  return (
    <div className="flex h-dvh min-w-0 flex-col overflow-hidden">
      <TopBar
        breadcrumb={data.plan.title || t.prd.untitled}
        center={<JourneySteps active="studio" maxReachedStep={maxReachedStep} onSelectStep={setStep} />}
        rightExtra={
          <Link
            to="/"
            className="rounded-lg px-2.5 py-1.5 text-xs font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
          >
            {t.nav.done}
          </Link>
        }
      />

      {/* Separated Post-PRD Workspace Tab Bar */}
      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-border bg-surface/75 px-3 pt-2 sm:px-5">
        <div role="tablist" aria-label={t.prd.untitled} className="flex items-center gap-1 overflow-x-auto">
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "prd"}
            onClick={() => switchTab("prd")}
            className={cn(
              "inline-flex cursor-pointer items-center gap-2 border-b-2 px-3 py-2 text-xs font-semibold whitespace-nowrap transition-colors",
              activeTab === "prd"
                ? "border-primary text-primary"
                : "border-transparent text-muted-foreground hover:text-foreground",
            )}
          >
            <FileTextIcon className="size-3.5" />
            <span>{t.prd.tabPrd}</span>
            {versions.length > 0 && (
              <span className="rounded bg-card px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">
                v{versions[0]?.version ?? versions.length}
              </span>
            )}
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "tree"}
            onClick={() => switchTab("tree")}
            className={cn(
              "inline-flex cursor-pointer items-center gap-2 border-b-2 px-3 py-2 text-xs font-semibold whitespace-nowrap transition-colors",
              activeTab === "tree"
                ? "border-primary text-primary"
                : "border-transparent text-muted-foreground hover:text-foreground",
            )}
          >
            <TreeIcon className="size-3.5" />
            <span>{t.prd.tabTree}</span>
            <span className="rounded bg-card px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground tabular-nums">
              {featuresCount}
            </span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === "tasks"}
            onClick={() => switchTab("tasks")}
            className={cn(
              "inline-flex cursor-pointer items-center gap-2 border-b-2 px-3 py-2 text-xs font-semibold whitespace-nowrap transition-colors",
              activeTab === "tasks"
                ? "border-primary text-primary"
                : "border-transparent text-muted-foreground hover:text-foreground",
            )}
          >
            <ListTodoIcon className="size-3.5" />
            <span>{t.prd.tabTasks}</span>
            <span className="rounded bg-card px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground tabular-nums">
              {tasksCount}
            </span>
          </button>
        </div>

        {/* Context-specific right actions per active tab */}
        {activeTab === "tree" && (
          <div className="mb-1.5 flex items-center gap-2">
            <FeatureViewToggle value={treeViewMode} onChange={setTreeViewMode} />
          </div>
        )}

        {activeTab === "tasks" && (
          <div className="mb-1.5 flex items-center gap-2">
            <a
              href={`/plans/${planId}/tasks`}
              target="_blank"
              rel="noopener noreferrer"
              className="inline-flex h-8 items-center gap-1.5 rounded-lg border border-border bg-card px-2.5 text-xs font-medium text-muted-foreground hover:text-foreground"
            >
              <ExternalLinkIcon className="size-3.5" />
              <span className="hidden sm:inline">{t.prd.openTasksWindow}</span>
            </a>
          </div>
        )}
      </div>

      {/* TAB 1: PRD DOCUMENT */}
      {activeTab === "prd" && (
        <>
          <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-border bg-card px-3 py-2 sm:px-5">
            <div className="flex flex-wrap items-center gap-1.5">
              {content && !busy && (
                <Button type="button" size="sm" variant="outline" onClick={() => setShowVersions((v) => !v)}>
                  {interpolate(t.prd.versionsBtn, { n: versions.length || 1 })}
                </Button>
              )}
              {content && !busy && (
                <>
                  <Button type="button" size="sm" variant="ghost" onClick={download} title={t.prd.downloadMd}>
                    <DownloadIcon className="size-3.5" />
                    <span>{t.prd.downloadMd}</span>
                  </Button>
                  <Button type="button" size="sm" variant="ghost" onClick={copy}>
                    <CopyIcon className="size-3.5" />
                    <span>{t.prd.copyBtn}</span>
                  </Button>
                </>
              )}
              {content && !busy && (
                <Button
                  type="button"
                  size="sm"
                  variant={mode === "edit" ? "primary" : "outline"}
                  onClick={() => (mode === "edit" ? persistEdit() : setMode("edit"))}
                  disabled={streaming}
                >
                  {mode === "edit" ? <EyeIcon className="size-3.5" /> : <EditIcon className="size-3.5" />}
                  <span>{mode === "edit" ? t.prd.finishEditBtn : t.prd.editBtn}</span>
                </Button>
              )}
              {content && !busy && (
                <Button type="button" size="sm" variant="ghost" onClick={generate}>
                  <RefreshIcon className="size-3.5" />
                  <span className="hidden sm:inline">{t.prd.regeneratePrdBtn}</span>
                </Button>
              )}
            </div>

            <div className="flex items-center gap-1.5 sm:gap-2">
              <Button
                type="button"
                size="sm"
                variant={chatOpen ? "secondary" : "outline"}
                onClick={() => setChatOpen((v) => !v)}
                disabled={!content}
              >
                <MessageIcon className="size-3.5" />
                <span>{t.prd.reviseBtn}</span>
              </Button>
              <Button
                type="button"
                size="sm"
                variant="primary"
                onClick={() => {
                  if (tasksCount === 0) setAutoStartTasks(true);
                  switchTab("tasks");
                }}
                disabled={!content || busy}
              >
                <ListTodoIcon className="size-3.5" />
                <span>{tasksCount > 0 ? interpolate(t.prd.openTasksTab, { count: tasksCount }) : t.prd.generateTasksBtn}</span>
              </Button>
            </div>
          </div>

          {showVersions && versions.length > 0 && (
            <div className="flex shrink-0 items-center gap-2 overflow-x-auto border-b border-border bg-surface/60 px-4 py-2">
              <span className="text-xs font-medium text-muted-foreground">{t.prd.versionsLabel}</span>
              {versions.map((v, i) => (
                <button
                  key={v.id}
                  type="button"
                  onClick={() => {
                    setVersionIndex(i);
                    setContent(v.content);
                  }}
                  className={cn(
                    "shrink-0 cursor-pointer rounded-md border px-2.5 py-1 font-mono text-xs transition-colors",
                    versionIndex === i
                      ? "border-primary bg-primary/10 font-semibold text-primary"
                      : "border-border bg-card text-muted-foreground hover:text-foreground",
                  )}
                >
                  v{v.version} · {formatDate(v.createdAt)}
                </button>
              ))}
            </div>
          )}

          <div className="flex min-h-0 flex-1 overflow-hidden">
            {headings.length > 0 && mode === "preview" && (
              <aside className="scrollbar-custom hidden w-60 shrink-0 overflow-y-auto border-r border-border bg-surface/50 p-4 xl:block">
                <p className="mb-3 text-[11px] font-semibold uppercase tracking-wider text-muted-foreground">{t.prd.outlineTitle}</p>
                <ul className="space-y-1">
                  {headings.map((h, i) => (
                    <li key={`${h}-${i}`}>
                      <button
                        type="button"
                        onClick={() => {
                          const el = Array.from(scrollRef.current?.querySelectorAll("h2") ?? []).find(
                            (node) => node.textContent?.trim() === h,
                          );
                          el?.scrollIntoView({ behavior: "smooth", block: "start" });
                        }}
                        className="w-full cursor-pointer truncate rounded-md px-2 py-1 text-left text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground"
                      >
                        {h}
                      </button>
                    </li>
                  ))}
                </ul>
              </aside>
            )}

            <div className="flex min-w-0 flex-1 flex-col overflow-hidden bg-background">
              {generateError && content && !streaming && (
                <div className="flex shrink-0 items-center justify-between gap-3 border-b border-destructive/40 bg-destructive/10 px-5 py-2.5 text-sm text-destructive">
                  <span>{generateError}</span>
                  <Button type="button" variant="outline" size="sm" onClick={generate}>
                    {t.roadmap.retry}
                  </Button>
                </div>
              )}
              {!content && streaming ? (
                <div className="scrollbar-custom flex-1 overflow-y-auto p-6 sm:p-10">
                  <div className="mx-auto max-w-3xl space-y-4">
                    <div className="flex items-center gap-2 text-sm font-medium text-muted-foreground">
                      <Spinner className="size-4 text-primary" />
                      <span>{t.prd.generatingPrd}</span>
                    </div>
                    <div className="space-y-3">
                      <div className="h-6 w-2/3 animate-pulse rounded bg-surface" />
                      <div className="h-4 w-full animate-pulse rounded bg-surface" />
                      <div className="h-4 w-5/6 animate-pulse rounded bg-surface" />
                    </div>
                  </div>
                </div>
              ) : content ? (
                <div ref={scrollRef} className="scrollbar-custom flex-1 overflow-y-auto">
                  <div className="mx-auto max-w-3xl px-5 py-7 sm:px-10 sm:py-10">
                    {mode === "edit" ? (
                      <textarea
                        value={content}
                        onChange={(e) => setContent(e.target.value)}
                        spellCheck={false}
                        className="min-h-[68vh] w-full resize-none rounded-xl border border-border bg-card p-5 font-mono text-sm leading-relaxed text-foreground focus:border-primary focus:outline-none"
                      />
                    ) : (
                      <article>
                        <Markdown content={content} />
                        {(streaming || revising) && (
                          <span className="ml-1 inline-block h-4 w-2 animate-pulse rounded-xs bg-primary align-middle" />
                        )}
                      </article>
                    )}
                  </div>
                </div>
              ) : (
                <div className="flex h-full flex-col items-center justify-center gap-3 p-6 text-center">
                  <p className="text-sm text-muted-foreground">{t.prd.emptyPrd}</p>
                  {generateError && (
                    <p className="max-w-lg rounded-xl border border-destructive/40 bg-destructive/10 px-4 py-2.5 text-xs text-destructive">
                      {generateError}
                    </p>
                  )}
                  <Button type="button" onClick={generate}>
                    {t.prd.generateNow}
                  </Button>
                </div>
              )}
            </div>

            {chatOpen && (
              <aside className="flex h-[45vh] shrink-0 flex-col border-t border-border bg-card lg:h-auto lg:w-[380px] lg:border-l lg:border-t-0">
                <div className="flex items-center justify-between border-b border-border bg-surface px-4 py-3">
                  <div>
                    <p className="text-sm font-semibold text-foreground">{t.prd.chatTitle}</p>
                    <p className="text-xs text-muted-foreground">{t.prd.chatSubtitle}</p>
                  </div>
                  <span className="rounded border border-border bg-card px-2 py-0.5 font-mono text-[10px] text-muted-foreground">
                    {activeDisplayName}
                  </span>
                </div>
                <div className="scrollbar-custom flex-1 space-y-3 overflow-y-auto p-3.5">
                  {turns.length === 0 && <p className="py-6 text-center text-xs leading-relaxed text-muted-foreground">{t.prd.chatEmpty}</p>}
                  {turns.map((turn, i) => (
                    <div
                      key={i}
                      className={cn(
                        "max-w-[88%] rounded-xl px-3.5 py-2.5 text-sm leading-relaxed",
                        turn.role === "user"
                          ? "ml-auto bg-primary text-primary-foreground"
                          : "border border-border bg-surface text-foreground",
                      )}
                    >
                      {turn.text}
                    </div>
                  ))}
                  {revising && <p className="animate-pulse text-xs text-muted-foreground">{t.prd.chatUpdating}</p>}
                </div>
                <form
                  className="flex items-end gap-2 border-t border-border bg-surface/50 p-3"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void sendChat();
                  }}
                >
                  <textarea
                    value={chatInput}
                    onChange={(e) => setChatInput(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && !e.shiftKey) {
                        e.preventDefault();
                        void sendChat();
                      }
                    }}
                    rows={1}
                    placeholder={t.prd.chatPlaceholder}
                    disabled={revising}
                    className="max-h-32 min-h-9.5 flex-1 resize-none rounded-lg border border-border bg-background px-3 py-2 text-sm text-foreground focus:border-primary focus:outline-none"
                  />
                  <Button type="submit" size="icon" disabled={!chatInput.trim() || revising} aria-label={t.prd.chatSendAria}>
                    <ArrowUpIcon className="size-4" />
                  </Button>
                </form>
              </aside>
            )}
          </div>
        </>
      )}

      {/* TAB 2: FEATURE TREE (SEPARATE TAB) */}
      {activeTab === "tree" && (
        <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-background">
          {treeEditedAfterPrd && (
            <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b border-primary/25 bg-primary/8 px-4 py-2 text-xs text-foreground sm:px-6">
              <span>{t.prd.treeStaleNotice}</span>
              <div className="flex items-center gap-2">
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  onClick={() => {
                    switchTab("prd");
                    void generate();
                  }}
                >
                  {t.prd.syncPrdBtn}
                </Button>
                <Button type="button" size="sm" variant="primary" onClick={() => switchTab("tasks")}>
                  {t.prd.tabTasks}
                </Button>
              </div>
            </div>
          )}

          {!roadmap ? (
            <div className="flex h-full items-center justify-center p-8 text-sm text-muted-foreground">
              {t.roadmap.emptyTree}
            </div>
          ) : treeViewMode === "tree" ? (
            <FeatureTreeEditor
              roadmap={roadmap}
              onChange={handleTreeChange}
              saveState={treeSaveState}
              taskCountByFeatureName={taskCountByFeatureName}
            />
          ) : (
            <FeatureGraph
              title={roadmap.title}
              features={roadmap.features}
              subFeatures={roadmap.subFeatures}
              generating={false}
              view="graph"
            />
          )}
        </div>
      )}

      {/* TAB 3: TASK LIST (SEPARATE TAB) */}
      {activeTab === "tasks" && (
        <TasksPanel
          planId={planId}
          planTitle={data.plan.title}
          techStack={data.plan.techStack}
          roadmap={roadmap}
          prdContent={content}
          features={data.features ?? []}
          tasks={tasksList}
          autoStartIfEmpty={autoStartTasks}
          onTasksChange={(next) => {
            setAutoStartTasks(false);
            setTasksList(next);
          }}
        />
      )}
    </div>
  );
}
