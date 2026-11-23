import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { CloseIcon } from "../../components/Icons";
import { StepShell } from "../../components/StepShell";
import { Spinner } from "../../components/ui";
import { cn } from "../../lib/cn";
import { useI18n } from "../../lib/i18n";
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

/** Step 3 — clarifying questions with debounced auto-save. */
export function QuestionsStep() {
  const { data, maxReachedStep, save, nextStep, setQuestionAnswer } = usePlan();
  const { t } = useI18n();

  const questions = data.plan.questionAnswers.questions ?? [];
  const answers = data.plan.questionAnswers.answers ?? {};
  const readOnly = maxReachedStep > 3;

  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saveState, setSaveState] = useState<"idle" | "saving" | "saved" | "error">("idle");

  const lastSaved = useRef(JSON.stringify({ questions, answers }));
  const firstRun = useRef(true);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const saveRef = useRef<() => void>(() => {});

  const answeredCount = useMemo(() => questions.filter((q) => isAnswered(answers[q.id])).length, [questions, answers]);
  const allAnswered = questions.length === 0 || answeredCount === questions.length;

  const persist = useCallback(async () => {
    if (readOnly) return;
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
  }, [answers, questions, readOnly, save]);

  saveRef.current = persist;

  useEffect(() => {
    if (firstRun.current) {
      firstRun.current = false;
      return;
    }
    if (readOnly) return;
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => saveRef.current(), 1200);
    return () => {
      if (timer.current) clearTimeout(timer.current);
    };
  }, [answers, readOnly]);

  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
      saveRef.current();
    },
    [],
  );

  const submit = async () => {
    if (busy || readOnly) {
      if (readOnly) nextStep();
      return;
    }
    setError(null);
    setBusy(true);
    try {
      await save({
        questionAnswers: { questions, answers },
        experience: data.plan.experience,
        budget: data.plan.budget,
        step: 4,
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
      active="rencana"
      nextLabel={
        busy ? (
          <span className="inline-flex items-center gap-2">
            <Spinner className="size-4" />
            {t.questions.processing}
          </span>
        ) : readOnly ? (
          t.questions.nextReadOnly
        ) : (
          t.questions.nextAction
        )
      }
      onNext={submit}
      nextDisabled={readOnly ? false : !allAnswered || busy}
      backDisabled={busy}
    >
      <div className="space-y-6">
        {error && (
          <div className="rounded-xl border border-destructive/40 bg-destructive/10 p-3.5 text-sm text-destructive">{error}</div>
        )}

        <div className="flex items-end justify-between gap-4">
          <div>
            <h1 className="text-2xl font-bold tracking-tight text-foreground sm:text-3xl">{t.questions.title}</h1>
            <p className="mt-2 text-sm leading-relaxed text-muted-foreground sm:text-base">{t.questions.subtitle}</p>
          </div>
          <div className="flex shrink-0 items-center gap-2.5">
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
          </div>
        </div>

        <fieldset disabled={busy || readOnly} className="divide-y divide-border rounded-2xl border border-border bg-card px-5">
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

  return (
    <div className={cn("py-5", skipped && "opacity-65")}>
      <div className="mb-3 flex items-baseline justify-between gap-3">
        <label className="text-sm font-semibold leading-snug text-foreground">
          <span className="mr-2 font-mono text-xs text-muted-foreground tabular-nums">{number}.</span>
          {question.question}
          {question.type === "multi_choice" && (
            <span className="ml-1.5 text-xs font-normal text-muted-foreground">{t.questions.multiHint}</span>
          )}
        </label>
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
