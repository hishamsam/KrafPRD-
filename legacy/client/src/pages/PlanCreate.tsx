import { useEffect, useRef, useState } from "react";
import { useNavigate } from "react-router-dom";
import { api } from "../lib/api";
import { useByom } from "../lib/byom";
import { interpolate, useI18n } from "../lib/i18n";
import { useToast } from "../lib/toast";
import { cn } from "../lib/cn";
import type { Plan } from "../lib/types";
import { ArrowRightIcon, ArrowUpIcon, CloseIcon, CpuIcon, PaperclipIcon, TrashIcon } from "../components/Icons";
import { PlansHistory, StatusBadge } from "../components/PlansHistory";
import { TopBar } from "../components/TopBar";
import { Button, Spinner } from "../components/ui";

const MIN_CHARS = 20;
const MAX_CHARS = 8000;
const DRAFT_KEY = "speckraf_plan_draft";

export function PlanCreate() {
  const navigate = useNavigate();
  const toast = useToast();
  const { lang, setLang, t, formatDate } = useI18n();
  const { isConfigured, activeDisplayName, setDrawerOpen } = useByom();

  const [idea, setIdea] = useState("");
  const [attachments, setAttachments] = useState<{ fileName: string; mimeType: string; text: string }[]>([]);
  const [busy, setBusy] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [recentPlans, setRecentPlans] = useState<Plan[]>([]);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const loadPlans = () => {
    api
      .listPlans()
      .then(({ plans }) => setRecentPlans(plans))
      .catch(() => setRecentPlans([]));
  };

  useEffect(() => {
    try {
      const saved = localStorage.getItem(DRAFT_KEY);
      if (saved) {
        const draft = JSON.parse(saved);
        if (draft.idea) setIdea(draft.idea);
      }
    } catch {
      /* ignore */
    }
    loadPlans();
  }, []);

  useEffect(() => {
    const el = textareaRef.current;
    if (el) {
      el.style.height = "auto";
      el.style.height = `${Math.min(el.scrollHeight, 260)}px`;
    }
  }, [idea]);

  const persistDraft = (nextIdea: string) => {
    try {
      localStorage.setItem(DRAFT_KEY, JSON.stringify({ idea: nextIdea }));
    } catch {
      /* ignore */
    }
  };

  const handleFilesSelected = async (files: FileList | null) => {
    if (!files?.length) return;
    const loaded: { fileName: string; mimeType: string; text: string }[] = [];
    for (const file of Array.from(files).slice(0, 5)) {
      if (file.size > 200 * 1024) {
        toast.error(`${file.name}: ${t.home.attachTooLarge}`);
        continue;
      }
      const text = await file.text();
      loaded.push({ fileName: file.name, mimeType: file.type || "text/plain", text });
    }
    if (loaded.length) {
      setAttachments((prev) => [...prev, ...loaded].slice(0, 5));
    }
    if (fileInputRef.current) fileInputRef.current.value = "";
  };

  const valid = idea.trim().length >= MIN_CHARS && !busy;

  const submit = async () => {
    if (!valid) return;
    if (!isConfigured) {
      setDrawerOpen(true);
      toast.info(t.home.byomMissing);
      return;
    }
    setBusy(true);
    try {
      const { planId } = await api.createPlan({ idea, language: lang });
      for (const att of attachments) {
        await api.uploadAttachment(planId, att).catch(() => {});
      }
      localStorage.removeItem(DRAFT_KEY);
      navigate(`/plans/${planId}?step=2`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : t.home.createError);
      setBusy(false);
    }
  };

  const deleteRecent = async (id: string) => {
    try {
      await api.deletePlan(id);
      setRecentPlans((prev) => prev.filter((p) => p.id !== id));
    } catch (err) {
      toast.error(err instanceof Error ? err.message : "Error");
    }
  };

  return (
    <div className="flex min-h-dvh flex-col">
      <TopBar onOpenHistory={() => setHistoryOpen(true)} />

      <main className="mx-auto flex w-full max-w-3xl flex-1 flex-col justify-center px-4 py-10 sm:px-6 sm:py-14">
        <div className="space-y-7">
          {/* Hero Task Prompt */}
          <div className="space-y-2.5 text-center">
            <h1 className="text-3xl font-bold tracking-tight text-foreground sm:text-4xl [text-wrap:balance]">
              {t.home.heading}
            </h1>
            <p className="mx-auto max-w-xl text-sm leading-relaxed text-muted-foreground sm:text-base [text-wrap:pretty]">
              {t.home.subtitle}
            </p>
          </div>

          {/* Inline BYOM Readiness Strip */}
          <div
            className={cn(
              "flex flex-wrap items-center justify-between gap-3 rounded-xl border px-4 py-2.5 text-xs",
              isConfigured
                ? "border-border bg-surface/75 text-foreground"
                : "border-warning/50 bg-warning/10 text-foreground",
            )}
          >
            <div className="flex min-w-0 items-center gap-2">
              <span className={cn("size-2 shrink-0 rounded-full", isConfigured ? "bg-success" : "bg-warning")} />
              <CpuIcon className="size-3.5 shrink-0 text-muted-foreground" />
              {isConfigured ? (
                <span className="truncate">
                  <span className="text-muted-foreground">{t.home.byomReady} </span>
                  <span className="font-mono font-semibold text-foreground">{activeDisplayName}</span>
                </span>
              ) : (
                <span className="text-foreground">{t.home.byomMissing}</span>
              )}
            </div>
            <button
              type="button"
              onClick={() => setDrawerOpen(true)}
              className="cursor-pointer font-semibold text-primary hover:underline"
            >
              {t.home.byomConfigureBtn}
            </button>
          </div>

          {/* Idea Composer Card */}
          <div
            className={cn(
              "rounded-2xl border bg-card transition-colors",
              "border-border focus-within:border-primary/60",
            )}
          >
            <textarea
              ref={textareaRef}
              value={idea}
              disabled={busy}
              onChange={(e) => {
                const next = e.target.value.slice(0, MAX_CHARS);
                setIdea(next);
                persistDraft(next);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey) {
                  e.preventDefault();
                  submit();
                }
              }}
              placeholder={t.home.placeholder}
              className="min-h-[150px] w-full resize-none bg-transparent px-4 pt-4 pb-2 text-base leading-relaxed text-foreground placeholder:text-muted-foreground/70 focus:outline-none"
            />
            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/70 px-3.5 py-2.5">
              <div className="flex flex-wrap items-center gap-3">
                <label className="flex items-center gap-1.5 text-xs text-muted-foreground">
                  <span>{t.home.outputLangLabel}</span>
                  <select
                    value={lang}
                    disabled={busy}
                    onChange={(e) => setLang(e.target.value as "ms" | "en")}
                    className="cursor-pointer rounded-md border border-border bg-surface px-2 py-1 text-xs font-medium text-foreground focus:border-primary focus:outline-none"
                  >
                    <option value="ms">Bahasa Melayu</option>
                    <option value="en">English</option>
                  </select>
                </label>
                <input
                  ref={fileInputRef}
                  type="file"
                  accept=".txt,.md,.markdown,.json,.csv"
                  multiple
                  className="hidden"
                  onChange={(e) => void handleFilesSelected(e.target.files)}
                />
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => fileInputRef.current?.click()}
                  title={t.home.attachHint}
                  className="inline-flex cursor-pointer items-center gap-1.5 rounded-md border border-border bg-surface px-2.5 py-1 text-xs font-medium text-muted-foreground transition-colors hover:border-primary/40 hover:text-foreground"
                >
                  <PaperclipIcon className="size-3.5" />
                  <span>{t.home.attachBtn}</span>
                </button>
                <span
                  className={cn(
                    "text-xs tabular-nums",
                    idea.length > 0 && idea.length < MIN_CHARS ? "font-medium text-destructive" : "text-muted-foreground",
                  )}
                >
                  {idea.length > 0 && idea.length < MIN_CHARS
                    ? interpolate(t.home.minCharsHint, { min: MIN_CHARS })
                    : `${idea.length} / ${MAX_CHARS}`}
                </span>
              </div>
              <Button onClick={submit} disabled={!valid} size="icon" aria-label={t.home.submitAria}>
                {busy ? <Spinner className="size-4" /> : <ArrowUpIcon className="size-4" />}
              </Button>
            </div>
            {attachments.length > 0 && (
              <div className="flex flex-wrap items-center gap-2 border-t border-border/60 bg-surface/40 px-3.5 py-2">
                {attachments.map((att, idx) => (
                  <span
                    key={`${att.fileName}-${idx}`}
                    className="inline-flex items-center gap-1.5 rounded-md border border-border bg-card px-2 py-1 font-mono text-[11px] text-foreground"
                  >
                    <PaperclipIcon className="size-3 text-muted-foreground" />
                    <span className="max-w-[160px] truncate">{att.fileName}</span>
                    <button
                      type="button"
                      onClick={() => setAttachments((prev) => prev.filter((_, i) => i !== idx))}
                      aria-label={t.home.attachRemove}
                      className="cursor-pointer text-muted-foreground hover:text-destructive"
                    >
                      <CloseIcon className="size-3" />
                    </button>
                  </span>
                ))}
              </div>
            )}
          </div>

          {/* Starter Idea Templates */}
          <div className="flex flex-wrap items-center justify-center gap-2">
            <span className="text-xs text-muted-foreground">{t.home.startersTitle}:</span>
            {t.home.starters.map((s) => (
              <button
                key={s.label}
                type="button"
                onClick={() => {
                  setIdea(s.idea);
                  persistDraft(s.idea);
                  textareaRef.current?.focus();
                }}
                className="cursor-pointer rounded-full border border-border bg-surface px-3 py-1 text-xs font-medium text-foreground transition-colors hover:border-primary/45 hover:bg-card"
              >
                {s.label}
              </button>
            ))}
          </div>

          {/* Inline Recent Plans */}
          {recentPlans.length > 0 && (
            <section className="space-y-3 pt-2">
              <div className="flex items-center justify-between">
                <h2 className="text-xs font-semibold uppercase tracking-wider text-muted-foreground">
                  {t.home.recentTitle} · <span className="tabular-nums">{recentPlans.length}</span>
                </h2>
                {recentPlans.length > 3 && (
                  <button
                    type="button"
                    onClick={() => setHistoryOpen(true)}
                    className="cursor-pointer text-xs font-medium text-primary hover:underline"
                  >
                    {t.home.viewAllHistory}
                  </button>
                )}
              </div>
              <div className="divide-y divide-border overflow-hidden rounded-xl border border-border bg-card">
                {recentPlans.slice(0, 4).map((p) => (
                  <div key={p.id} className="group flex items-center justify-between gap-3 px-4 py-3 transition-colors hover:bg-surface/60">
                    <button
                      type="button"
                      onClick={() => navigate(`/plans/${p.id}?step=${Math.max(2, Math.min(5, p.step ?? 2))}`)}
                      className="flex min-w-0 flex-1 cursor-pointer flex-col items-start gap-1 text-left"
                    >
                      <span className="line-clamp-1 text-sm font-semibold text-foreground">{p.title || p.idea}</span>
                      <span className="flex flex-wrap items-center gap-2 text-[11px] text-muted-foreground tabular-nums">
                        <StatusBadge status={p.status} />
                        <span className="rounded bg-surface px-1.5 py-0.5 font-mono text-[10px]">
                          {p.language === "en" ? "EN" : "BM"}
                        </span>
                        {p.modelName && <span className="font-mono text-[10px]">{p.modelName}</span>}
                        <span>{formatDate(p.updatedAt)}</span>
                      </span>
                    </button>
                    <div className="flex items-center gap-1">
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon"
                        onClick={() => deleteRecent(p.id)}
                        className="size-8 text-muted-foreground opacity-60 hover:text-destructive group-hover:opacity-100"
                        aria-label={t.history.deleteAria}
                      >
                        <TrashIcon className="size-3.5" />
                      </Button>
                      <button
                        type="button"
                        onClick={() => navigate(`/plans/${p.id}?step=${Math.max(2, Math.min(5, p.step ?? 2))}`)}
                        className="cursor-pointer rounded-lg p-1.5 text-muted-foreground hover:text-primary"
                        aria-label={t.nav.next}
                      >
                        <ArrowRightIcon className="size-4" />
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </section>
          )}
        </div>
      </main>

      <PlansHistory open={historyOpen} onOpenChange={setHistoryOpen} />
    </div>
  );
}
