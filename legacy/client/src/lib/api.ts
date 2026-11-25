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
  TechRecommendation,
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
    return json<{
      providers: ProviderPreset[];
      serverDefault?: { configured: boolean; provider: string; baseUrl?: string; model: string; prdModel: string };
      activeModel?: { provider: string; protocol: string; baseUrl: string; model: string; prdModel?: string } | null;
    }>(res, "Failed to load providers");
  },

  async syncActiveModel(meta: { provider: string; protocol: string; baseUrl: string; model: string; prdModel?: string }) {
    const res = await fetch("/api/llm/active", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(meta),
    });
    return json<{ ok: boolean }>(res, "Failed to sync active model");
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

  async recommendTech(planId: string) {
    const res = await fetch("/api/plan/tech/recommend", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ planId, byom: currentByom() }),
    });
    return json<TechRecommendation>(res, "Failed to recommend tech stack");
  },

  async saveRoadmap(planId: string, roadmap: Roadmap) {
    const res = await fetch(`/api/plan/${planId}/roadmap`, {
      method: "PUT",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(roadmap),
    });
    return json<{ roadmap: Roadmap; title: string; features: GeneratedFeature[]; tasks: GeneratedTask[] }>(
      res,
      "Failed to save feature blueprint",
    );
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
    if (res.headers.get("content-type")?.includes("application/json")) {
      const body = await res.json().catch(() => ({}));
      throw new Error((body as any).error || "Failed to start PRD generation");
    }
    const reader = res.body.getReader();
    const decoder = new TextDecoder();
    const ERROR_MARKER = "\n\n__SPECKRAF_ERROR__:";
    let full = "";
    let pending = "";

    const emitSafe = (text: string) => {
      if (!text) return;
      full += text;
      onDelta(text);
    };

    const flushPending = (isFinal: boolean) => {
      const markerIdx = pending.indexOf(ERROR_MARKER);
      if (markerIdx !== -1) {
        emitSafe(pending.slice(0, markerIdx));
        const errMsg = pending.slice(markerIdx + ERROR_MARKER.length).trim() || "PRD stream interrupted";
        pending = "";
        throw new Error(errMsg);
      }
      if (isFinal) {
        emitSafe(pending);
        pending = "";
        return;
      }
      if (pending.length > ERROR_MARKER.length) {
        const safeLen = pending.length - ERROR_MARKER.length;
        emitSafe(pending.slice(0, safeLen));
        pending = pending.slice(safeLen);
      }
    };

    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      const chunk = decoder.decode(value, { stream: true });
      if (chunk) {
        pending += chunk;
        flushPending(false);
      }
    }
    pending += decoder.decode();
    flushPending(true);
    if (!full.trim()) {
      throw new Error("Model returned an empty PRD document");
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

  subscribeGeneration(
    planId: string,
    onJob: (job: GenerateJob) => void,
    onTasks?: (tasks: GeneratedTask[]) => void,
  ) {
    const source = new EventSource(`/api/plan/generation/stream?planId=${encodeURIComponent(planId)}`);
    source.addEventListener("job", (event) => {
      try {
        onJob(JSON.parse((event as MessageEvent).data));
      } catch {
        /* ignore */
      }
    });
    if (onTasks) {
      source.addEventListener("tasks", (event) => {
        try {
          const parsed = JSON.parse((event as MessageEvent).data) as { tasks?: GeneratedTask[] };
          if (Array.isArray(parsed.tasks)) onTasks(parsed.tasks);
        } catch {
          /* ignore */
        }
      });
    }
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
    if (!res.ok || !res.body) {
      const body = await res.json().catch(() => ({}));
      throw new Error((body as any).error || "Failed to process revision chat");
    }
    const reader = res.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    let streamError: string | null = null;
    const processBlock = (block: string) => {
      const line = block.split("\n").find((l) => l.startsWith("data:"));
      if (!line) return;
      const payload = line.slice(5).trim();
      if (payload === "[DONE]") return;
      try {
        const data = JSON.parse(payload);
        if (data.type === "text") handlers.onDelta?.(data.text);
        else if (data.type === "finish") handlers.onFinish?.(data.prd);
        else if (data.type === "error") streamError = data.error || "Failed to process revision chat";
      } catch {
        /* ignore */
      }
    };
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      buffer += decoder.decode(value, { stream: true });
      const events = buffer.split(/\r?\n\r?\n/);
      buffer = events.pop() ?? "";
      for (const block of events) processBlock(block);
    }
    buffer += decoder.decode();
    if (buffer.trim()) {
      for (const block of buffer.split(/\r?\n\r?\n/)) processBlock(block);
    }
    if (streamError) {
      handlers.onError?.(streamError);
      throw new Error(streamError);
    }
  },
};

export type { Plan, PlanPayload, Roadmap, TechStack, QuestionAnswers };
