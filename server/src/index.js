import express from "express";
import cors from "cors";
import path from "node:path";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import { config } from "./config.js";
import { planRouter } from "./routes/plan.js";
import { llmRouter } from "./routes/llm.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const app = express();

app.use(cors());
app.use(express.json({ limit: "4mb" }));

app.get("/api/health", (_req, res) => res.json({ ok: true, brand: "SpecKraf" }));
app.use("/api", llmRouter);
app.use("/api", planRouter);

// Serve the built client (after `npm run build`) so the whole app runs on one origin.
const clientDist = path.resolve(here, "../../client/dist");
if (fs.existsSync(clientDist)) {
  app.use(express.static(clientDist));
  app.get("*", (_req, res) => res.sendFile(path.join(clientDist, "index.html")));
}

// eslint-disable-next-line no-unused-vars
app.use((err, _req, res, _next) => {
  console.error("[api]", err.message || err);
  res.status(err.status || 500).json({ error: err.message || "Internal server error" });
});

app.listen(config.port, () => {
  console.log(`SpecKraf server listening on http://localhost:${config.port}`);
  console.log(`Fallback LLM: ${config.llm.provider} (${config.llm.baseUrl} · ${config.llm.model})`);
  if (!config.llm.apiKey) {
    console.log("BYOM mode active — users can configure OpenAI, Claude, DeepSeek, Gemini, Ollama, or custom keys in the UI.");
  }
});
