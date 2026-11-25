import { config } from "./config.js";
import { getProviderPreset } from "./providers.js";

/**
 * Extracts strictly non-secret model metadata (never includes `apiKey`) for server state/logging.
 */
export function sanitizeActiveModel(byom) {
  if (!byom || byom.useServerDefault === true) return null;
  const preset = getProviderPreset(byom.provider || "openai");
  const protocol = String(byom.protocol || preset.protocol || "openai").trim();
  const baseUrl = String(byom.baseUrl || preset.baseUrl || "")
    .trim()
    .replace(/\/+$/, "");
  const model = String(byom.model || "").trim();
  const prdModel = String(byom.prdModel || "").trim();
  if (!model || !baseUrl) return null;
  return {
    provider: preset.id,
    protocol,
    baseUrl,
    model,
    prdModel,
  };
}

/**
 * Resolves effective LLM runtime config from a request's BYOM payload or server `.env` fallback.
 * API keys from requests are used strictly in-memory for the upstream call and never logged or stored.
 */
export function resolveLlmConfig(byom, { usePrdModel = false } = {}) {
  const useServerDefault = !byom || byom.useServerDefault === true;

  if (useServerDefault) {
    const preset = getProviderPreset(config.llm.provider);
    return {
      source: "server",
      provider: config.llm.provider || preset.id,
      protocol: config.llm.protocol || preset.protocol,
      baseUrl: (config.llm.baseUrl || preset.baseUrl).replace(/\/+$/, ""),
      apiKey: config.llm.apiKey || "",
      requiresKey: preset.requiresKey,
      model: usePrdModel ? config.llm.prdModel || config.llm.model : config.llm.model,
    };
  }

  const preset = getProviderPreset(byom.provider || "openai");
  const protocol = byom.protocol || preset.protocol || "openai";
  const baseUrl = String(byom.baseUrl || preset.baseUrl || "")
    .trim()
    .replace(/\/+$/, "");
  const selectedModel = String(
    (usePrdModel && byom.prdModel ? byom.prdModel : byom.model) || preset.models[0]?.id || "",
  ).trim();

  return {
    source: "byom",
    provider: preset.id,
    protocol,
    baseUrl,
    apiKey: String(byom.apiKey || "").trim(),
    requiresKey: byom.requiresKey ?? preset.requiresKey,
    model: selectedModel,
  };
}

function assertReady(llmConfig) {
  if (!llmConfig.baseUrl) {
    throw Object.assign(new Error("Base URL model belum ditetapkan."), { status: 400, code: "MISSING_BASE_URL" });
  }
  if (!llmConfig.model) {
    throw Object.assign(new Error("Nama model belum dipilih."), { status: 400, code: "MISSING_MODEL" });
  }
  if (llmConfig.requiresKey && !llmConfig.apiKey) {
    throw Object.assign(
      new Error("Kunci API belum ditetapkan. Sila masukkan kunci API anda di tetapan BYOM."),
      { status: 401, code: "MISSING_API_KEY" },
    );
  }
}

function isOpenAiReasoningModel(model) {
  return /^(o1|o3|o4)(-|$)/i.test(model || "");
}

function buildOpenAiPayload(messages, { model, temperature, maxTokens, stream }) {
  const payload = {
    model,
    messages,
    stream,
  };
  if (isOpenAiReasoningModel(model)) {
    payload.max_completion_tokens = maxTokens;
  } else {
    payload.temperature = temperature;
    payload.max_tokens = maxTokens;
  }
  return payload;
}

function splitSystemMessages(messages) {
  const systemParts = [];
  const rest = [];
  for (const m of messages) {
    if (m.role === "system") {
      systemParts.push(typeof m.content === "string" ? m.content : JSON.stringify(m.content));
    } else {
      rest.push({
        role: m.role === "assistant" ? "assistant" : "user",
        content: typeof m.content === "string" ? m.content : JSON.stringify(m.content),
      });
    }
  }
  return { system: systemParts.join("\n\n"), messages: rest };
}

async function readErrorBody(res) {
  const text = await res.text().catch(() => "");
  try {
    const parsed = JSON.parse(text);
    const msg = parsed?.error?.message || parsed?.message || text;
    return String(msg).slice(0, 400);
  } catch {
    return text.slice(0, 400);
  }
}

function extractTextValue(val) {
  if (typeof val === "string") return val;
  if (Array.isArray(val)) {
    return val.map((part) => (typeof part === "string" ? part : part?.text ?? "")).join("");
  }
  return "";
}

function extractOpenAiChoiceText(choice) {
  if (!choice) return "";
  return (
    extractTextValue(choice.delta?.content) ||
    extractTextValue(choice.delta?.text) ||
    extractTextValue(choice.message?.content) ||
    extractTextValue(choice.text) ||
    ""
  );
}

/** Reads an HTTP stream line-by-line, flushing trailing decoder bytes and the final unterminated line. */
async function readStreamLines(body, onLine) {
  const reader = body.getReader();
  const decoder = new TextDecoder();
  let buffer = "";

  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    buffer += decoder.decode(value, { stream: true });
    const lines = buffer.split("\n");
    buffer = lines.pop() ?? "";
    for (const line of lines) {
      onLine(line);
    }
  }

  buffer += decoder.decode();
  if (buffer) {
    for (const line of buffer.split("\n")) {
      onLine(line);
    }
  }
}

/* ---------------------------- OpenAI Protocol ------------------------- */

async function openAiComplete(messages, llmConfig, { temperature, maxTokens, signal }) {
  const headers = { "Content-Type": "application/json" };
  if (llmConfig.apiKey) headers.Authorization = `Bearer ${llmConfig.apiKey}`;
  if (llmConfig.provider === "openrouter") {
    headers["HTTP-Referer"] = "https://github.com/speckraf/speckraf";
    headers["X-Title"] = "SpecKraf";
  }

  const res = await fetch(`${llmConfig.baseUrl}/chat/completions`, {
    method: "POST",
    headers,
    body: JSON.stringify(buildOpenAiPayload(messages, { model: llmConfig.model, temperature, maxTokens, stream: false })),
    signal,
  });

  if (!res.ok) {
    const detail = await readErrorBody(res);
    throw Object.assign(new Error(`LLM error (${res.status}): ${detail}`), { status: res.status === 401 ? 401 : 502 });
  }

  const data = await res.json();
  if (data.error) {
    const detail = data.error?.message || JSON.stringify(data.error);
    throw Object.assign(new Error(`LLM error: ${String(detail).slice(0, 400)}`), { status: 502 });
  }
  return extractOpenAiChoiceText(data.choices?.[0]);
}

async function openAiStream(messages, llmConfig, { temperature, maxTokens, onDelta, signal }) {
  const headers = { "Content-Type": "application/json" };
  if (llmConfig.apiKey) headers.Authorization = `Bearer ${llmConfig.apiKey}`;
  if (llmConfig.provider === "openrouter") {
    headers["HTTP-Referer"] = "https://github.com/speckraf/speckraf";
    headers["X-Title"] = "SpecKraf";
  }

  const res = await fetch(`${llmConfig.baseUrl}/chat/completions`, {
    method: "POST",
    headers,
    body: JSON.stringify(buildOpenAiPayload(messages, { model: llmConfig.model, temperature, maxTokens, stream: true })),
    signal,
  });

  if (!res.ok) {
    const detail = await readErrorBody(res);
    throw Object.assign(new Error(`LLM error (${res.status}): ${detail}`), { status: res.status === 401 ? 401 : 502 });
  }

  // Some OpenAI-compatible proxies ignore `stream: true` and reply with a single JSON payload.
  const contentType = res.headers.get("content-type") || "";
  if (contentType.includes("application/json")) {
    const data = await res.json();
    if (data.error) {
      const detail = data.error?.message || JSON.stringify(data.error);
      throw Object.assign(new Error(`LLM error: ${String(detail).slice(0, 400)}`), { status: 502 });
    }
    const choice = data.choices?.[0];
    const text = extractOpenAiChoiceText(choice);
    if (text) onDelta?.(text);
    const finishReason = choice?.finish_reason ?? "stop";
    return { text, finishReason, completed: finishReason !== "length" };
  }

  let full = "";
  let sawSseData = false;
  let sawDone = false;
  let finishReason = null;
  const rawLines = [];

  await readStreamLines(res.body, (line) => {
    const trimmed = line.trim();
    if (!trimmed) return;
    if (!trimmed.startsWith("data:")) {
      if (!sawSseData) rawLines.push(trimmed);
      return;
    }
    sawSseData = true;
    const payload = trimmed.slice(5).trim();
    if (!payload) return;
    if (payload === "[DONE]") {
      sawDone = true;
      return;
    }
    let chunk;
    try {
      chunk = JSON.parse(payload);
    } catch {
      return;
    }
    if (chunk.error) {
      const detail = chunk.error?.message || JSON.stringify(chunk.error);
      throw Object.assign(new Error(`LLM stream error: ${String(detail).slice(0, 400)}`), { status: 502 });
    }
    const choice = chunk.choices?.[0];
    if (choice?.finish_reason) finishReason = choice.finish_reason;
    const delta = extractOpenAiChoiceText(choice);
    if (delta) {
      full += delta;
      onDelta?.(delta);
    }
  });

  // Fallback if an upstream server omitted `Content-Type: application/json` on a non-SSE JSON body.
  if (!sawSseData && rawLines.length > 0) {
    try {
      const data = JSON.parse(rawLines.join("\n"));
      if (data.error) {
        const detail = data.error?.message || JSON.stringify(data.error);
        throw Object.assign(new Error(`LLM error: ${String(detail).slice(0, 400)}`), { status: 502 });
      }
      const choice = data.choices?.[0];
      const text = extractOpenAiChoiceText(choice);
      const fr = choice?.finish_reason ?? "stop";
      if (text) {
        onDelta?.(text);
        return { text, finishReason: fr, completed: fr !== "length" };
      }
    } catch (err) {
      if (err?.status === 502) throw err;
    }
  }

  const completed = sawDone || Boolean(finishReason && finishReason !== "length");
  return { text: full, finishReason, completed };
}

/* -------------------------- Anthropic Protocol ------------------------ */

async function anthropicComplete(messages, llmConfig, { temperature, maxTokens, signal }) {
  const { system, messages: chatMessages } = splitSystemMessages(messages);
  const res = await fetch(`${llmConfig.baseUrl}/messages`, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "x-api-key": llmConfig.apiKey,
      "anthropic-version": "2023-06-01",
    },
    body: JSON.stringify({
      model: llmConfig.model,
      max_tokens: maxTokens,
      temperature,
      ...(system ? { system } : {}),
      messages: chatMessages,
    }),
    signal,
  });

  if (!res.ok) {
    const detail = await readErrorBody(res);
    throw Object.assign(new Error(`Anthropic error (${res.status}): ${detail}`), { status: res.status === 401 ? 401 : 502 });
  }

  const data = await res.json();
  return (data.content || [])
    .filter((b) => b.type === "text")
    .map((b) => b.text)
    .join("");
}

async function anthropicStream(messages, llmConfig, { temperature, maxTokens, onDelta, signal }) {
  const { system, messages: chatMessages } = splitSystemMessages(messages);
  const res = await fetch(`${llmConfig.baseUrl}/messages`, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "x-api-key": llmConfig.apiKey,
      "anthropic-version": "2023-06-01",
    },
    body: JSON.stringify({
      model: llmConfig.model,
      max_tokens: maxTokens,
      temperature,
      stream: true,
      ...(system ? { system } : {}),
      messages: chatMessages,
    }),
    signal,
  });

  if (!res.ok) {
    const detail = await readErrorBody(res);
    throw Object.assign(new Error(`Anthropic error (${res.status}): ${detail}`), { status: res.status === 401 ? 401 : 502 });
  }

  let full = "";
  let stopReason = null;
  let sawStop = false;
  await readStreamLines(res.body, (line) => {
    const trimmed = line.trim();
    if (!trimmed.startsWith("data:")) return;
    const payload = trimmed.slice(5).trim();
    if (!payload || payload === "[DONE]") return;
    let event;
    try {
      event = JSON.parse(payload);
    } catch {
      return;
    }
    if (event.type === "content_block_delta" && event.delta?.type === "text_delta" && event.delta?.text) {
      full += event.delta.text;
      onDelta?.(event.delta.text);
    } else if (event.type === "message_delta" && event.delta?.stop_reason) {
      stopReason = event.delta.stop_reason;
    } else if (event.type === "message_stop") {
      sawStop = true;
    } else if (event.type === "error") {
      throw Object.assign(new Error(event.error?.message || "Anthropic stream error"), { status: 502 });
    }
  });
  const completed = (sawStop && stopReason !== "max_tokens") || Boolean(stopReason && stopReason !== "max_tokens");
  return { text: full, finishReason: stopReason === "max_tokens" ? "length" : stopReason, completed };
}

/* --------------------------- Gemini Protocol -------------------------- */

function toGeminiBody(messages, { temperature, maxTokens }) {
  const { system, messages: chatMessages } = splitSystemMessages(messages);
  return {
    ...(system ? { systemInstruction: { parts: [{ text: system }] } } : {}),
    contents: chatMessages.map((m) => ({
      role: m.role === "assistant" ? "model" : "user",
      parts: [{ text: m.content }],
    })),
    generationConfig: {
      temperature,
      maxOutputTokens: maxTokens,
    },
  };
}

async function geminiComplete(messages, llmConfig, { temperature, maxTokens, signal }) {
  const url = `${llmConfig.baseUrl}/models/${encodeURIComponent(llmConfig.model)}:generateContent`;
  const res = await fetch(url, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "x-goog-api-key": llmConfig.apiKey,
    },
    body: JSON.stringify(toGeminiBody(messages, { temperature, maxTokens })),
    signal,
  });

  if (!res.ok) {
    const detail = await readErrorBody(res);
    throw Object.assign(new Error(`Gemini error (${res.status}): ${detail}`), { status: res.status === 401 ? 401 : 502 });
  }

  const data = await res.json();
  return (data.candidates?.[0]?.content?.parts || []).map((p) => p.text || "").join("");
}

async function geminiStream(messages, llmConfig, { temperature, maxTokens, onDelta, signal }) {
  const url = `${llmConfig.baseUrl}/models/${encodeURIComponent(llmConfig.model)}:streamGenerateContent?alt=sse`;
  const res = await fetch(url, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "x-goog-api-key": llmConfig.apiKey,
    },
    body: JSON.stringify(toGeminiBody(messages, { temperature, maxTokens })),
    signal,
  });

  if (!res.ok) {
    const detail = await readErrorBody(res);
    throw Object.assign(new Error(`Gemini error (${res.status}): ${detail}`), { status: res.status === 401 ? 401 : 502 });
  }

  let full = "";
  let finishReason = null;
  await readStreamLines(res.body, (line) => {
    const trimmed = line.trim();
    if (!trimmed.startsWith("data:")) return;
    const payload = trimmed.slice(5).trim();
    let chunk;
    try {
      chunk = JSON.parse(payload);
    } catch {
      return;
    }
    if (chunk.error) {
      throw Object.assign(new Error(chunk.error?.message || "Gemini stream error"), { status: 502 });
    }
    const candidate = chunk.candidates?.[0];
    if (candidate?.finishReason) finishReason = candidate.finishReason;
    const text = (candidate?.content?.parts || []).map((p) => p.text || "").join("");
    if (text) {
      full += text;
      onDelta?.(text);
    }
  });
  const completed = Boolean(finishReason && finishReason !== "MAX_TOKENS");
  return { text: full, finishReason: finishReason === "MAX_TOKENS" ? "length" : finishReason, completed };
}

/* ----------------------------- Public API ----------------------------- */

/** One-shot completion returning the full text across any supported BYOM protocol. */
export async function complete(messages, { byom, usePrdModel = false, model, temperature = 0.4, maxTokens = 4096, signal } = {}) {
  const llmConfig = resolveLlmConfig(byom, { usePrdModel });
  if (model) llmConfig.model = model;
  assertReady(llmConfig);
  console.log(`[llm] complete · ${llmConfig.provider} (${llmConfig.baseUrl} · ${llmConfig.model})`);

  if (llmConfig.protocol === "anthropic") {
    return anthropicComplete(messages, llmConfig, { temperature, maxTokens, signal });
  }
  if (llmConfig.protocol === "gemini") {
    return geminiComplete(messages, llmConfig, { temperature, maxTokens, signal });
  }
  return openAiComplete(messages, llmConfig, { temperature, maxTokens, signal });
}

/** One-shot completion that must return JSON; strips reasoning blocks, repairs common LLM JSON quirks, and retries once if needed. */
export async function completeJson(messages, opts = {}) {
  const text = await complete(messages, { ...opts, temperature: opts.temperature ?? 0.25 });
  try {
    return parseJson(text);
  } catch (firstErr) {
    // Attempt one deterministic LLM repair pass for malformed/unescaped-quote JSON from any BYOM provider.
    if (opts.skipRepair) throw firstErr;
    const repairMessages = [
      {
        role: "system",
        content:
          "You fix malformed JSON. Return ONLY valid, strictly parseable JSON matching the original intent. Escape any inner double quotes inside string values and remove trailing commas. Output nothing except the JSON.",
      },
      {
        role: "user",
        content: `Fix this invalid JSON (error: ${firstErr.message}):\n\n${text.slice(0, 12000)}`,
      },
    ];
    try {
      const repaired = await complete(repairMessages, {
        ...opts,
        skipRepair: true,
        temperature: 0,
        maxTokens: Math.max(opts.maxTokens || 2048, 4096),
      });
      return parseJson(repaired);
    } catch {
      throw firstErr;
    }
  }
}

/** Extracts the first balanced `{...}` or `[...]` block while respecting string literals. */
function extractBalancedJson(input) {
  const start = input.search(/[[{]/);
  if (start === -1) return null;
  let depth = 0;
  let inString = false;
  let escaped = false;
  for (let i = start; i < input.length; i++) {
    const ch = input[i];
    if (inString) {
      if (escaped) {
        escaped = false;
      } else if (ch === "\\") {
        escaped = true;
      } else if (ch === '"') {
        inString = false;
      }
      continue;
    }
    if (ch === '"') {
      inString = true;
    } else if (ch === "{" || ch === "[") {
      depth++;
    } else if (ch === "}" || ch === "]") {
      depth--;
      if (depth === 0) {
        return input.slice(start, i + 1);
      }
    }
  }
  const end = Math.max(input.lastIndexOf("}"), input.lastIndexOf("]"));
  return end > start ? input.slice(start, end + 1) : null;
}

/** Repairs common syntax errors outside/inside JSON strings (trailing commas, unescaped newlines/tabs). */
function sanitizeJsonCandidate(candidate) {
  let out = "";
  let inString = false;
  let escaped = false;
  for (let i = 0; i < candidate.length; i++) {
    const ch = candidate[i];
    if (inString) {
      if (escaped) {
        out += ch;
        escaped = false;
        continue;
      }
      if (ch === "\\") {
        out += ch;
        escaped = true;
        continue;
      }
      if (ch === '"') {
        inString = false;
        out += ch;
        continue;
      }
      if (ch === "\n") {
        out += "\\n";
        continue;
      }
      if (ch === "\r") {
        out += "\\r";
        continue;
      }
      if (ch === "\t") {
        out += "\\t";
        continue;
      }
      out += ch;
      continue;
    }
    if (ch === '"') {
      inString = true;
    }
    out += ch;
  }
  // Remove trailing commas before `}` or `]` outside strings.
  return out.replace(/,\s*([}\]])/g, "$1");
}

export function parseJson(text) {
  const withoutThink = String(text)
    .replace(/<think>[\s\S]*?<\/think>/gi, "")
    .trim();

  // Prefer fenced ```json ... ``` block anywhere inside prose if present.
  const fencedMatch = withoutThink.match(/```(?:json)?\s*([\s\S]*?)```/i);
  const cleaned = (fencedMatch ? fencedMatch[1] : withoutThink)
    .replace(/^```(?:json)?/i, "")
    .replace(/```$/i, "")
    .trim();

  const tryParse = (str) => {
    try {
      return { ok: true, value: JSON.parse(str) };
    } catch (err) {
      return { ok: false, error: err };
    }
  };

  const direct = tryParse(cleaned);
  if (direct.ok) return direct.value;

  const extracted = extractBalancedJson(cleaned) ?? cleaned;
  const fromExtract = tryParse(extracted);
  if (fromExtract.ok) return fromExtract.value;

  const sanitized = sanitizeJsonCandidate(extracted);
  const fromSanitized = tryParse(sanitized);
  if (fromSanitized.ok) return fromSanitized.value;

  const reason = fromSanitized.error instanceof Error ? fromSanitized.error.message : "Invalid JSON";
  throw Object.assign(new Error(`Model did not return valid JSON (${reason}; received: "${cleaned.slice(0, 80)}")`), {
    status: 502,
    raw: text.slice(0, 300),
  });
}

function resolveStreamMaxTokens(llmConfig, requestedMaxTokens) {
  if (requestedMaxTokens !== 8192) return requestedMaxTokens;
  if (llmConfig.protocol === "gemini" || llmConfig.protocol === "anthropic") return 16384;
  if (/^(gpt-4\.1|gpt-4o|o1|o3|o4|deepseek-reasoner)/i.test(llmConfig.model || "")) return 16384;
  return requestedMaxTokens;
}

function stripBoundaryOverlap(existing, addition) {
  if (!existing || !addition) return addition;
  const tail = existing.slice(-200);
  const maxCheck = Math.min(tail.length, addition.length);
  for (let len = maxCheck; len >= 12; len--) {
    if (tail.endsWith(addition.slice(0, len))) {
      return addition.slice(len);
    }
  }
  return addition;
}

async function runProtocolStream(messages, llmConfig, opts) {
  if (llmConfig.protocol === "anthropic") return anthropicStream(messages, llmConfig, opts);
  if (llmConfig.protocol === "gemini") return geminiStream(messages, llmConfig, opts);
  return openAiStream(messages, llmConfig, opts);
}

/**
 * Streaming completion across any supported BYOM protocol, with:
 * - non-streaming fallback when stream yields empty text, and
 * - automatic seamless continuation (`autoContinue: true`) when cut off by token limits (`length` / `MAX_TOKENS`) or mid-stream EOF.
 */
export async function stream(
  messages,
  { byom, usePrdModel = false, model, temperature = 0.5, maxTokens = 8192, autoContinue = false, onDelta, signal } = {},
) {
  const llmConfig = resolveLlmConfig(byom, { usePrdModel });
  if (model) llmConfig.model = model;
  assertReady(llmConfig);
  console.log(`[llm] stream · ${llmConfig.provider} (${llmConfig.baseUrl} · ${llmConfig.model})`);

  const effectiveMaxTokens = resolveStreamMaxTokens(llmConfig, maxTokens);
  const first = await runProtocolStream(messages, llmConfig, {
    temperature,
    maxTokens: effectiveMaxTokens,
    onDelta,
    signal,
  });

  let full = first.text || "";

  if (!full.trim()) {
    const fallback = await complete(messages, {
      byom,
      usePrdModel,
      model,
      temperature,
      maxTokens: effectiveMaxTokens,
      signal,
    });
    if (fallback && fallback.trim()) {
      onDelta?.(fallback);
      return fallback;
    }
    throw Object.assign(
      new Error("Model mengembalikan respons kosong. Sila cuba lagi atau semak tetapan model AI anda."),
      { status: 502, code: "EMPTY_RESPONSE" },
    );
  }

  let needsContinue = autoContinue && (first.finishReason === "length" || !first.completed);
  const maxContinuations = 3;

  for (let pass = 0; pass < maxContinuations && needsContinue; pass++) {
    const assistantContext = full.length > 20000 ? `[...earlier sections omitted...]\n\n${full.slice(-16000)}` : full;
    const contMessages = [
      ...messages,
      { role: "assistant", content: assistantContext },
      {
        role: "user",
        content:
          "Sambung / Continue IMMEDIATELY from the exact last character of your previous response without repeating any prior text, headings, or preamble, and without ```markdown fences. Complete all remaining sections cleanly.",
      },
    ];

    let leadBuf = "";
    let leadFlushed = false;
    const flushLead = () => {
      if (leadFlushed) return;
      leadFlushed = true;
      const trimmed = stripBoundaryOverlap(full, leadBuf);
      if (trimmed) {
        full += trimmed;
        onDelta?.(trimmed);
      }
    };

    const next = await runProtocolStream(contMessages, llmConfig, {
      temperature,
      maxTokens: effectiveMaxTokens,
      signal,
      onDelta: (delta) => {
        if (!delta) return;
        if (!leadFlushed) {
          leadBuf += delta;
          if (leadBuf.length >= 160) flushLead();
          return;
        }
        full += delta;
        onDelta?.(delta);
      },
    });
    if (!leadFlushed) flushLead();

    const addedChars = (next.text || "").trim().length;
    if (addedChars === 0) break;
    needsContinue = next.finishReason === "length" || !next.completed;
  }

  return full;
}

/** Lightweight connectivity and credential check for BYOM configuration. */
export async function testConnection(byom) {
  const llmConfig = resolveLlmConfig(byom);
  assertReady(llmConfig);
  const started = Date.now();
  const reply = await complete([{ role: "user", content: "Reply with exactly: OK" }], {
    byom,
    temperature: 0,
    maxTokens: 24,
  });
  return {
    ok: true,
    provider: llmConfig.provider,
    model: llmConfig.model,
    protocol: llmConfig.protocol,
    latencyMs: Date.now() - started,
    reply: reply.trim().slice(0, 80),
  };
}
