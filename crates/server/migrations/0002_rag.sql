-- KrafPRD Hybrid RAG store: chunk metadata + SQLite FTS5 BM25 lexical index.
CREATE TABLE IF NOT EXISTS rag_chunks (
  id          TEXT PRIMARY KEY,
  plan_id     TEXT NOT NULL,
  source_type TEXT NOT NULL,
  source_id   TEXT NOT NULL DEFAULT '',
  title       TEXT NOT NULL DEFAULT '',
  section     TEXT NOT NULL DEFAULT '',
  tags        TEXT NOT NULL DEFAULT '',
  language    TEXT NOT NULL DEFAULT 'bi',
  content     TEXT NOT NULL,
  token_est   INTEGER NOT NULL DEFAULT 0,
  created_at  TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_rag_chunks_plan ON rag_chunks(plan_id);
CREATE INDEX IF NOT EXISTS idx_rag_chunks_plan_source ON rag_chunks(plan_id, source_type);

CREATE VIRTUAL TABLE IF NOT EXISTS rag_chunks_fts USING fts5(
  chunk_id UNINDEXED,
  plan_id UNINDEXED,
  title,
  tags,
  section,
  content,
  tokenize = "unicode61 remove_diacritics 0 tokenchars '-_'"
);
