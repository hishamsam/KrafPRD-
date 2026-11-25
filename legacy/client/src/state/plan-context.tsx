import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react";
import { useNavigate, useSearchParams } from "react-router-dom";
import { api } from "../lib/api";
import type { ChatMessage, PlanPayload, Question, QuestionAnswers, Roadmap, TechStack } from "../lib/types";

interface PlanState {
  planId: string;
  step: number;
  maxReachedStep: number;
  data: PlanPayload;
  updateLocal: (patch: Partial<PlanPayload["plan"]>) => void;
  save: (patch: Record<string, unknown>) => Promise<void>;
  setStep: (step: number) => void;
  nextStep: () => void;
  prevStep: () => void;
  setQuestionAnswer: (id: string, value: string | string[]) => void;
  updateTech: (key: keyof TechStack, value: string) => void;
  saveRoadmap: (roadmap: Roadmap) => Promise<void>;
  saveDocumentVersion: (content: string) => Promise<void>;
  reviseWithChat: (
    history: ChatMessage[],
    handlers: { onDelta?: (t: string) => void; onFinish?: (prd: string) => void },
  ) => Promise<void>;
  reload: () => Promise<void>;
}

const PlanContext = createContext<PlanState | null>(null);

export function PlanProvider({
  planId,
  initial,
  children,
}: {
  planId: string;
  initial: PlanPayload;
  children: ReactNode;
}) {
  const navigate = useNavigate();
  const [search] = useSearchParams();
  const [data, setData] = useState<PlanPayload>(initial);
  const [maxReached, setMaxReached] = useState<number>(Math.max(2, initial.plan.step));

  const step = Math.min(5, Math.max(2, Number(search.get("step")) || 2));
  const stepRef = useRef<number>(step);
  stepRef.current = step;

  const updateLocal = useCallback((patch: Partial<PlanPayload["plan"]>) => {
    setData((prev) => ({ ...prev, plan: { ...prev.plan, ...patch } }));
    if (typeof patch.step === "number") {
      setMaxReached((m) => Math.max(m, patch.step as number));
    }
  }, []);

  const save = useCallback(
    async (patch: Record<string, unknown>) => {
      updateLocal(patch as Partial<PlanPayload["plan"]>);
      await api.updatePlan(planId, patch);
    },
    [planId, updateLocal],
  );

  const setStep = useCallback(
    (next: number) => {
      const clamped = Math.min(5, Math.max(2, next));
      setMaxReached((m) => Math.max(m, clamped));
      stepRef.current = clamped;
      navigate(`/plans/${planId}?step=${clamped}`);
    },
    [navigate, planId],
  );

  const nextStep = useCallback(() => setStep(stepRef.current + 1), [setStep]);
  const prevStep = useCallback(() => setStep(stepRef.current - 1), [setStep]);

  const setQuestionAnswer = useCallback((id: string, value: string | string[]) => {
    setData((prev) => ({
      ...prev,
      plan: {
        ...prev.plan,
        questionAnswers: {
          ...prev.plan.questionAnswers,
          answers: { ...prev.plan.questionAnswers.answers, [id]: value },
        },
      },
    }));
  }, []);

  const updateTech = useCallback((key: keyof TechStack, value: string) => {
    setData((prev) => ({ ...prev, plan: { ...prev.plan, techStack: { ...prev.plan.techStack, [key]: value } } }));
  }, []);

  const reload = useCallback(async () => {
    const fresh = await api.getPlan(planId);
    setData(fresh);
    setMaxReached((m) => Math.max(m, fresh.plan.step));
  }, [planId]);

  const saveRoadmap = useCallback(
    async (roadmap: Roadmap) => {
      updateLocal({ roadmap, title: roadmap.title });
      const saved = await api.saveRoadmap(planId, roadmap);
      setData((prev) => ({
        ...prev,
        features: saved.features,
        tasks: saved.tasks,
        plan: { ...prev.plan, roadmap: saved.roadmap, title: saved.title },
      }));
    },
    [planId, updateLocal],
  );

  const saveDocumentVersion = useCallback(
    async (content: string) => {
      const { documents } = await api.saveDocument(planId, content);
      setData((prev) => ({
        ...prev,
        documents,
        plan: { ...prev.plan, generatedPrd: documents[0]?.content ?? content, status: "completed", versions: documents },
      }));
    },
    [planId],
  );

  const reviseWithChat = useCallback<PlanState["reviseWithChat"]>(
    async (history, handlers) => {
      await api.sendChat(planId, history, {
        onDelta: handlers.onDelta,
        onFinish: (prd) => {
          setData((prev) => ({ ...prev, plan: { ...prev.plan, generatedPrd: prd } }));
          handlers.onFinish?.(prd);
        },
        onError: (err) => {
          throw new Error(err);
        },
      });
      const fresh = await api.getPlan(planId);
      setData(fresh);
    },
    [planId],
  );

  const value = useMemo<PlanState>(
    () => ({
      planId,
      step,
      maxReachedStep: maxReached,
      data,
      updateLocal,
      save,
      setStep,
      nextStep,
      prevStep,
      setQuestionAnswer,
      updateTech,
      saveRoadmap,
      saveDocumentVersion,
      reviseWithChat,
      reload,
    }),
    [planId, step, maxReached, data, updateLocal, save, setStep, nextStep, prevStep, setQuestionAnswer, updateTech, saveRoadmap, saveDocumentVersion, reviseWithChat, reload],
  );

  return <PlanContext.Provider value={value}>{children}</PlanContext.Provider>;
}

export function usePlan() {
  const ctx = useContext(PlanContext);
  if (!ctx) throw new Error("usePlan must be used within PlanProvider");
  return ctx;
}

export type { Question, QuestionAnswers, Roadmap };
