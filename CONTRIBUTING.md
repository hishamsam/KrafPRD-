# Contributing to KrafPRD

Thanks for helping improve KrafPRD! KrafPRD is a full-stack Rust open-source application (Axum + SQLx server and Leptos WASM client). Please review our [Code of Conduct](./CODE_OF_CONDUCT.md) and [Security Policy](./SECURITY.md) when participating.

## Setup

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk          # or download a prebuilt release
npm install                  # Playwright only
```

## Daily workflow

```bash
npm run check                # type-level check for both crates
npm test                     # Rust unit tests
npm run dev                  # Trunk build + Axum server on :8787
npm run test:e2e             # build + full browser E2E
```

## Code layout

- `crates/server/src/llm.rs` — BYOM resolution, three upstream protocols, streaming, JSON repair and auto-continue.
- `crates/server/src/prompts/` — bilingual prompt templates (`ms` and `en`).
- `crates/server/src/db.rs` — all SQLite access (parameterised queries only).
- `crates/server/src/routes/` — HTTP handlers; static paths are registered before `/plan/{id}` so they are not shadowed.
- `crates/app/src/pages/` — Leptos pages; async work uses `leptos::task::spawn_local`.
- `crates/app/src/api.rs` — typed API client plus browser streaming (`ReadableStream`) and `EventSource`.
- `crates/markdown/` — pure renderer with unit tests; no browser dependencies.

## Conventions

- Keep UI strings bilingual and add them to `crates/app/src/i18n.rs`.
- Do not disable buttons while a background save is in flight: blurring a text field to click the button would swallow the click.
- All API errors return `{ "error": "..." }` with an appropriate HTTP status.
- Use `sqlx::query` with static SQL strings and bind parameters. Dynamic table/column names are not allowed by SQLx 0.9's `SqlSafeStr`; use a `QueryBuilder` when the shape is genuinely dynamic.
- Do not log or persist BYOM API keys.

## Tests

Before opening a PR, run `npm run check`, `npm test` and `npm run test:e2e`. Add Rust unit tests for parsing/protocol helpers and Playwright tests for user-visible flows.
