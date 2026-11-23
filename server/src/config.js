import "dotenv/config";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));

export const config = {
  port: Number(process.env.PORT || 8787),
  dataDir: path.resolve(here, "..", process.env.DATA_DIR || "./data"),
  llm: {
    provider: process.env.LLM_PROVIDER || "openai",
    protocol: process.env.LLM_PROTOCOL || "openai",
    baseUrl: (process.env.OPENAI_BASE_URL || "https://api.openai.com/v1").replace(/\/+$/, ""),
    apiKey: process.env.OPENAI_API_KEY || "",
    model: process.env.OPENAI_MODEL || "gpt-4o-mini",
    prdModel: process.env.OPENAI_PRD_MODEL || process.env.OPENAI_MODEL || "gpt-4o-mini",
  },
};
