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
legacy/       Original Node/React implementation (kept for reference only)
scripts/      Mock LLM server and API smoke test
```

## Prerequisites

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

Environment variables (all optional):

| Variable | Default | Purpose |
| --- | --- | --- |
| `PORT` | `8787` | API listen port |
| `DATA_DIR` | `./data` | Directory for `prd.sqlite` |
| `KRAFPRD_STATIC_DIR` | `crates/app/dist` | Built SPA directory served by Axum |
| `LLM_PROVIDER` | `openai` | Fallback provider when BYOM is not configured |
| `LLM_PROTOCOL` | from preset | `openai`, `anthropic` or `gemini` |
| `OPENAI_BASE_URL` | from preset | Fallback API base URL |
| `OPENAI_API_KEY` | empty | Fallback API key |
| `OPENAI_MODEL` | preset default | Fallback primary model |
| `OPENAI_PRD_MODEL` | `OPENAI_MODEL` | Fallback PRD writer model |
| `KRAFPRD_MOCK_UPSTREAM` | unset | Dev-only proxy target for `/api/mock/*` (E2E) |
| `APP_ORIGIN` | `http://localhost:8787` | Allowed CORS origin and Stripe success/cancel base URL |
| `ADMIN_KEY` | empty | Enables `X-Admin-Key`-guarded endpoints; empty = they do not exist |
| `STRIPE_SECRET_KEY` | empty | Enables paid handoff checkout when set |
| `STRIPE_WEBHOOK_SECRET` | empty | Verifies `POST /api/billing/webhook` |
| `STRIPE_PRICE_HANDOFF` / `_PRD_BUNDLE` / `_BOTH` | empty | One-time Stripe price ids |

## Paid handoff (optional)

The free/BYOK flow is unchanged and never requires an account. Only the **Agent
Execution Handoff** (`GET /api/plan/{id}/agent-handoff`) is gated: without a
purchase it returns a short labelled preview; a purchase unlocks the full
agent prompt, Context7 setup, PRD reference and task details.

- `POST /api/plan/{id}/purchase-link` `{"feature":"handoff"}` → Stripe Checkout URL
- `POST /api/billing/webhook` → Stripe `checkout.session.completed` (signature verified in-process)
- `GET /api/plan/{id}/entitlements` → `{features, handoffToken, paymentsEnabled}`

With no Stripe env vars, the app runs exactly as before and the buy button
reports that payments are not configured.

### Recovery & support (no accounts)

A purchase gets an opaque `claim_secret` and the tasks page shows
`GET /api/claim/{secret}` — the buyer's only way back if they lose the device.
There is no account to manage.

Admin (all 404 when `ADMIN_KEY` is unset, guarded by the `X-Admin-Key` header):

```bash
curl -H "X-Admin-Key: $ADMIN_KEY" "localhost:8787/api/admin/purchases?email=buyer@example.com"
curl -X POST -H "X-Admin-Key: $ADMIN_KEY" "localhost:8787/api/admin/purchases/<stripeId>/rotate"
```

`rotate` invalidates the old link and returns the new one. Use the Stripe
dashboard for revenue, refunds and tax.

To reuse a database created by the legacy Node server, start with `DATA_DIR=./legacy/server/data`. The SQLx migration is idempotent and adds any missing columns.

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

## Design System

See [DESIGN.md](./DESIGN.md). Light "Mineral Alabaster" and dark "Obsidian Slate" OKLCH palettes, a single cobalt accent reserved for active states, 1.75px authored SVG icons, and a sticky operation-mode workbench.

## License

MIT — see [LICENSE](./LICENSE).
