Status: ready-for-agent

# KrafPRD Platform Refactoring, Self-Contained Auth, RM 12/Month Subscription & Agent Handoff

## Problem Statement

KrafPRD currently has three compounding problems as the codebase and product mature:

1. **Monolithic server and client modules**: Core server modules (LLM engine, prompts, RAG, and plan HTTP routes) and client pages (PRD and Tasks) have grown into multi-thousand-line files with duplicated protocol/retry/URL-encoding/formatting logic, mixed SQL and business logic, mutual UI coupling, unused i18n keys, hardcoded English strings, and a real Feature Blueprint backfill key mismatch bug.
2. **Unsustainable monetization model**: Current Stripe billing uses passwordless one-time per-Plan purchases with no user accounts, no dashboard, and no admin controls. This does not sustainably fund recurring VPS hosting costs while keeping BYOM free and fair.
3. **Incomplete BYOM key hygiene & Agent Execution Handoff**: Browser-stored BYOM API keys persist indefinitely without automatic expiry, and Agent Execution Handoff only auto-configures Context7 without guiding external coding agents to install security, Playwright E2E, and UI/UX skills.

## Solution

Deliver a phased, backward-compatible upgrade across four areas:

1. **Modularize the Rust server and Leptos client** into focused, single-responsibility modules with zero duplicated protocol/helper logic, clean bilingual (`ms`/`en`) parity, and full preservation of existing SQLite data and API contracts.
2. **Introduce self-contained User accounts, a User Dashboard, and an Admin Panel** using email/password authentication (Argon2 + `HttpOnly` session cookies) in Axum/SQLite, while enforcing a 24-hour auto-expiry on browser-stored BYOM API keys.
3. **Replace one-time per-Plan billing with a RM 12/month Subscription** (plus Admin-granted Free Premium): keep the core BYOM workflow free up to an Admin-configurable Free Tier limit (default: 2 new PRD generations), and unlock unlimited PRDs, styled PDF export, and Full Agent Execution Handoff for subscribers.
4. **Enhance Agent Execution Handoff** with smart, user-toggleable auto-install instructions for external agent skills and MCP plugins (`security-audit-skill`, `playwright`, `impeccable`, and relevant output-quality skills).

## User Stories

1. As a Free Tier User, I want to register and sign in with my email and password, so that my Plans and PRD history are tied to my account across sessions.
2. As a User, I want my session to persist via a secure `HttpOnly` cookie, so that I stay signed in without exposing tokens to client-side scripts.
3. As a BYOM User, I want my LLM API keys to remain in browser `localStorage` and automatically expire/clear after 24 hours, so that my credentials are protected if I leave a device unattended.
4. As a BYOM User whose 24-hour key has expired, I want a clear bilingual prompt asking me to re-enter my API key, so that I know why generation paused and can resume immediately.
5. As a Free Tier User, I want full access to Idea, Tech Stack, Discovery, Feature Blueprint, and Tasks using my own API key, so that I am never charged just for using BYOM.
6. As a Free Tier User, I want to generate up to 2 new PRDs (or whatever limit the Admin sets) for free, so that I can evaluate KrafPRD end-to-end before subscribing.
7. As a Free Tier User whose PRD stream auto-continues, I want automatic continuation passes not to consume extra PRD quota, so that long PRDs do not unfairly exhaust my free allowance.
8. As a Free Tier User who has reached the PRD limit, I want to still view and edit my existing PRDs while seeing a clear upgrade lock screen when attempting to generate a new PRD, so that my past work is never lost and I understand how to upgrade.
9. As a User, I want to subscribe for RM 12/month via Stripe Checkout with transparent messaging that it supports VPS hosting and maintenance, so that I can unlock unlimited PRD generation, PDF export, and Full Agent Execution Handoff.
10. As a Subscriber, I want a User Dashboard showing my current tier, subscription status, next billing/due date, remaining Free Tier quota (if applicable), and my PRD/Plan history, so that I can manage my work and billing in one place.
11. As a Subscriber, I want to open the Stripe Customer Portal from my User Dashboard, so that I can update my payment method or cancel my Subscription anytime.
12. As a User who already created Plans before accounts existed, I want legacy Plans without an owner to remain accessible or claimable cleanly, so that existing SQLite databases upgrade without data loss.
13. As a Subscriber or Free Premium User, I want to export/download a cleanly formatted PDF of my PRD (including tables and Mermaid diagrams), so that I can share or archive specifications offline.
14. As a Subscriber or Free Premium User, I want Agent Execution Handoff to include smart, toggleable auto-setup instructions for `security-audit-skill`, `playwright`, `impeccable`, and Context7, so that my external AI coding agent starts with the right engineering guardrails.
15. As a Free Tier User, I want Agent Execution Handoff to show a clear labelled preview and an upgrade prompt, so that I know what the full handoff provides before subscribing.
16. As an Admin, I want to access an Admin Panel via my User account (configured via `ADMIN_EMAILS`) while keeping `ADMIN_KEY` working for scripts, so that I can manage the platform from both the browser and CLI.
17. As an Admin, I want to view platform analytics (total Users, active Subscribers, Free Tier vs. Free Premium counts, total Plans and PRDs generated), so that I can monitor growth and VPS load.
18. As an Admin, I want to set any User's tier between Free Tier and Free Premium, so that I can grant complimentary unlimited access to contributors, testers, or partners.
19. As an Admin, I want to configure the Free Tier PRD generation limit from the Admin Panel (defaulting to 2), so that I can tune free usage without redeploying the server.
20. As a Malay or English User, I want every UI label, error message, protocol selector, modal, dashboard, and admin control to read naturally in both `ms` and `en` with zero untranslated strings, so that the bilingual experience is consistent everywhere.
21. As a User generating a Feature Blueprint, I want sub-feature backfill to parse the model's response reliably without schema key mismatches, so that backfilled sub-features always appear.
22. As a maintainer, I want the LLM engine, prompt templates, RAG pipeline, plan routes, and client PRD/Tasks pages split into focused modules with no duplicated protocol, retry, URL-encoding, or formatting helpers, so that future changes are safe and fast.

## Implementation Decisions

### Phase 1: LLM Engine, Prompts & Plan Routes Modularization
- Split the monolithic LLM engine into focused submodules: configuration/model-capability resolution, protocol adapters (OpenAI, Anthropic, Gemini) sharing a unified HTTP client and SSE stream reader, JSON repair/extraction, and stream continuation/thinking-filter recovery.
- Consolidate duplicated Anthropic JSON/stream parsing, OpenAI choice/error extraction, Gemini candidate/safety-block extraction, and the `[16384, 8192, 4096]` max-token step-down fallback into shared helpers.
- Extract a single shared URL-encoding utility and a single shared answer-to-string formatter across server modules.
- Split the prompt templates module into shared formatters and per-stage prompt submodules (Discovery, Tech Stack, Feature Blueprint, PRD, Revision, Tasks).
- Split the monolithic plan routes module into cohesive handlers by domain area (plan CRUD, discovery/tech/blueprint, PRD streaming/sanitization/revision, tasks/jobs, attachments/RAG, and agent handoff).
- Fix the Feature Blueprint sub-feature backfill bug so the server parses the same JSON shape (`subFeatures`) that the backfill prompt instructs the model to return.

### Phase 2: RAG Pipeline Modularization & DB Layering
- Split the RAG module into focused submodules: global curated playbooks, chunking/indexing, web-RAG enrichment, hybrid FTS5 + semantic/trigram retriever with MMR diversity selection, and Malay/bilingual NLP utilities.
- Move raw SQLite queries out of RAG business logic into the database repository module, and remove dead no-op statements.

### Phase 3: Self-Contained Auth, RM 12/Month Subscription, Quota, Admin Panel & Agent Handoff
- **Authentication**: Implement self-contained email/password authentication using Argon2 password hashing and `HttpOnly`, `SameSite=Lax` session cookies backed by `users` and `sessions` tables in SQLite. Keep legacy `plans` without a `user_id` readable/claimable for backward compatibility.
- **24-Hour BYOM Key Auto-Dispose**: Store a timestamp alongside BYOM credentials in browser `localStorage`; automatically clear stored credentials when older than 24 hours on app load and before outbound requests, surfacing a bilingual re-entry prompt.
- **Subscription & Entitlements**: Replace one-time per-Plan Stripe purchases with a monthly RM 12 Subscription (`subscription` checkout mode) plus Stripe Customer Portal sessions and webhook handling (`checkout.session.completed`, `customer.subscription.updated`, `customer.subscription.deleted`). Store `subscription_status`, `current_period_end`, `stripe_customer_id`, `tier_override` (`none` | `free_premium`), and `role` (`user` | `admin`) on `users`.
- **Free Tier Quota**: Track PRD generation count per User (`prd_generations_used`), incrementing only on new PRD generation requests (not automatic stream continuation or manual/chat edits). Enforce the Admin-configurable limit (stored in `app_settings`, default `2`) at the PRD generation endpoint, returning a structured quota-exceeded error while keeping existing PRDs readable.
- **User Dashboard**: Provide a dedicated authenticated dashboard API and view showing User profile, tier/Subscription status, next due/renewal date, remaining Free Tier PRD quota, Stripe Customer Portal link, and owned Plan/PRD history.
- **Admin Panel**: Authorize `/api/admin/*` via either an authenticated `admin` User role (seeded/elevated via `ADMIN_EMAILS`) or the existing `X-Admin-Key` header. Provide endpoints and UI for user listing/search, platform analytics, setting `free` vs. `free_premium` overrides, and updating the Free Tier PRD limit.
- **PDF Export**: Provide a Subscriber/Free-Premium print-optimized PDF export view (`@media print` layout preserving Markdown tables, typography, and rendered Mermaid diagrams) without server-side headless browser dependencies.
- **Agent Execution Handoff**: Extend the handoff builder and UI with smart, user-toggleable skill/MCP installation rules for `https://github.com/cloudflare/security-audit-skill.git`, `https://github.com/microsoft/playwright.git`, and `https://github.com/pbakaus/impeccable.git` (plus Context7 and relevant output-quality skills), defaulting Web/UI skills on for web stacks while letting the user toggle them before copying.

### Phase 4: Client Modularization & Bilingual (`ms`/`en`) Parity
- Break the mutual coupling between the client PRD and Tasks pages by extracting shared task helpers and prompt builders into a shared client module.
- Remove unused keys from the i18n dictionary, unify duplicated bilingual lookup tables (rail steps, Kanban columns, tech layers, starters) into the central i18n module, and translate all remaining hardcoded English strings (stream errors, protocol dropdown labels, `aria-label` attributes, and `"Server default"`).
- Add bilingual (`ms`/`en`) UI views for Sign In / Register, User Dashboard, Admin Panel, Free Tier quota lock / RM 12/month upgrade prompt, PDF export trigger, and Agent Handoff skill toggles.

## Testing Decisions

- **What makes a good test**: Tests verify external observable behavior (HTTP status codes, JSON/SSE/stream outputs, rendered DOM states, quota enforcement, database state transitions, and bilingual UI text) rather than internal module boundaries or private helper structure.
- **Primary seam (Highest)**: Extend the existing Playwright E2E suite (`npm run test:e2e`) running against the compiled Leptos WASM client, Axum server, SQLite database, and local mock LLM upstream. Cover zero-regression on all existing flows plus new end-to-end journeys for auth, 24h BYOM key expiry, Free Tier 2-PRD quota lock, mock Stripe subscription webhook unlocking unlimited PRDs/PDF/full handoff, User Dashboard, Admin Panel overrides/settings, and Agent Handoff skill toggles.
- **Secondary seam (Server boundary)**: Extend `cargo test` (`npm test`) to test protocol adapters, JSON repair, RAG retrieval, Feature Blueprint backfill parsing, Argon2 auth/session cookies, quota enforcement, and Stripe webhook signature/lifecycle transitions against temporary SQLite databases and mock HTTP upstreams.

## Out of Scope

- External OAuth/SSO providers (Google, GitHub) — deferred as a possible follow-up after self-contained email/password auth ships.
- Server-side headless Chromium PDF rendering (client print-to-PDF layout is used to keep VPS resource usage minimal).
- Multi-workspace team collaboration or role-based sharing within a single Plan.

## Further Notes

- Domain terms follow `GLOSSARY.md`; the shift from passwordless one-time purchases to monthly subscriptions and self-contained accounts is recorded in `docs/adr/0001-monthly-subscription-and-user-accounts.md`.
- Implementation should proceed phase-by-phase (Phase 1 → Phase 2 → Phase 3 → Phase 4), verifying `npm run check`, `npm test`, and `npm run test:e2e` at each boundary.
