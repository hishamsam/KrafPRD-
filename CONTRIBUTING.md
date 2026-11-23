# Contributing to SpecKraf

SpecKraf is an open-source (MIT) Bring Your Own Model (BYOM) product specification & PRD studio supporting **Bahasa Melayu (`ms`)** and **English (`en`)**.

## Development Setup

Requirements:
- Node.js `>= 22.5.0` (uses built-in `node:sqlite`)

```bash
npm install
cp server/.env.example server/.env
npm run dev
```

## Guidelines

1. **Bilingual Parity**: Every UI string added to `client/src/lib/i18n.tsx` must have both `ms` (Bahasa Melayu — not Bahasa Indonesia) and `en` (English) translations.
2. **BYOM Compatibility**: Any new LLM-backed route should accept `byom` via `llm.resolveLlmConfig(byom)` so OpenAI, Anthropic Claude, DeepSeek, Google Gemini, OpenRouter, Groq, xAI, Mistral, Ollama, and custom endpoints work uniformly.
3. **Never Persist User Keys**: User-supplied API keys live in browser `localStorage` only and must never be logged or stored in SQLite.
4. **Verify Before PR**: Run `npm run build` (which runs `tsc --noEmit && vite build`) and ensure zero errors.
