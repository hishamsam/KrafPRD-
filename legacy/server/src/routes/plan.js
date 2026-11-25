import { Router } from "express";
import { plans, documents, chat, features, tasks, attachments, settings } from "../db.js";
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
  const docs = documents.list(planId).filter((d) => typeof d.content === "string" && d.content.trim().length > 0);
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
  const activeMeta = llm.sanitizeActiveModel(byom);
  if (activeMeta) {
    settings.set("active_llm", activeMeta);
  }
}

function normalizeRoadmapPayload(input, fallbackTitle = "Produk Baharu") {
  const rawFeatures = Array.isArray(input?.features) ? input.features : [];
  const rawSubs = Array.isArray(input?.subFeatures) ? input.subFeatures : [];

  const featuresList = [];
  const validFeatureNames = new Set();
  for (const f of rawFeatures) {
    const name = String(f?.name ?? "").trim();
    if (!name || validFeatureNames.has(name)) continue;
    validFeatureNames.add(name);
    featuresList.push({
      id: typeof f?.id === "string" && f.id.trim() ? f.id.trim() : crypto.randomUUID(),
      name,
      summary: String(f?.summary ?? "").trim(),
    });
  }

  const subFeaturesList = [];
  for (const s of rawSubs) {
    const name = String(s?.name ?? "").trim();
    const parentName = String(s?.parentName ?? "").trim();
    if (!name || !validFeatureNames.has(parentName)) continue;
    subFeaturesList.push({
      id: typeof s?.id === "string" && s.id.trim() ? s.id.trim() : crypto.randomUUID(),
      name,
      summary: String(s?.summary ?? "").trim(),
      parentName,
    });
  }

  return {
    title: String(input?.title ?? "").trim() || fallbackTitle,
    features: featuresList,
    subFeatures: subFeaturesList,
  };
}

function matchFeatureId(featureByName, featureByLowerName, featureName) {
  if (!featureName) return null;
  const trimmed = String(featureName).trim();
  return featureByName.get(trimmed) ?? featureByLowerName.get(trimmed.toLowerCase()) ?? null;
}

/* ------------------------------- create ------------------------------- */

planRouter.post(
  "/plan/create",
  asyncRoute(async (req, res) => {
    const { idea, language, templateSlug, byom } = req.body ?? {};
    const resolved = llm.resolveLlmConfig(byom);
    const activeMeta = llm.sanitizeActiveModel(byom);
    if (activeMeta) {
      settings.set("active_llm", activeMeta);
    }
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
    const planAttachments = attachments.list(plan.id);
    const data = await llm.completeJson(prompts.questionsPrompt(plan, planAttachments), { byom, maxTokens: 2800 });
    const allowedCategories = new Set(["users", "workflow", "data", "integrations", "constraints"]);
    const questions = (data.questions || []).slice(0, 6).map((q, i) => ({
      id: q.id || `q-${i + 1}`,
      category: allowedCategories.has(q.category) ? q.category : undefined,
      question: q.question,
      rationale: typeof q.rationale === "string" && q.rationale.trim() ? q.rationale.trim() : undefined,
      type: ["text", "single_choice", "multi_choice"].includes(q.type) ? q.type : "text",
      options: Array.isArray(q.options) ? q.options : undefined,
      required: !!q.required,
    }));
    plans.update(plan.id, { questionAnswers: { questions, answers: {} } });
    res.json({ questions });
  }),
);

planRouter.post(
  "/plan/tech/recommend",
  asyncRoute(async (req, res) => {
    const { planId, byom } = req.body ?? {};
    const plan = plans.get(planId);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });
    syncPlanModelMeta(plan.id, byom);
    const planAttachments = attachments.list(plan.id);
    const data = await llm.completeJson(prompts.recommendTechPrompt(plan, planAttachments), { byom, maxTokens: 1400 });
    res.json({
      frontend: String(data.frontend || "").trim(),
      backend: String(data.backend || "").trim(),
      database: String(data.database || "").trim(),
      deployment: String(data.deployment || "").trim(),
      rationale: String(data.rationale || "").trim(),
    });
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
      const planAttachments = attachments.list(plan.id);
      const data = await llm.completeJson(prompts.roadmapPrompt(plan, planAttachments), { byom, maxTokens: 4096 });
      const roadmap = normalizeRoadmapPayload(
        data,
        plan.title || msg(plan.language, "Produk Baharu", "New Product"),
      );
      const saved = plans.update(plan.id, { roadmap, status: "ready", title: roadmap.title });
      features.syncRoadmap(plan.id, roadmap);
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

planRouter.put(
  "/plan/:id/roadmap",
  asyncRoute(async (req, res) => {
    const plan = plans.get(req.params.id);
    if (!plan) return res.status(404).json({ error: "Plan not found / Pelan tidak ditemui" });

    const prevFeatures = features.list(plan.id).filter((f) => !f.parentId);
    const prevNameById = new Map(prevFeatures.map((f) => [f.id, f.name]));

    const roadmap = normalizeRoadmapPayload(
      req.body ?? {},
      plan.title || msg(plan.language, "Produk Baharu", "New Product"),
    );

    const saved = plans.update(plan.id, {
      roadmap,
      title: roadmap.title,
    });
    const syncedFeatures = features.syncRoadmap(plan.id, roadmap);

    // Preserve task -> feature linkage across feature edits/renames
    const existingTasks = tasks.list(plan.id);
    if (existingTasks.length > 0) {
      const newTopById = new Map(syncedFeatures.filter((f) => !f.parentId).map((f) => [f.id, f.id]));
      const newTopByName = new Map(
        syncedFeatures.filter((f) => !f.parentId).map((f) => [f.name.trim().toLowerCase(), f.id]),
      );
      tasks.replace(
        plan.id,
        existingTasks.map((t) => {
          let nextFeatureId = t.featureId && newTopById.has(t.featureId) ? t.featureId : null;
          if (!nextFeatureId && t.featureId) {
            const oldName = prevNameById.get(t.featureId);
            if (oldName) nextFeatureId = newTopByName.get(oldName.trim().toLowerCase()) ?? null;
          }
          return {
            id: t.id,
            featureId: nextFeatureId,
            title: t.title,
            description: t.description,
            status: t.status,
          };
        }),
      );
      broadcastTasks(plan.id);
    }

    res.json({
      roadmap: saved.roadmap,
      title: saved.title,
      features: syncedFeatures,
      tasks: tasks.list(plan.id),
    });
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

    let headersSent = false;
    const ensureStreamHeaders = () => {
      if (headersSent) return;
      headersSent = true;
      res.setHeader("Content-Type", "text/plain; charset=utf-8");
      res.setHeader("Cache-Control", "no-cache, no-transform");
      res.setHeader("X-Accel-Buffering", "no");
      res.flushHeaders?.();
    };

    let full = "";
    try {
      const planAttachments = attachments.list(plan.id);
      full = await llm.stream(prompts.prdPrompt(plan, planAttachments), {
        byom,
        usePrdModel: true,
        maxTokens: 8192,
        autoContinue: true,
        onDelta: (d) => {
          if (!d) return;
          ensureStreamHeaders();
          res.write(d);
        },
      });
      full = sanitizePrdMarkdown(full);
      if (!full.trim()) {
        throw Object.assign(
          new Error(
            msg(
              plan.language,
              "Model mengembalikan dokumen PRD yang kosong. Sila cuba lagi atau semak tetapan model AI anda.",
              "Model returned an empty PRD document. Please try again or check your AI model settings.",
            ),
          ),
          { status: 502 },
        );
      }
      ensureStreamHeaders();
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
      const hasValidDoc = documents.list(plan.id).some((d) => typeof d.content === "string" && d.content.trim().length > 0);
      plans.update(plan.id, { status: hasValidDoc ? "completed" : plan.roadmap ? "ready" : "draft" });
      if (!headersSent) {
        return res.status(err.status || 502).json({ error: err.message });
      }
      res.write(`\n\n__SPECKRAF_ERROR__:${err.message}`);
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
        autoContinue: true,
        onDelta: (d) => {
          res.write(`data: ${JSON.stringify({ type: "text", text: d })}\n\n`);
        },
      });
      const cleaned = sanitizePrdMarkdown(full);
      if (cleaned.trim()) {
        documents.save(planId, cleaned);
        chat.add(planId, "assistant", [
          {
            type: "text",
            text: msg(plan.language, "PRD telah dikemas kini mengikut permintaan anda.", "PRD updated based on your request."),
          },
        ]);
        res.write(`data: ${JSON.stringify({ type: "finish", prd: cleaned })}\n\n`);
      } else {
        res.write(
          `data: ${JSON.stringify({ type: "error", error: msg(plan.language, "Model mengembalikan respons kosong.", "Model returned an empty response.") })}\n\n`,
        );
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
    const full = sanitizePrdMarkdown(
      await llm.complete(
        prompts.revisePrompt({ ...plan, generatedPrd: latest?.content ?? "" }, [
          { role: "user", content: instruction || msg(plan.language, "Kemas kini PRD.", "Refine PRD.") },
        ]),
        { byom, usePrdModel: true },
      ),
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

    const latestPrd = documents.latest(plan.id)?.content ?? "";
    const planAttachments = attachments.list(plan.id);

    llm
      .completeJson(prompts.tasksPrompt({ ...plan, generatedPrd: latestPrd }, planAttachments), { byom, maxTokens: 8192 })
      .then((data) => {
        const topFeatures = features.list(planId).filter((f) => !f.parentId);
        const featureByName = new Map(topFeatures.map((f) => [f.name.trim(), f.id]));
        const featureByLowerName = new Map(topFeatures.map((f) => [f.name.trim().toLowerCase(), f.id]));
        tasks.replace(
          planId,
          (data.tasks || []).map((t) => ({
            featureId: matchFeatureId(featureByName, featureByLowerName, t.featureName),
            title: t.title,
            description: t.subFeatureName ? `[${t.subFeatureName}] ${t.description || ""}`.trim() : t.description,
          })),
        );
        job.status = "done";
        job.steps[2].state = "done";
        job.doneFeatures = job.totalFeatures;
        broadcast(planId, job);
        broadcastTasks(planId);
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

    const sub = {
      sendJob: (job) => res.write(`event: job\ndata: ${JSON.stringify(job)}\n\n`),
      sendTasks: (payload) => res.write(`event: tasks\ndata: ${payload}\n\n`),
    };
    const current = jobs.get(planId);
    if (current) sub.sendJob(current);

    const set = generationSubscribers.get(planId) ?? new Set();
    set.add(sub);
    generationSubscribers.set(planId, set);

    const keepAlive = setInterval(() => res.write(": ping\n\n"), 15000);
    req.on("close", () => {
      clearInterval(keepAlive);
      set.delete(sub);
    });
  }),
);

function broadcastTasks(planId) {
  const payload = JSON.stringify({ tasks: tasks.list(planId) });
  for (const sub of generationSubscribers.get(planId) ?? []) {
    try {
      sub.sendTasks(payload);
    } catch {
      /* ignore */
    }
  }
}

function broadcast(planId, job) {
  for (const sub of generationSubscribers.get(planId) ?? []) {
    try {
      sub.sendJob(job);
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
    const latestPrd = documents.latest(plan.id)?.content ?? "";
    const planAttachments = attachments.list(plan.id);
    const data = await llm.completeJson(
      prompts.tasksPrompt({ ...plan, generatedPrd: latestPrd }, planAttachments),
      { byom, maxTokens: 8192 },
    );
    const topFeatures = features.list(plan.id).filter((f) => !f.parentId);
    const featureByName = new Map(topFeatures.map((f) => [f.name.trim(), f.id]));
    const featureByLowerName = new Map(topFeatures.map((f) => [f.name.trim().toLowerCase(), f.id]));
    tasks.replace(
      plan.id,
      (data.tasks || []).map((t) => ({
        featureId: matchFeatureId(featureByName, featureByLowerName, t.featureName),
        title: t.title,
        description: t.subFeatureName ? `[${t.subFeatureName}] ${t.description || ""}`.trim() : t.description,
      })),
    );
    broadcastTasks(plan.id);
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
    broadcastTasks(planId);
    res.json({ tasks: tasks.list(planId) });
  }),
);

planRouter.patch(
  "/plan/tasks/:taskId/status",
  asyncRoute(async (req, res) => {
    const { status } = req.body ?? {};
    const updated = tasks.setStatus(req.params.taskId, status);
    if (!updated) return res.status(404).json({ error: "Task not found / Tugas tidak ditemui" });
    broadcastTasks(updated.planId);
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

    const blueprintMermaid = buildRoadmapMermaid(plan.title || "Project", plan.roadmap);

    const en = plan.language === "en";
    const context7Lines = includeContext7
      ? [
          en ? `## Context7 Documentation Skill (Auto-Enabled)` : `## Kemahiran Dokumentasi Context7 (Aktif Automatik)`,
          en
            ? `Before implementing any library/framework API, ALWAYS invoke the \`context7\` MCP tool (\`resolve-library-id\` -> \`query-docs\`) to fetch up-to-date official documentation and examples for the stack above.`
            : `Sebelum melaksanakan sebarang kod atau API rangka kerja, SENTIASA gunakan alat MCP \`context7\` (\`resolve-library-id\` -> \`query-docs\`) untuk mendapatkan dokumentasi rasmi dan contoh terkini bagi timbunan teknologi di atas.`,
          `use context7`,
          ``,
          en
            ? `### Context7 Check & Auto-Setup (If Not Yet Installed in Agent)`
            : `### Semakan & Pemasangan Context7 (Jika Belum Terpasang di Ejen)`,
          en
            ? `First check whether \`context7\` tools (\`resolve-library-id\`, \`query-docs\`) are available in your active agent environment. If NOT installed yet, install or configure \`@upstash/context7-mcp\` before writing code:`
            : `Semak dahulu sama ada alat \`context7\` (\`resolve-library-id\`, \`query-docs\`) sudah tersedia dalam persekitaran ejen anda. Jika BELUM terpasang, pasang atau konfigurasikan \`@upstash/context7-mcp\` terlebih dahulu sebelum menulis kod:`,
          `- Claude Code: \`claude mcp add context7 -- npx -y @upstash/context7-mcp\``,
          `- Codex CLI: \`codex mcp add context7 -- npx -y @upstash/context7-mcp\``,
          `- Gemini CLI: \`gemini mcp add context7 npx -y @upstash/context7-mcp\``,
          `- OpenCode (\`opencode.json\`): \`"context7": { "type": "local", "command": ["npx", "-y", "@upstash/context7-mcp"] }\``,
          `- Cursor / Universal MCP (\`.cursor/mcp.json\` or \`.mcp.json\`):`,
          `\`\`\`json`,
          `{`,
          `  "mcpServers": {`,
          `    "context7": {`,
          `      "command": "npx",`,
          `      "args": ["-y", "@upstash/context7-mcp"]`,
          `    }`,
          `  }`,
          `}`,
          `\`\`\``,
          ``,
        ]
      : [];

    const lines = [
      `# SpecKraf Agent Execution Handoff — ${plan.title || "Project"}`,
      ``,
      `## Context & Tech Stack`,
      stackItems.length ? stackItems.join("\n") : "- Tech stack: as specified in PRD",
      ``,
      ...(blueprintMermaid
        ? [
            en ? `## Feature Blueprint (Mermaid)` : `## Pelan Ciri (Mermaid)`,
            `\`\`\`mermaid`,
            blueprintMermaid,
            `\`\`\``,
            ``,
          ]
        : []),
      ...context7Lines,
      `## Implementation Tasks`,
      `REQUIRED — Live Web Board Sync: As you work through each task below, run the \`in_progress\` curl before starting and the \`done\` curl immediately after verification so the SpecKraf web page updates automatically.`,
      ``,
      ...taskList.map((t, idx) => {
        const feat = t.featureId ? featureMap.get(t.featureId) : null;
        return [
          `${idx + 1}. [${t.status}] **${t.title}**${feat ? ` (${feat})` : ""} — \`taskId: ${t.id}\``,
          t.description ? `   - Details: ${t.description}` : null,
          `   - Start (in_progress): \`curl -s -X PATCH ${origin}/api/plan/tasks/${t.id}/status -H "Content-Type: application/json" -d '{"status":"in_progress"}'\``,
          `   - Complete (done): \`curl -s -X PATCH ${origin}/api/plan/tasks/${t.id}/status -H "Content-Type: application/json" -d '{"status":"done"}'\``,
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

function sanitizePrdMarkdown(markdown) {
  let out = String(markdown || "").trim();
  const fenceMatch = out.match(/^```(?:markdown|md)?\s*\n([\s\S]*?)\n```$/i);
  if (fenceMatch) out = fenceMatch[1].trim();
  out = out.replace(/<!--[\s\S]*?-->\s*/g, "").trim();
  return out;
}

function escapeMermaidLabel(input) {
  return String(input || "")
    .replace(/"/g, "'")
    .replace(/\s+/g, " ")
    .trim();
}

function buildRoadmapMermaid(title, roadmap) {
  const feats = roadmap?.features || [];
  if (!feats.length) return "";
  const subsByParent = new Map();
  for (const s of roadmap?.subFeatures || []) {
    if (!subsByParent.has(s.parentName)) subsByParent.set(s.parentName, []);
    subsByParent.get(s.parentName).push(s);
  }
  const lines = ["flowchart LR", `  ROOT["${escapeMermaidLabel(title || "Product")}"]`];
  feats.forEach((f, idx) => {
    const fId = `F${idx + 1}`;
    lines.push(`  ${fId}["F${idx + 1}: ${escapeMermaidLabel(f.name)}"]`);
    lines.push(`  ROOT --> ${fId}`);
    (subsByParent.get(f.name) || []).forEach((s, sIdx) => {
      const sId = `${fId}_${sIdx + 1}`;
      lines.push(`  ${sId}["${escapeMermaidLabel(s.name)}"]`);
      lines.push(`  ${fId} --> ${sId}`);
    });
  });
  return lines.join("\n");
}

function extractTitle(markdown) {
  const cleaned = sanitizePrdMarkdown(markdown);
  const lines = cleaned.split("\n");
  for (const line of lines) {
    const h1 = line.match(/^#\s+(.+)$/);
    if (!h1) continue;
    const raw = h1[1].replace(/^PRD\s*[:—-]\s*/i, "").trim();
    if (/^product requirements document(\s*\(prd\))?$/i.test(raw)) continue;
    if (raw) return raw.slice(0, 120);
  }
  return null;
}
