<p align="center">
  <img src="docs/logo.png" alt="KrafPRD mascot logo" width="168" height="168">
</p>

# KrafPRD

**KrafPRD** is an open-source (MIT) **Bring Your Own Model (BYOM)** specification studio that turns a rough product idea into a structured tech stack, discovery answers, an interactive feature blueprint, an implementation-ready PRD, and actionable engineering tasks — strictly in **Bahasa Melayu (`ms`)** and **English (`en`)**.

```
Idea  →  Tech Stack  →  Discovery Questions  →  Feature Blueprint  →  PRD (+ AI Chat Revise & Tasks)
```

The application is **full-stack Rust**: an Axum/SQLx API server and a Leptos WebAssembly client compiled with Trunk. It serves both the API and the built SPA from a single origin.

## Architecture

| Layer | Stack |
| --- | --- |
| Client | Rust · Leptos 0.8 (CSR/WASM) · Trunk · hand-authored CSS design system |
| Server | Rust · Axum 0.8 · Tokio · tower-http |
| Database | SQLite via SQLx 0.9 (WAL, bundled, zero native binary dependencies) |
| LLM Engine | Native async HTTP (`reqwest` + rustls) with OpenAI-compatible, Anthropic Messages and Gemini protocols |
| Streaming | Plain-text PRD stream + SSE for chat revision and task generation |
| Tests | Rust unit tests, Playwright E2E against a local mock model |

Workspace layout:

```text
crates/
  server/     Axum API, SQLx repository, prompts, BYOM LLM engine
  app/        Leptos CSR client (index.html, assets/style.css, Trunk.toml)
  markdown/   Dependency-free Markdown renderer shared by the PRD view
scripts/      Mock LLM server and API smoke test
tests/        Playwright end-to-end test suite
docs/         Architecture decision records and deployment guides
```

## Quick Start (Docker)

The fastest way to self-host KrafPRD is with Docker Compose:

```bash
cp .env.example .env   # optional — works out of the box with browser BYOM
docker compose up -d
```

Then open `http://localhost:8787`. All open-source features (unlimited PRDs, PDF export, and Full Agent Execution Handoff) are unlocked by default in self-hosted mode.

## Prerequisites (Local Development)

- Rust stable with the `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`)
- Trunk 0.22+ (`cargo install trunk` or a prebuilt binary)
- Node.js 22.5+ (only for the Playwright E2E runner)

## Quick Start

```bash
# Development: builds the WASM client, then starts the API on :8787
npm run dev

# Or run the two halves separately
npm run dev:client        # Trunk dev server on :5173, proxies /api → :8787
npm run dev:server        # Rust API on :8787

# Production build (single origin): static SPA served by Axum
npm run build
npm start
```

- Client dev server: `http://localhost:5173`
- API server: `http://localhost:8787`
- Health check: `GET /api/health`

Environment variables (all optional — see [.env.example](./.env.example)):

| Variable | Default | Purpose |
| --- | --- | --- |
| `PORT` | `8787` | API listen port |
| `DATA_DIR` | `./data` | Directory for `prd.sqlite` |
| `KRAFPRD_STATIC_DIR` | `crates/app/dist` | Built SPA directory served by Axum |
| `APP_ORIGIN` | `http://localhost:8787` | Allowed CORS origin, cookies, and OAuth/Stripe base URL |
| `KRAFPRD_SELF_HOSTED` | `true` | Open-source mode (unlimited PRDs, PDF export, Full Agent Handoff) |
| `LLM_PROVIDER` | `openai` | Fallback provider when BYOM is not configured |
| `LLM_PROTOCOL` | from preset | `openai`, `anthropic` or `gemini` |
| `OPENAI_BASE_URL` | from preset | Fallback API base URL (e.g. Ollama `http://localhost:11434/v1`) |
| `OPENAI_API_KEY` | empty | Fallback API key |
| `OPENAI_MODEL` | preset default | Fallback primary model |
| `OPENAI_PRD_MODEL` | `OPENAI_MODEL` | Fallback PRD writer model |
| `ALLOW_PASSWORD_AUTH` | `true` | Enables email/password auth alongside Google OAuth |
| `BETTER_AUTH_SECRET` | dev fallback | Signing secret for the Better Auth Rust engine (set a 32+ char secret in production) |
| `GOOGLE_CLIENT_ID` / `_SECRET` | empty | Optional Google OAuth 2.0 login |
| `ADMIN_EMAILS` | empty | Comma-separated emails auto-elevated to `admin` role |
| `ADMIN_KEY` | empty | Enables `X-Admin-Key`-guarded endpoints; empty = disabled |
| `KRAFPRD_MOCK_UPSTREAM` | unset | Dev-only proxy target for `/api/mock/*` (E2E) |
| `UMAMI_SCRIPT_URL` | empty | Umami tracker script URL (e.g. `https://analytics.example.com/script.js`); needs `UMAMI_WEBSITE_ID` |
| `UMAMI_WEBSITE_ID` | empty | Umami website ID injected as `data-website-id` |

## Analytics (Umami)

KrafPRD injects the [Umami](https://umami.is) tracker into the served SPA shell at runtime (before `</head>`), so the same image works with or without analytics. Umami is cookie-free and the tracker follows History API route changes automatically; no extra pageview calls are needed.

To self-host Umami next to KrafPRD, add these to `.env` (both secrets: `openssl rand -hex 32`):

```dotenv
UMAMI_APP_SECRET=<random hex>
UMAMI_DB_PASSWORD=<random hex>
# UMAMI_PORT=3000
```

Start both stacks:

```bash
docker compose -f docker-compose.yml -f docker-compose.analytics.yml up -d
```

Then open `http://localhost:3000` (default `admin` / `umami`, you must change the password), add the website `http://localhost:8787`, and copy its website ID into `.env`:

```dotenv
UMAMI_SCRIPT_URL=http://localhost:3000/script.js
UMAMI_WEBSITE_ID=<website id from Umami>
```

Recreate the app so the new env is picked up:

```bash
docker compose -f docker-compose.yml -f docker-compose.analytics.yml up -d krafprd
```

`UMAMI_SCRIPT_URL` must be reachable from the browser, not from inside the Docker network — use your public Umami URL in production (for example `https://analytics.example.com/script.js`).

## Open-Source & Self-Hosted by Default

KrafPRD is 100% open source (MIT) with zero feature paywalls or quotas:

- Unlimited PRD generation, PDF export, and **Full Agent Execution Handoff** (`GET /api/plan/{id}/agent-handoff`) are unlocked out of the box for anonymous and signed-in users alike.
- You can use KrafPRD immediately without creating an account, or optionally register local accounts (or enable Google OAuth) to organize saved plans per user and manage workspace roles in `/dashboard` and `/admin`.
- Authentication and role-based access control use the Better Auth protocol (Rust port) with two roles: `admin` (administration: analytics, user management, role changes) and `user` (own plans and workspace). Standard endpoints are mounted under `/api/auth/*` (for example `/api/auth/sign-up/email`, `/api/auth/sign-in/email`, `/api/auth/get-session`, `/api/auth/admin/set-role`).

## BYOM

API keys stay in browser `localStorage` and are attached per request; they are never written to SQLite or logged. Ten provider presets are bundled: OpenAI, Anthropic Claude, DeepSeek, Google Gemini, OpenRouter, Groq, xAI Grok, Mistral, Ollama and a custom OpenAI-compatible endpoint. A separate PRD-writer model can be selected.

## Verification

```bash
npm run check       # cargo check (host server + wasm client)
npm test            # Rust unit tests
npm run test:e2e    # build + Playwright (starts mock LLM + server automatically)
```

The E2E suite exercises discovery questions, tech recommendation, feature blueprint editing, streamed PRD generation with auto-continue, Mermaid rendering, chat revision, versioning, task generation/status sync, the tasks board, bilingual UI, theme persistence and saved-plan deep links.

For a quick API-only check with the mock model:

```bash
python3 scripts/mock_llm.py &
KRAFPRD_MOCK_UPSTREAM=http://127.0.0.1:8899 npm start &
bash scripts/smoke.sh
```

## Usage Guides

- [User Guide (English)](./docs/USAGE.md)
- [Panduan Pengguna (Bahasa Melayu)](./docs/PANDUAN-PENGGUNAAN.md)

## Design System

See [DESIGN.md](./docs/DESIGN.md). Redesigned with Hallmark (`Terrazzo` theme, `modern-minimal`, `app` scope): Off-white warm stone paper (`light`) and Black stone (`dark`) OKLCH palettes, `Syne` + `Onest` + `JetBrains Mono`, `0px` architectural corners, `2px` ink rules, and a single rust signal.

## Contributing & Community

Contributions are welcome! Please read [CONTRIBUTING.md](./CONTRIBUTING.md), [CODE_OF_CONDUCT.md](./CODE_OF_CONDUCT.md), and [SECURITY.md](./SECURITY.md) before opening an issue or pull request.

## License

MIT — see [LICENSE](./LICENSE).
