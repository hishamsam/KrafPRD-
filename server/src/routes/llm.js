import { Router } from "express";
import { config } from "../config.js";
import { PROVIDERS } from "../providers.js";
import * as llm from "../llm.js";

export const llmRouter = Router();

llmRouter.get("/llm/providers", (_req, res) => {
  res.json({
    providers: PROVIDERS,
    serverDefault: {
      configured: Boolean(config.llm.apiKey || config.llm.provider === "ollama"),
      provider: config.llm.provider,
      model: config.llm.model,
      prdModel: config.llm.prdModel,
    },
  });
});

llmRouter.post("/llm/test", async (req, res, next) => {
  try {
    const result = await llm.testConnection(req.body?.byom);
    res.json(result);
  } catch (err) {
    next(err);
  }
});
