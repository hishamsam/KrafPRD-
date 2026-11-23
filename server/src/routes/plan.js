import { Router } from "express";
import { plans, documents, chat, features, tasks, attachments } from "../db.js";
import * as llm from "../llm.js";
import * as prompts from "../prompts.js";

export const planRouter = Router();

/** In-memory generation jobs (feature/task generation), keyed by planId. */
const jobs = new Map();
const generationSubscribers = new Map();

const asyncRoute = (fn) => (req, res, next) => Promise.resolve(fn(req, res, next)).catch(next);

const msg = (lang, ms, en) => (lang === "en" ? en : ms);

function withRoadmap(plan) {
  const roadmap = plan.roadmap || null;
  return {
    status: plan.status === "generating" ? "running" : "ready",
    title: plan.title,
    features: roadmap?.features ?? [],
    subFeatures: roadmap?.subFeatures ?? [],
    error: null,
  };
}

function fullPlan(planId) {
  const plan = plans.get(planId);
  if (!plan) return null;
  const docs = documents.list(planId);
  return {
    plan: {
      ...plan,
      generatedPrd: docs[0]?.content ?? null,
      versions: docs,
    },
    documents: docs,
    chatMessages: chat.list(planId),
    features: features.list(planId),
    tasks: tasks.list(planId),
    attachments: attachments.list(planId),
  };
}

function syncPlanModelMeta(planId, byom, usePrdModel = false) {
  const resolved = llm.resolveLlmConfig(byom, { usePrdModel });
  if (resolved.model) {
    plans.update(planId, { modelProvider: resolved.provider, modelName: resolved.model });
  }
}

/* ------------------------------- create ------------------------------- */

planRouter.post(
  "/plan/create",
  asyncRoute(async (req, res) => {
    const { idea, language, templateSlug, byom } = req.body ?? {};
    const resolved = llm.resolveLlmConfig(byom);
    const plan = plans.create({
      idea,
      language,
      modelProvider: resolved.provider,
      modelName: resolved.model,
    });
    if (templateSlug) plans.update(plan.id, { status: "draft" });
    res.json({ planId: plan.id });
  }),
);

planRouter.get(
  "/plan/list",
  asyncRoute(async (_req, res) => {
    res.json({
      plans: plans.list().map((p) => ({
        id: p.id,
        title: p.title || p.idea.slice(0, 72),
        idea: p.idea.slice(0, 140),
        status: p.status,
        step: p.step,
        language: p.language,
        modelProvider: p.modelProvider,
        modelName: p.modelName,
        createdAt: p.createdAt,
        updatedAt: p.updatedAt,
      })),
    });
  }),
);

/* ------------------------- questions / roadmap ------------------------ */

planRouter.post(
  "/plan/questions",
  asyncRoute(async (req, res) => {
    const { planId, byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    syncPlanModelMeta(plan.id, byom);
    const data = await llm.completeJson(prompts.questionsPrompt(plan), { byom, maxTokens: 2400 });
    const questions = (data.questions || []).slice(0, 5).map((q, i) => ({
      id: q.id || `q-${i + 1}`,
      question: q.question,
      type: ["text", "single_choice", "multi_choice"].includes(q.type) ? q.type : "text",
      options: Array.isArray(q.options) ? q.options : undefined,
      required: !!q.required,
    }));
    res.json({ questions });
  }),
);

planRouter.post(
  "/plan/roadmap/generate",
  asyncRoute(async (req, res) => {
    const { planId, byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    plans.update(plan.id, { status: "generating" });
    syncPlanModelMeta(plan.id, byom);
    try {
      const data = await llm.completeJson(prompts.roadmapPrompt(plan), { byom, maxTokens: 4096 });
      const roadmap = {
        title: data.title || plan.title || msg(plan.language, "Produk Baharu", "New Product"),
        features: (data.features || []).map((f) => ({ name: f.name, summary: f.summary })),
        subFeatures: (data.subFeatures || []).map((s) => ({
          name: s.name,
          summary: s.summary,
          parentName: s.parentName,
        })),
      };
      const saved = plans.update(plan.id, { roadmap, status: "ready", title: roadmap.title });
      features.replace(
        plan.id,
        roadmap.features.map((f, i) => ({ id: `f-${i}`, name: f.name, summary: f.summary })),
      );
      res.json(withRoadmap(saved));
    } catch (err) {
      plans.update(plan.id, { status: "error" });
      res.status(err.status || 502).json({
        status: "error",
        error: err.message,
        title: null,
        features: [],
        subFeatures: [],
      });
    }
  }),
);

planRouter.get(
  "/plan/roadmap/generate",
  asyncRoute(async (req, res) => {
    const plan = plans.get(String(req.query.planId || ""));
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    if (!plan.roadmap) return res.json({ status: "idle", title: null, features: [], subFeatures: [] });
    res.json(withRoadmap(plan));
  }),
);

/* ---------------------------- PRD generate ---------------------------- */

planRouter.post(
  "/plan/generate",
  asyncRoute(async (req, res) => {
    const { planId, byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });

    // Validate BYOM credentials before opening the plain-text stream so errors return clean JSON HTTP status.
    const resolved = llm.resolveLlmConfig(byom, { usePrdModel: true });
    if (resolved.requiresKey && !resolved.apiKey) {
      return res.status(401).json({
        error: msg(
          plan.language,
          "Kunci API belum ditetapkan. Sila lengkapkan tetapan BYOM terlebih dahulu.",
          "API key is not configured. Please complete your BYOM settings first.",
        ),
      });
    }

    plans.update(plan.id, { status: "generating" });
    syncPlanModelMeta(plan.id, byom, true);

    res.setHeader("Content-Type", "text/plain; charset=utf-8");
    res.setHeader("Cache-Control", "no-cache, no-transform");
    res.setHeader("X-Accel-Buffering", "no");
    res.flushHeaders?.();

    let full = "";
    try {
      full = await llm.stream(prompts.prdPrompt(plan), {
        byom,
        usePrdModel: true,
        maxTokens: 8192,
        onDelta: (d) => {
          res.write(d);
        },
      });
      documents.save(plan.id, full);
      const title = extractTitle(full) || plan.title;
      plans.update(plan.id, { status: "completed", step: Math.max(plan.step, 5), title, roadmap: plan.roadmap });
      chat.add(plan.id, "assistant", [
        {
          type: "text",
          text: msg(
            plan.language,
            "PRD awal selesai disusun. Minta sebarang semakan atau penambahbaikan di sini.",
            "Initial PRD is ready. Request any revisions or refinements here.",
          ),
        },
      ]);
      res.end();
    } catch (err) {
      plans.update(plan.id, { status: "draft" });
      res.write(`\n\n> ${msg(plan.language, "Ralat", "Error")}: ${err.message}`);
      res.end();
    }
  }),
);

/* ------------------------------ chat revise --------------------------- */

planRouter.post(
  "/plan/chat",
  asyncRoute(async (req, res) => {
    const { planId, messages = [], byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });

    const latest = documents.latest(planId);
    const planWithPrd = { ...plan, generatedPrd: latest?.content ?? "" };
    syncPlanModelMeta(plan.id, byom, true);

    const lastUser = [...messages].reverse().find((m) => m.role === "user");
    const userText = lastUser ? partsToText(lastUser.content) : "";
    if (userText) chat.add(planId, "user", [{ type: "text", text: userText }]);
    const history = chat.list(planId).map((m) => ({ role: m.role, content: partsToText(m.content) }));

    res.setHeader("Content-Type", "text/event-stream; charset=utf-8");
    res.setHeader("Cache-Control", "no-cache, no-transform");
    res.setHeader("Connection", "keep-alive");
    res.flushHeaders?.();

    let full = "";
    try {
      full = await llm.stream(prompts.revisePrompt(planWithPrd, history), {
        byom,
        usePrdModel: true,
        maxTokens: 8192,
        onDelta: (d) => {
          res.write(`data: ${JSON.stringify({ type: "text", text: d })}\n\n`);
        },
      });
      if (full.trim()) {
        documents.save(planId, full);
        chat.add(planId, "assistant", [
          {
            type: "text",
            text: msg(plan.language, "PRD telah dikemas kini mengikut permintaan anda.", "PRD updated based on your request."),
          },
        ]);
        res.write(`data: ${JSON.stringify({ type: "finish", prd: full })}\n\n`);
      }
      res.write("data: [DONE]\n\n");
      res.end();
    } catch (err) {
      res.write(`data: ${JSON.stringify({ type: "error", error: err.message })}\n\n`);
      res.end();
    }
  }),
);

planRouter.post(
  "/plan/revise",
  asyncRoute(async (req, res) => {
    const { planId, instruction, byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    syncPlanModelMeta(plan.id, byom, true);
    const latest = documents.latest(plan.id);
    const full = await llm.complete(
      prompts.revisePrompt({ ...plan, generatedPrd: latest?.content ?? "" }, [
        { role: "user", content: instruction || msg(plan.language, "Kemas kini PRD.", "Refine PRD.") },
      ]),
      { byom, usePrdModel: true },
    );
    documents.save(plan.id, full);
    res.json({ prd: full });
  }),
);

/* ------------------------------ documents ----------------------------- */

planRouter.post(
  "/plan/save-document",
  asyncRoute(async (req, res) => {
    const { planId, content } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    const docs = documents.save(planId, String(content ?? ""));
    plans.update(planId, { status: "completed" });
    res.json({ documents: docs });
  }),
);

planRouter.get(
  "/plan/documents",
  asyncRoute(async (req, res) => {
    res.json({ documents: documents.list(String(req.query.planId || "")) });
  }),
);

/* ---------------------- feature / task generation --------------------- */

planRouter.post(
  "/plan/generation/start",
  asyncRoute(async (req, res) => {
    const { planId, byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });

    syncPlanModelMeta(plan.id, byom);

    const job = {
      id: crypto.randomUUID(),
      planId,
      status: "running",
      doneFeatures: 0,
      totalFeatures: plan.roadmap?.features?.length ?? 0,
      error: null,
      steps: [
        { label: msg(plan.language, "Menyusun PRD", "Drafting PRD"), state: "done" },
        { label: msg(plan.language, "Menyusun ciri & sub-ciri", "Structuring features & sub-features"), state: "done" },
        { label: msg(plan.language, "Menjana senarai tugas pelaksanaan", "Generating implementation tasks"), state: "running" },
      ],
    };
    jobs.set(planId, job);

    llm
      .completeJson(prompts.tasksPrompt(plan), { byom, maxTokens: 4096 })
      .then((data) => {
        const featureByName = new Map(features.list(planId).map((f) => [f.name, f.id]));
        tasks.replace(
          planId,
          (data.tasks || []).map((t) => ({
            featureId: featureByName.get(t.featureName) ?? null,
            title: t.title,
            description: t.description,
          })),
        );
        job.status = "done";
        job.steps[2].state = "done";
        job.doneFeatures = job.totalFeatures;
        broadcast(planId, job);
      })
      .catch((err) => {
        job.status = "error";
        job.error = err.message;
        job.steps[2].state = "error";
        broadcast(planId, job);
      });

    res.json({ jobId: job.id, status: job.status });
  }),
);

planRouter.get(
  "/plan/generation/stream",
  asyncRoute(async (req, res) => {
    const planId = String(req.query.planId || "");
    res.setHeader("Content-Type", "text/event-stream; charset=utf-8");
    res.setHeader("Cache-Control", "no-cache, no-transform");
    res.setHeader("Connection", "keep-alive");
    res.flushHeaders?.();

    const send = (job) => res.write(`event: job\ndata: ${JSON.stringify(job)}\n\n`);
    const current = jobs.get(planId);
    if (current) send(current);

    const set = generationSubscribers.get(planId) ?? new Set();
    set.add(send);
    generationSubscribers.set(planId, set);

    const keepAlive = setInterval(() => res.write(": ping\n\n"), 15000);
    req.on("close", () => {
      clearInterval(keepAlive);
      set.delete(send);
    });
  }),
);

function broadcast(planId, job) {
  for (const send of generationSubscribers.get(planId) ?? []) {
    try {
      send(job);
    } catch {
      /* ignore */
    }
  }
}

planRouter.get(
  "/plan/generation/status",
  asyncRoute(async (req, res) => {
    res.json(jobs.get(String(req.query.planId || "")) ?? { status: "idle" });
  }),
);

/* ------------------------------- features ----------------------------- */

planRouter.get(
  "/plan/features/list",
  asyncRoute(async (req, res) => {
    res.json({ features: features.list(String(req.query.planId || "")) });
  }),
);

planRouter.post(
  "/plan/features/generate",
  asyncRoute(async (req, res) => {
    const { planId, byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    syncPlanModelMeta(plan.id, byom);
    const data = await llm.completeJson(prompts.roadmapPrompt(plan), { byom, maxTokens: 4096 });
    const list = (data.features || []).map((f) => ({ name: f.name, summary: f.summary }));
    features.replace(plan.id, list);
    res.json({ features: features.list(plan.id) });
  }),
);

/* -------------------------------- tasks ------------------------------- */

planRouter.get(
  "/plan/tasks/list",
  asyncRoute(async (req, res) => {
    res.json({ tasks: tasks.list(String(req.query.planId || "")) });
  }),
);

planRouter.post(
  "/plan/tasks/generate",
  asyncRoute(async (req, res) => {
    const { planId, byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    syncPlanModelMeta(plan.id, byom);
    const data = await llm.completeJson(prompts.tasksPrompt(plan), { byom, maxTokens: 4096 });
    tasks.replace(
      plan.id,
      (data.tasks || []).map((t) => ({ title: t.title, description: t.description })),
    );
    res.json({ tasks: tasks.list(plan.id) });
  }),
);

planRouter.patch(
  "/plan/tasks/bulk-status",
  asyncRoute(async (req, res) => {
    const { planId, status, ids } = req.body ?? {};
    for (const t of tasks.list(planId)) {
      if (!ids || ids.includes(t.id)) tasks.setStatus(t.id, status);
    }
    res.json({ tasks: tasks.list(planId) });
  }),
);

planRouter.patch(
  "/plan/tasks/:taskId/status",
  asyncRoute(async (req, res) => {
    const { status } = req.body ?? {};
    const updated = tasks.setStatus(req.params.taskId, status);
    if (!updated) return res.status(404).json({ error: "Task not found / Tugas tidak ditemui" });
    res.json({ task: updated });
  }),
);

planRouter.get(
  "/plan/:id/agent-handoff",
  asyncRoute(async (req, res) => {
    const plan = plans.get(req.params.id);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    const latestDoc = documents.latest(plan.id);
    const featureMap = new Map(features.list(plan.id).map((f) => [f.id, f.name]));
    const taskList = tasks.list(plan.id);
    const includeContext7 = req.query.context7 !== "0";
    const origin = `${req.protocol}://${req.get("host")}`;

    const stackItems = Object.entries(plan.techStack || {})
      .filter(([, v]) => v && v !== "ai-pilih")
      .map(([k, v]) => `- ${k}: ${v}`);

    const lines = [
      `# SpecKraf Agent Execution Handoff — ${plan.title || "Project"}`,
      ``,
      `## Context & Tech Stack`,
      stackItems.length ? stackItems.join("\n") : "- Tech stack: as specified in PRD",
      ``,
      ...(includeContext7
        ? [
            `## Context7 Documentation Skill (Auto-Enabled)`,
            `Before implementing any library/framework API, ALWAYS invoke the \`context7\` MCP tool (\`resolve-library-id\` -> \`query-docs\`) to fetch up-to-date official documentation and examples for the stack above.`,
            ``,
          ]
        : []),
      `## Implementation Tasks`,
      ...taskList.map((t, idx) => {
        const feat = t.featureId ? featureMap.get(t.featureId) : null;
        return [
          `${idx + 1}. [${t.status}] **${t.title}**${feat ? ` (${feat})` : ""} — \`taskId: ${t.id}\``,
          t.description ? `   - Details: ${t.description}` : null,
          `   - Update status via CLI: \`curl -s -X PATCH ${origin}/api/plan/tasks/${t.id}/status -H "Content-Type: application/json" -d '{"status":"in_progress"}'\` (then \`"done"\` when verified)`,
        ]
          .filter(Boolean)
          .join("\n");
      }),
      ``,
      `## PRD Reference`,
      latestDoc?.content || "(No PRD generated yet)",
    ];

    res.setHeader("Content-Type", "text/markdown; charset=utf-8");
    res.send(lines.join("\n"));
  }),
);

/* ----------------------------- attachments ---------------------------- */

planRouter.post(
  "/plan/:id/attachments",
  asyncRoute(async (req, res) => {
    const plan = plans.get(req.params.id);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    const { fileName, mimeType, text } = req.body ?? {};
    if (!fileName) return res.status(400).json({ error: "fileName required" });
    res.json({ attachment: attachments.add(plan.id, { fileName, mimeType, text: text ?? "" }) });
  }),
);

planRouter.delete(
  "/plan/:id/attachments/:attachmentId",
  asyncRoute(async (req, res) => {
    attachments.remove(req.params.id, req.params.attachmentId);
    res.json({ ok: true });
  }),
);

/* ----------------------------- plan by id ----------------------------- */

planRouter.get(
  "/plan/:id",
  asyncRoute(async (req, res) => {
    const payload = fullPlan(req.params.id);
    if (!payload) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    res.json(payload);
  }),
);

planRouter.patch(
  "/plan/:id",
  asyncRoute(async (req, res) => {
    const patch = { ...req.body };
    if (patch.useAddonPrd) {
      patch.prdAddonReserved = true;
      patch.planType = "pro";
      delete patch.useAddonPrd;
    }
    const plan = plans.update(req.params.id, patch);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    res.json(plan);
  }),
);

planRouter.post(
  "/plan/:id/agent-token",
  asyncRoute(async (req, res) => {
    const plan = plans.get(req.params.id);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    res.json({ token: `pt_${Buffer.from(plan.id).toString("base64url")}`, workspaceId: plan.id });
  }),
);

planRouter.post(
  "/plan/:id/workspace",
  asyncRoute(async (req, res) => {
    const plan = plans.get(req.params.id);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    res.json({ workspaceId: plan.id, workspaceName: plan.title });
  }),
);

planRouter.delete(
  "/plan/:id",
  asyncRoute(async (req, res) => {
    plans.remove(req.params.id);
    res.json({ ok: true });
  }),
);

/* -------------------------------- helpers ----------------------------- */

function partsToText(content) {
  if (typeof content === "string") return content;
  if (Array.isArray(content)) return content.map((p) => p?.text ?? "").join("");
  return "";
}

function extractTitle(markdown) {
  const m = markdown.match(/^#\s+(.+)$/m);
  return m?.[1]?.slice(0, 120) ?? null;
}
