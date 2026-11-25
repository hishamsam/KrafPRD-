import { Router } from "express";
import { config } from "../config.js";
import { settings } from "../db.js";
import { PROVIDERS } from "../providers.js";
import * as llm from "../llm.js";

export const llmRouter = Router();

llmRouter.get("/llm/providers", (_req, res) => {
  res.json({
    providers: PROVIDERS,
    serverDefault: {
      configured: config.llm.configured,
      provider: config.llm.provider,
      baseUrl: config.llm.baseUrl,
      model: config.llm.model,
      prdModel: config.llm.prdModel,
    },
    activeModel: settings.get("active_llm"),
  });
});

llmRouter.post("/llm/active", (req, res) => {
  const { provider, protocol, baseUrl, model, prdModel } = req.body ?? {};
  const meta = llm.sanitizeActiveModel({ provider, protocol, baseUrl, model, prdModel });
  if (!meta) {
    return res.status(400).json({ error: "Model and baseUrl are required" });
  }
  const prev = settings.get("active_llm");
  settings.set("active_llm", meta);
  if (!prev || prev.provider !== meta.provider || prev.baseUrl !== meta.baseUrl || prev.model !== meta.model) {
    console.log(`Active LLM (BYOM): ${meta.provider} (${meta.baseUrl} · ${meta.model})`);
  }
  res.json({ ok: true, activeModel: meta });
});

llmRouter.post("/llm/test", async (req, res, next) => {
  try {
    const result = await llm.testConnection(req.body?.byom);
    res.json(result);
  } catch (err) {
    next(err);
  }
});
