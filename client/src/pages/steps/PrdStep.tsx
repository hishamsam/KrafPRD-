import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link } from "react-router-dom";
import {
  ArrowUpIcon,
  CopyIcon,
  DownloadIcon,
  EditIcon,
  ExternalLinkIcon,
  EyeIcon,
  ListTodoIcon,
  MessageIcon,
} from "../../components/Icons";
import { Markdown } from "../../components/Markdown";
import { TopBar } from "../../components/TopBar";
import { Button, Spinner } from "../../components/ui";
import { api } from "../../lib/api";
import { useByom } from "../../lib/byom";
import { cn } from "../../lib/cn";
import { interpolate, useI18n } from "../../lib/i18n";
import { useToast } from "../../lib/toast";
import type { ChatMessage } from "../../lib/types";
import { usePlan } from "../../state/plan-context";

type Turn = { role: "user" | "assistant"; text: string };

/** Step 5 — streamed PRD with outline, preview/edit, versions, chat revisions, and new-tab task handoff. */
export function PrdStep({ planId }: { planId: string }) {
  const { data, saveDocumentVersion, reviseWithChat, reload, updateLocal } = usePlan();
  const { t, formatDate } = useI18n();
  const { activeDisplayName } = useByom();
  const toast = useToast();

  const [content, setContent] = useState(data.plan.generatedPrd ?? "");
  const [streaming, setStreaming] = useState(false);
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

  /* --- initial generation --- */
  const generate = useCallback(async () => {
    setStreaming(true);
    setContent("");
    let full = "";
    try {
      await api.generatePrd(planId, (chunk) => {
        full += chunk;
        setContent(full);
      });
      const fresh = await api.getPlan(planId);
      updateLocal({ generatedPrd: fresh.plan.generatedPrd, title: fresh.plan.title, status: fresh.plan.status });
      setVersions(fresh.documents);
      setTurns(fresh.chatMessages.map((m: ChatMessage) => ({ role: m.role, text: m.content.map((c) => c.text).join("") })));
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t.prd.generateError);
    } finally {
      setStreaming(false);
    }
  }, [planId, toast, updateLocal, t.prd.generateError]);

  useEffect(() => {
    if (startedRef.current) return;
    startedRef.current = true;
    if (!data.plan.generatedPrd && data.plan.status !== "generating") generate();
  }, [data.plan.generatedPrd, data.plan.status, generate]);

  /* --- auto-scroll while streaming --- */
  useEffect(() => {
    if (!streaming && !revising) return;
    const el = scrollRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [content, streaming, revising]);

  const tasksCount = data.tasks?.length ?? 0;
  const tasksUrl = `/plans/${planId}/tasks${tasksCount === 0 ? "?autostart=1" : ""}`;

  const openTasksNewTab = () => {
    window.open(tasksUrl, "_blank", "noopener,noreferrer");
  };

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
    return content
      .split("\n")
      .filter((line) => /^##\s+/.test(line))
      .map((line) => line.replace(/^##\s+/, "").trim());
  }, [content]);

  const busy = streaming || revising;

  return (
    <div className="flex h-dvh min-w-0 flex-col overflow-hidden">
      <TopBar breadcrumb={data.plan.title || t.prd.untitled} />

      {/* Document Action Sub-Toolbar */}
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
          <Button type="button" size="sm" variant="primary" onClick={openTasksNewTab} disabled={!content || busy}>
            <ListTodoIcon className="size-3.5" />
            <span>{tasksCount > 0 ? interpolate(t.prd.openTasksTab, { count: tasksCount }) : t.prd.generateTasksBtn}</span>
            <ExternalLinkIcon className="size-3" />
          </Button>
          <Link
            to="/"
            className="ml-1 rounded-lg px-2.5 py-1.5 text-xs font-medium text-muted-foreground hover:bg-accent hover:text-foreground"
          >
            {t.nav.done}
          </Link>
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
        {/* Section Outline Rail (xl desktop) */}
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

        {/* Main PRD Document Canvas */}
        <div className="flex min-w-0 flex-1 flex-col overflow-hidden bg-background">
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
              <Button type="button" onClick={generate}>
                {t.prd.generateNow}
              </Button>
            </div>
          )}
        </div>

        {/* AI Revision Chat Panel */}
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
                sendChat();
              }}
            >
              <textarea
                value={chatInput}
                onChange={(e) => setChatInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    sendChat();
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
    </div>
  );
}
