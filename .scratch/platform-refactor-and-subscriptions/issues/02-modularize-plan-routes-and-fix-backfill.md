# 02: Modularize plan HTTP routes & fix Feature Blueprint backfill

**What to build:** Split the monolithic Plan HTTP route handler into cohesive domain route modules and fix the Feature Blueprint sub-feature backfill schema mismatch so backfilled sub-features are parsed and persisted reliably.

**Blocked by:** 01: Modularize LLM engine, prompts, and shared server helpers

**Status:** ready-for-agent

- [ ] Plan routes are split into focused domain modules (Plan CRUD, Discovery/Tech/Feature Blueprint, PRD streaming/sanitization/revision, Tasks/jobs, attachments/RAG, and Agent Execution Handoff) with identical external API contracts.
- [ ] Feature Blueprint sub-feature backfill parses the `subFeatures` JSON structure that the backfill prompt instructs the model to return.
- [ ] Regression test verifies Feature Blueprint sub-feature backfill populates sub-features against mock LLM output.
- [ ] `npm run check`, `npm test`, and `npm run test:e2e` pass with zero regression.
