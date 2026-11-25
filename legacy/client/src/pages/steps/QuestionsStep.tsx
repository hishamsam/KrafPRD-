import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { CloseIcon, RefreshIcon } from "../../components/Icons";
import { StepShell } from "../../components/StepShell";
import { Button, Spinner } from "../../components/ui";
import { api } from "../../lib/api";
import { useByom } from "../../lib/byom";
import { cn } from "../../lib/cn";
import { useI18n } from "../../lib/i18n";
import { useToast } from "../../lib/toast";
import type { Question } from "../../lib/types";
import { usePlan } from "../../state/plan-context";

const CUSTOM = "__custom:";
const SKIPPED = "__skipped";

function isAnswered(value: string | string[] | undefined): boolean {
  if (value === undefined || value === null) return false;
  if (value === SKIPPED) return true;
  if (Array.isArray(value)) {
    if (value.includes(SKIPPED)) return true;
    return value.some((v) => (v.startsWith(CUSTOM) ? v.slice(CUSTOM.length).trim().length > 0 : v.trim().length > 0));
  }
  return value.startsWith(CUSTOM) ? value.slice(CUSTOM.length).trim().length > 0 : value.trim().length > 0;
}

/** Step 2 — context-aware discovery questions with category badges, rationale, and auto-save. */
export function QuestionsStep() {
  const { data, save, nextStep, setQuestionAnswer, updateLocal } = usePlan();
  const { t } = useI18n();
  const { loaded: byomLoaded, isConfigured, setDrawerOpen } = useByom();
  const toast = useToast();

  const questions = data.plan.questionAnswers.questions ?? [];
  const answers = data.plan.questionAnswers.answers ?? {};

  const [generating, setGenerating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saveState, setSaveState] = useState<"idle" | "saving" | "saved" | "error">("idle");

  const ranAutoGenerate = useRef(false);
  const lastSaved = useRef(JSON.stringify({ questions, answers }));
  const firstRun = useRef(true);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const saveRef = useRef<() => void>(() => {});

  const generateQuestions = useCallback(async () => {
    if (!isConfigured) {
      setDrawerOpen(true);
      toast.info(t.home.byomMissing);
      return;
    }
    setGenerating(true);
    setError(null);
    try {
      const { questions: nextQuestions } = await api.generateQuestions(data.plan.id);
      const nextPayload = { questions: nextQuestions, answers: {} };
      updateLocal({ questionAnswers: nextPayload });
      lastSaved.current = JSON.stringify(nextPayload);
    } catch (err) {
      const msg = err instanceof Error ? err.message : t.tech.generateQuestionsError;
      setError(msg);
      toast.error(msg);
    } finally {
      setGenerating(false);
    }
  }, [data.plan.id, isConfigured, setDrawerOpen, toast, t.home.byomMissing, t.tech.generateQuestionsError, updateLocal]);

  useEffect(() => {
    if (ranAutoGenerate.current || !byomLoaded) return;
    if (questions.length === 0) {
      ranAutoGenerate.current = true;
      void generateQuestions();
    } else {
      ranAutoGenerate.current = true;
    }
  }, [byomLoaded, questions.length, generateQuestions]);

  const answeredCount = useMemo(() => questions.filter((q) => isAnswered(answers[q.id])).length, [questions, answers]);
  const allAnswered = questions.length > 0 && answeredCount === questions.length;

  const persist = useCallback(async () => {
    if (questions.length === 0) return;
    const snapshot = JSON.stringify({ questions, answers });
    if (snapshot === lastSaved.current) return;
    setSaveState("saving");
    try {
      await save({ questionAnswers: { questions, answers } });
      lastSaved.current = JSON.stringify({ questions, answers });
      setSaveState("saved");
      setTimeout(() => setSaveState((s) => (s === "saved" ? "idle" : s)), 2000);
    } catch {
      setSaveState("error");
    }
  }, [answers, questions, save]);

  saveRef.current = persist;

  useEffect(() => {
    if (firstRun.current) {
      firstRun.current = false;
      return;
    }
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => saveRef.current(), 1000);
    return () => {
      if (timer.current) clearTimeout(timer.current);
    };
  }, [answers]);

  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
      saveRef.current();
    },
    [],
  );

  const submit = async () => {
    if (busy || generating || questions.length === 0) return;
    setError(null);
    setBusy(true);
    try {
      await save({
        questionAnswers: { questions, answers },
        step: Math.max(3, data.plan.step ?? 3),
      });
      lastSaved.current = JSON.stringify({ questions, answers });
      nextStep();
    } catch (err) {
      setError(err instanceof Error ? err.message : t.questions.saveAnswersError);
      setBusy(false);
    }
  };

  return (
    <StepShell
      active="discovery"
      showBack={false}
      nextLabel={
        busy ? (
          <span className="inline-flex items-center gap-2">
            <Spinner className="size-4" />
            {t.questions.processing}
          </span>
        ) : (
          t.questions.nextAction
        )
      }
      onNext={submit}
      nextDisabled={generating || !allAnswered || busy}
      backDisabled={busy || generating}
    >
      <div className="space-y-6">
        {error && (
          <div className="flex items-center justify-between gap-3 rounded-xl border border-destructive/40 bg-destructive/10 p-3.5 text-sm text-destructive">
            <span>{error}</span>
            <Button type="button" size="sm" variant="outline" onClick={generateQuestions} disabled={generating}>
              {t.questions.retry}
            </Button>
          </div>
        )}

        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 className="text-2xl font-bold tracking-tight text-foreground sm:text-3xl">{t.questions.title}</h1>
            <p className="mt-2 text-sm leading-relaxed text-muted-foreground sm:text-base">{t.questions.subtitle}</p>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            {saveState === "saving" && <span className="text-xs text-muted-foreground">{t.questions.saving}</span>}
            {saveState === "saved" && <span className="text-xs font-medium text-success">{t.questions.saved}</span>}
            {saveState === "error" && <span className="text-xs font-medium text-destructive">{t.questions.saveError}</span>}
            {questions.length > 0 && (
              <span
                className={cn(
                  "rounded-md border px-2 py-0.5 font-mono text-xs font-semibold tabular-nums",
                  allAnswered ? "border-success/40 bg-success/10 text-success" : "border-border bg-surface text-muted-foreground",
                )}
              >
                {answeredCount}/{questions.length}
              </span>
            )}
            <Button type="button" size="sm" variant="outline" onClick={generateQuestions} disabled={generating || busy}>
              <RefreshIcon className={cn("size-3.5", generating && "animate-spin")} />
              <span>{generating ? t.questions.regenerating : t.questions.regenerate}</span>
            </Button>
          </div>
        </div>

        {generating ? (
          <div className="flex flex-col items-center justify-center gap-3 rounded-2xl border border-border bg-card py-16 text-center">
            <Spinner className="size-6 text-primary" />
            <p className="text-sm text-muted-foreground">{t.questions.loading}</p>
          </div>
        ) : questions.length === 0 ? (
          <div className="rounded-2xl border border-dashed border-border bg-card p-10 text-center">
            <p className="text-sm text-muted-foreground">{t.questions.empty}</p>
            <Button type="button" className="mt-4" onClick={generateQuestions}>
              {t.questions.retry}
            </Button>
          </div>
        ) : (
          <fieldset disabled={busy} className="divide-y divide-border rounded-2xl border border-border bg-card px-5">
            {questions.map((q, i) => (
              <QuestionRow
                key={q.id}
                number={i + 1}
                question={q}
                value={answers[q.id]}
                onChange={(v) => setQuestionAnswer(q.id, v)}
              />
            ))}
          </fieldset>
        )}
      </div>
    </StepShell>
  );
}

function QuestionRow({
  number,
  question,
  value,
  onChange,
}: {
  number: number;
  question: Question;
  value: string | string[] | undefined;
  onChange: (value: string | string[]) => void;
}) {
  const { t } = useI18n();
  const skipped = value === SKIPPED || (Array.isArray(value) && value.includes(SKIPPED));
  const categoryLabel = question.category ? t.questions.categories[question.category] : null;

  return (
    <div className={cn("py-5", skipped && "opacity-65")}>
      <div className="mb-3 flex items-start justify-between gap-3">
        <div className="space-y-1">
          {categoryLabel && (
            <span className="inline-block rounded-md border border-border bg-surface px-2 py-0.5 font-mono text-[10px] font-semibold uppercase tracking-wide text-muted-foreground">
              {categoryLabel}
            </span>
          )}
          <label className="block text-sm font-semibold leading-snug text-foreground">
            <span className="mr-2 font-mono text-xs text-muted-foreground tabular-nums">{number}.</span>
            {question.question}
            {question.type === "multi_choice" && (
              <span className="ml-1.5 text-xs font-normal text-muted-foreground">{t.questions.multiHint}</span>
            )}
          </label>
          {question.rationale && (
            <p className="text-xs leading-relaxed text-muted-foreground">{question.rationale}</p>
          )}
        </div>
        {skipped ? (
          <button
            type="button"
            onClick={() => onChange(question.type === "multi_choice" ? [] : "")}
            className="shrink-0 cursor-pointer text-xs font-semibold text-primary hover:underline"
          >
            {t.questions.answerAction}
          </button>
        ) : (
          <button
            type="button"
            onClick={() => onChange(SKIPPED)}
            className="shrink-0 cursor-pointer text-xs text-muted-foreground hover:text-foreground"
          >
            {t.questions.skipAction}
          </button>
        )}
      </div>

      {skipped ? (
        <p className="text-xs italic text-muted-foreground">{t.questions.skippedState}</p>
      ) : question.type === "text" ? (
        <textarea
          value={typeof value === "string" ? value : ""}
          onChange={(e) => onChange(e.target.value)}
          aria-label={question.question}
          placeholder={t.questions.textPlaceholder}
          rows={2}
          className="min-h-0 w-full resize-none rounded-lg border border-border bg-background px-3 py-2 text-sm text-foreground focus:border-primary focus:outline-none"
        />
      ) : question.type === "single_choice" ? (
        <SingleChoice
          options={question.options ?? []}
          value={typeof value === "string" ? value : ""}
          onChange={onChange}
        />
      ) : (
        <MultiChoice
          options={question.options ?? []}
          value={Array.isArray(value) ? value : []}
          onChange={onChange}
        />
      )}
    </div>
  );
}

function Chip({
  children,
  selected,
  dashed,
  onClick,
}: {
  children: ReactNode;
  selected?: boolean;
  dashed?: boolean;
  onClick?: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={cn(
        "inline-flex cursor-pointer items-center gap-1.5 rounded-full border px-3 py-1.5 text-[13px] leading-tight transition-colors",
        "focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/50",
        selected
          ? "border-primary bg-primary/12 font-semibold text-primary"
          : dashed
            ? "border-dashed border-border text-muted-foreground hover:border-primary/40 hover:text-foreground"
            : "border-border bg-background text-foreground hover:border-primary/40 hover:bg-surface",
      )}
    >
      {children}
    </button>
  );
}

function SingleChoice({ options, value, onChange }: { options: string[]; value: string; onChange: (v: string) => void }) {
  const { t } = useI18n();
  const isCustom = value.startsWith(CUSTOM);
  const [showCustom, setShowCustom] = useState(isCustom);
  const custom = isCustom ? value.slice(CUSTOM.length) : "";

  return (
    <div className="flex flex-wrap items-center gap-2">
      {options.map((opt) => (
        <Chip
          key={opt}
          selected={value === opt}
          onClick={() => {
            setShowCustom(false);
            onChange(opt);
          }}
        >
          {opt}
        </Chip>
      ))}
      {showCustom ? (
        <input
          autoFocus
          value={custom}
          onChange={(e) => onChange(CUSTOM + e.target.value)}
          aria-label={t.questions.otherPlaceholder}
          placeholder={t.questions.otherPlaceholder}
          className="h-8.5 w-44 rounded-full border border-primary/50 bg-background px-3 text-[13px] text-foreground focus:outline-none"
        />
      ) : (
        <Chip
          dashed
          onClick={() => {
            setShowCustom(true);
            onChange(CUSTOM);
          }}
        >
          {t.questions.otherChip}
        </Chip>
      )}
    </div>
  );
}

function MultiChoice({ options, value, onChange }: { options: string[]; value: string[]; onChange: (v: string[]) => void }) {
  const { t } = useI18n();
  const customs = value.filter((v) => v.startsWith(CUSTOM));
  const [showCustom, setShowCustom] = useState(customs.length > 0);
  const custom = customs[0] ?? "";
  const customText = custom ? custom.slice(CUSTOM.length) : "";

  const toggle = (opt: string) => onChange(value.includes(opt) ? value.filter((v) => v !== opt) : [...value, opt]);

  return (
    <div className="flex flex-wrap items-center gap-2">
      {options.map((opt) => (
        <Chip key={opt} selected={value.includes(opt)} onClick={() => toggle(opt)}>
          {opt}
        </Chip>
      ))}
      {customs
        .filter((c) => c !== custom || !showCustom)
        .map((c) => (
          <Chip key={c} selected onClick={() => onChange(value.filter((v) => v !== c))}>
            <span>{c.slice(CUSTOM.length)}</span>
            <CloseIcon className="size-3" />
          </Chip>
        ))}
      {showCustom ? (
        <input
          autoFocus
          value={customText}
          onChange={(e) => {
            const next = CUSTOM + e.target.value;
            if (custom) onChange(value.map((v) => (v === custom ? next : v)));
            else if (e.target.value.length > 0) onChange([...value, next]);
          }}
          aria-label={t.questions.otherAddPlaceholder}
          placeholder={t.questions.otherAddPlaceholder}
          className="h-8.5 w-36 rounded-full border border-primary/50 bg-background px-3 text-[13px] text-foreground focus:outline-none"
        />
      ) : (
        <Chip dashed onClick={() => setShowCustom(true)}>
          {t.questions.otherChip}
        </Chip>
      )}
    </div>
  );
}
