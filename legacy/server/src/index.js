import express from "express";
import cors from "cors";
import path from "node:path";
import fs from "node:fs";
import { fileURLToPath } from "node:url";
import { config } from "./config.js";
import { settings } from "./db.js";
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

const server = app.listen(config.port, () => {
  console.log(`SpecKraf server listening on http://localhost:${config.port}`);
  const activeModel = settings.get("active_llm");
  if (config.llm.configured) {
    console.log(`Fallback LLM: ${config.llm.provider} (${config.llm.baseUrl} · ${config.llm.model})`);
  } else if (activeModel?.model) {
    console.log(`Active LLM (BYOM): ${activeModel.provider} (${activeModel.baseUrl} · ${activeModel.model})`);
  } else {
    console.log("BYOM mode active — configure your preferred AI provider & model in the UI.");
  }
});
server.requestTimeout = 600_000;
