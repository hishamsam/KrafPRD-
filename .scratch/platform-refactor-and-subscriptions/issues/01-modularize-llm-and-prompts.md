# 01: Modularize LLM engine, prompts, and shared server helpers

**What to build:** Split the monolithic server LLM engine and prompt templates into focused, single-responsibility submodules, removing duplicated protocol parsing, max-token fallback loops, URL-encoding, and answer-formatting helpers while keeping all existing BYOM provider behavior and PRD streaming intact.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [ ] LLM configuration/capability resolution, protocol adapters (OpenAI, Anthropic, Gemini), JSON repair, and stream continuation/thinking-filter recovery live in dedicated submodules behind a clean public module interface.
- [ ] Prompt templates are organized into shared formatters and per-stage prompt submodules (Discovery, Tech Stack, Feature Blueprint, PRD, Revision, Tasks).
- [ ] Duplicated Anthropic JSON/stream parsing, OpenAI choice/error extraction, Gemini candidate/safety-block extraction, and the `[16384, 8192, 4096]` max-token step-down fallback are consolidated into shared helpers.
- [ ] A single shared URL-encoding helper and a single shared answer-to-string formatter are used across server modules.
- [ ] `npm run check`, `npm test`, and `npm run test:e2e` pass with zero regression.
