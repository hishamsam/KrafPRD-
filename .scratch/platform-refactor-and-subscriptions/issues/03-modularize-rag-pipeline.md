# 03: Modularize RAG pipeline & move SQL queries to DB layer

**What to build:** Split the monolithic RAG pipeline into focused submodules (curated playbooks, chunking/indexing, web-RAG enrichment, hybrid FTS5/MMR retriever, and Malay/bilingual NLP utilities), move raw SQLite queries into the database repository layer, and remove dead code.

**Blocked by:** 01: Modularize LLM engine, prompts, and shared server helpers

**Status:** resolved

- [x] RAG functionality is organized into cohesive submodules while preserving existing retrieval behavior and prompt context formatting.
- [x] All SQLite reads/writes for RAG chunks, FTS5 search, and web-RAG cache signatures live in the database repository layer rather than inside RAG business logic.
- [x] RAG reuses the shared server URL-encoding and answer-to-string helpers, and dead no-op statements are removed.
- [x] `npm run check`, `npm test`, and `npm run test:e2e` pass with zero regression.
