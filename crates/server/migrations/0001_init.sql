-- SpecKraf initial schema. Idempotent so it can adopt databases created by the
-- legacy Node.js server without destroying existing data.
PRAGMA journal_mode = WAL;

CREATE TABLE IF NOT EXISTS plans (
  id                 TEXT PRIMARY KEY,
  idea               TEXT NOT NULL DEFAULT '',
  language           TEXT NOT NULL DEFAULT 'ms',
  title              TEXT,
  step               INTEGER NOT NULL DEFAULT 1,
  status             TEXT NOT NULL DEFAULT 'draft',
  tech_stack         TEXT NOT NULL DEFAULT '{}',
  extras             TEXT NOT NULL DEFAULT '[]',
  question_answers   TEXT NOT NULL DEFAULT '{}',
  experience         TEXT,
  budget             TEXT,
  plan_type          TEXT NOT NULL DEFAULT 'free',
  prd_addon_reserved INTEGER NOT NULL DEFAULT 0,
  paywall_seen       INTEGER NOT NULL DEFAULT 0,
  roadmap            TEXT,
  model_provider     TEXT,
  model_name         TEXT,
  created_at         TEXT NOT NULL,
  updated_at         TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS documents (
  id         TEXT PRIMARY KEY,
  plan_id    TEXT NOT NULL,
  content    TEXT NOT NULL,
  version    INTEGER NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS chat_messages (
  id         TEXT PRIMARY KEY,
  plan_id    TEXT NOT NULL,
  role       TEXT NOT NULL,
  content    TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS features (
  id          TEXT PRIMARY KEY,
  plan_id     TEXT NOT NULL,
  parent_id   TEXT,
  name        TEXT NOT NULL,
  summary     TEXT,
  order_index INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS tasks (
  id          TEXT PRIMARY KEY,
  plan_id     TEXT NOT NULL,
  feature_id  TEXT,
  title       TEXT NOT NULL,
  description TEXT,
  status      TEXT NOT NULL DEFAULT 'todo',
  order_index INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS attachments (
  id         TEXT PRIMARY KEY,
  plan_id    TEXT NOT NULL,
  file_name  TEXT NOT NULL,
  mime_type  TEXT,
  size_bytes INTEGER NOT NULL DEFAULT 0,
  text       TEXT,
  status     TEXT NOT NULL DEFAULT 'ready',
  error      TEXT,
  created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS app_settings (
  key        TEXT PRIMARY KEY,
  value      TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_documents_plan ON documents(plan_id);
CREATE INDEX IF NOT EXISTS idx_chat_plan ON chat_messages(plan_id);
CREATE INDEX IF NOT EXISTS idx_features_plan ON features(plan_id);
CREATE INDEX IF NOT EXISTS idx_tasks_plan ON tasks(plan_id);
CREATE INDEX IF NOT EXISTS idx_attachments_plan ON attachments(plan_id);
