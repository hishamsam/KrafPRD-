# SpecKraf

**SpecKraf** is an open-source (MIT) **Bring Your Own Model (BYOM)** specification studio that turns a rough product idea into a structured tech stack, discovery answers, interactive feature blueprint, implementation-ready PRD, and actionable engineering tasks — strictly in **Bahasa Melayu (`ms`)** and **English (`en`)**.

```
Idea  →  Tech Stack  →  Discovery Questions  →  Feature Blueprint  →  PRD (+ AI Chat Revise & Tasks)
```

## Key Features

- **Bring Your Own Model (BYOM) Across Every Workflow**:
  - **OpenAI (ChatGPT)**: `gpt-4.1`, `gpt-4.1-mini`, `gpt-4o`, `gpt-4o-mini`, `o4-mini`, `o3-mini`
  - **Anthropic (Claude)**: Native `/v1/messages` + SSE streaming (`claude-sonnet-4-5`, `claude-opus-4-1`, `claude-3-7-sonnet-latest`, `claude-3-5-haiku-latest`)
  - **DeepSeek**: `deepseek-chat`, `deepseek-reasoner` (automatic `<think>` stripping for JSON steps)
  - **Google Gemini**: Native Gemini API + SSE streaming (`gemini-2.5-pro`, `gemini-2.5-flash`, `gemini-2.0-flash`)
  - **OpenRouter, Groq, xAI (Grok), Mistral AI**
  - **Ollama (Local / Private)** & **Custom OpenAI-Compatible Endpoints**
  - Optional separate **PRD Writer Model** (e.g., fast model for discovery/tasks, flagship model for PRD writing).
  - Live **Test Connection** check directly inside the BYOM drawer.
  - Browser-only key storage (`localStorage`); API keys are never written to SQLite.
- **Strictly Bilingual (`BM` | `EN`)**:
  - Instant UI + prompt language switching between **Bahasa Melayu** and **English**.
- **Full PRD Studio**:
  - Interactive SVG Bezier Feature Blueprint (`PRD → Features → Sub-features`) + List view.
  - Live streaming PRD Markdown with section outline navigation, inline editor, version history, `.md` export, and clipboard copy.
  - Streaming AI chat revision sidebar + interactive feature-grouped implementation checklist.
- **Light & Dark Themes**:
  - Mineral Alabaster (light) & Obsidian Slate (dark) OKLCH palettes.

## Architecture

| Layer | Stack |
| --- | --- |
| Client | React 18 + Vite + TypeScript + Tailwind CSS v4 |
| Server | Node.js (`>=22.5`) + Express |
| Database | Built-in `node:sqlite` (`DatabaseSync`) — zero native binary dependencies |
| LLM Engine | Multi-protocol (`openai`, `anthropic`, `gemini`) with request-scoped BYOM or optional `.env` fallback |

## Quick Start

Requires **Node.js >= 22.5.0**.

```bash
npm install
cp server/.env.example server/.env   # optional if using BYOM in the browser UI
npm run dev
```

- Client dev server: `http://localhost:5173`
- API server: `http://localhost:8787` (proxied automatically under `/api`)

### Production Build (Single Origin)

```bash
npm run build
npm start
```

## License

MIT — see [LICENSE](./LICENSE).
