import type {
  AppLanguage,
  Attachment,
  ByomConfig,
  ChatMessage,
  DocumentVersion,
  GenerateJob,
  GeneratedFeature,
  GeneratedTask,
  Plan,
  PlanPayload,
  ProviderPreset,
  Question,
  QuestionAnswers,
  Roadmap,
  ServerDefaultInfo,
  TechStack,
  TestConnectionResult,
} from "./types";

let byomGetter: (() => ByomConfig) | null = null;

export function setByomGetter(getter: () => ByomConfig) {
  byomGetter = getter;
}

function currentByom(): ByomConfig | undefined {
  return byomGetter ? byomGetter() : undefined;
}

const json = async <T>(res: Response, fallback: string): Promise<T> => {
  if (!res.ok) {
    const body = await res.json().catch(() => ({}));
    throw Object.assign(new Error((body as any).error || fallback), { status: res.status, ...(body as any) });
  }
  return res.json() as Promise<T>;
};

export const api = {
  async listProviders() {
    const res = await fetch("/api/llm/providers");
    return json<{ providers: ProviderPreset[]; serverDefault: ServerDefaultInfo }>(res, "Failed to load providers");
  },

  async testLlm(byom: ByomConfig) {
    const res = await fetch("/api/llm/test", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ byom }),
    });
    return json<TestConnectionResult>(res, "Connection test failed");
  },

  async createPlan(input: { idea: string; language: AppLanguage; templateSlug?: string }) {
    const res = await fetch("/api/plan/create", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ ...input, byom: currentByom() }),
    });
    return json<{ planId: string }>(res, "Failed to create plan");
  },

  async listPlans() {
    const res = await fetch("/api/plan/list");
    return json<{ plans: Plan[] }>(res, "Failed to load plans");
  },

  async getPlan(planId: string) {
    const res = await fetch(`/api/plan/${planId}`);
    return json<PlanPayload>(res, "Failed to load plan");
  },

  async deletePlan(planId: string) {
    const res = await fetch(`/api/plan/${planId}`, { method: "DELETE" });
    return json<{ ok: boolean }>(res, "Failed to delete plan");
  },

  async updatePlan(planId: string, patch: Partial<Record<string, unknown>>) {
    const res = await fetch(`/api/plan/${planId}`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(patch),
    });
    return json<Plan>(res, "Failed to save plan");
  },

  async generateQuestions(planId: string) {
    const res = await fetch("/api/plan/questions", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ planId, byom: currentByom() }),
    });
    return json<{ questions: Question[] }>(res, "Failed to generate questions");
  },

  /** Streams the PRD markdown; calls onDelta for each chunk. */
  async generatePrd(planId: string, onDelta: (chunk: string) => void, signal?: AbortSignal) {
    const res = await fetch("/api/plan/generate", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ planId, byom: currentByom() }),
      signal,
    });
    if (!res.ok || !res.body) {
      const body = await res.json().catch(() => ({}));
      throw new Error((body as any).error || "Failed to start PRD generation");
    }
    const reader = res.body.getReader();
    const decoder = new TextDecoder();
    let full = "";
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      const chunk = decoder.decode(value, { stream: true });
      full += chunk;
      onDelta(chunk);
    }
    return full;
  },

  async saveDocument(planId: string, content: string) {
    const res = await fetch("/api/plan/save-document", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ planId, content }),
    });
    return json<{ documents: DocumentVersion[] }>(res, "Failed to save PRD");
  },

  async startRoadmap(planId: string) {
    const res = await fetch("/api/plan/roadmap/generate", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ planId, byom: currentByom() }),
    });
    return json<{ status: string; title: string | null; features: any[]; subFeatures: any[]; error: string | null }>(
      res,
      "Failed to generate feature map",
    );
  },

  async roadmapStatus(planId: string) {
    const res = await fetch(`/api/plan/roadmap/generate?planId=${encodeURIComponent(planId)}`);
    return json<{ status: string; title: string | null; features: any[]; subFeatures: any[]; error: string | null }>(
      res,
      "Failed to load roadmap status",
    );
  },

  async uploadAttachment(planId: string, file: { fileName: string; mimeType?: string; text: string }) {
    const res = await fetch(`/api/plan/${planId}/attachments`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(file),
    });
    return json<{ attachment: Attachment }>(res, "Failed to upload attachment");
  },

  async removeAttachment(planId: string, attachmentId: string) {
    const res = await fetch(`/api/plan/${planId}/attachments/${attachmentId}`, { method: "DELETE" });
    return json<{ ok: boolean }>(res, "Failed to remove attachment");
  },

  async startGeneration(planId: string) {
    const res = await fetch("/api/plan/generation/start", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ planId, byom: currentByom() }),
    });
    return json<{ jobId: string; status: string }>(res, "Failed to start task generation");
  },

  subscribeGeneration(planId: string, onJob: (job: GenerateJob) => void) {
    const source = new EventSource(`/api/plan/generation/stream?planId=${encodeURIComponent(planId)}`);
    source.addEventListener("job", (event) => {
      try {
        onJob(JSON.parse((event as MessageEvent).data));
      } catch {
        /* ignore */
      }
    });
    return () => source.close();
  },

  async listFeatures(planId: string) {
    const res = await fetch(`/api/plan/features/list?planId=${encodeURIComponent(planId)}`);
    return json<{ features: GeneratedFeature[] }>(res, "Failed to load features");
  },

  async listTasks(planId: string) {
    const res = await fetch(`/api/plan/tasks/list?planId=${encodeURIComponent(planId)}`);
    return json<{ tasks: GeneratedTask[] }>(res, "Failed to load tasks");
  },

  async updateTasksStatus(planId: string, ids: string[], status: "todo" | "in_progress" | "done") {
    const res = await fetch("/api/plan/tasks/bulk-status", {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ planId, ids, status }),
    });
    return json<{ tasks: GeneratedTask[] }>(res, "Failed to update task status");
  },

  async updateSingleTaskStatus(taskId: string, status: "todo" | "in_progress" | "done") {
    const res = await fetch(`/api/plan/tasks/${encodeURIComponent(taskId)}/status`, {
      method: "PATCH",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ status }),
    });
    return json<{ task: GeneratedTask }>(res, "Failed to update task status");
  },

  /** Sends a chat turn and streams the revised PRD. */
  async sendChat(
    planId: string,
    messages: ChatMessage[],
    handlers: { onDelta?: (t: string) => void; onFinish?: (prd: string) => void; onError?: (e: string) => void },
    signal?: AbortSignal,
  ) {
    const res = await fetch("/api/plan/chat", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        planId,
        byom: currentByom(),
        messages: messages.map((m) => ({ role: m.role, content: m.content })),
      }),
      signal,
    });
    if (!res.ok || !res.body) throw new Error("Failed to process revision chat");
    const reader = res.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const events = buffer.split("\n\n");
      buffer = events.pop() ?? "";
      for (const block of events) {
        const line = block.split("\n").find((l) => l.startsWith("data:"));
        if (!line) continue;
        const payload = line.slice(5).trim();
        if (payload === "[DONE]") continue;
        try {
          const data = JSON.parse(payload);
          if (data.type === "text") handlers.onDelta?.(data.text);
          else if (data.type === "finish") handlers.onFinish?.(data.prd);
          else if (data.type === "error") handlers.onError?.(data.error);
        } catch {
          /* ignore */
        }
      }
    }
  },
};

export type { Plan, PlanPayload, Roadmap, TechStack, QuestionAnswers };
