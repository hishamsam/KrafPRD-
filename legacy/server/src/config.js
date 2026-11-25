import "dotenv/config";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { getProviderPreset } from "./providers.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const provider = process.env.LLM_PROVIDER || "openai";
const preset = getProviderPreset(provider);
const baseUrl = (process.env.OPENAI_BASE_URL || preset.baseUrl || "https://api.openai.com/v1").replace(/\/+$/, "");
const apiKey = process.env.OPENAI_API_KEY || "";
const model = process.env.OPENAI_MODEL || preset.models[0]?.id || "";
const prdModel = process.env.OPENAI_PRD_MODEL || model;

const configured = Boolean(
  apiKey ||
    (provider === "ollama" && model) ||
    (provider === "custom" && process.env.OPENAI_BASE_URL && model),
);

export const config = {
  port: Number(process.env.PORT || 8787),
  dataDir: path.resolve(here, "..", process.env.DATA_DIR || "./data"),
  llm: {
    provider,
    protocol: process.env.LLM_PROTOCOL || preset.protocol || "openai",
    baseUrl,
    apiKey,
    model,
    prdModel,
    configured,
  },
};
