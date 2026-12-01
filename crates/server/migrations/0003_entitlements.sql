-- One-time purchases and the tokens that unlock paid artefacts.
-- Free (BYOK) usage never touches these tables.
CREATE TABLE IF NOT EXISTS entitlements (
  id         TEXT PRIMARY KEY,
  plan_id    TEXT NOT NULL,
  feature    TEXT NOT NULL,
  stripe_id  TEXT NOT NULL UNIQUE,
  email      TEXT,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_entitlements_plan ON entitlements(plan_id, feature);

CREATE TABLE IF NOT EXISTS plan_access_tokens (
  token      TEXT PRIMARY KEY,
  plan_id    TEXT NOT NULL,
  feature    TEXT NOT NULL,
  created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_access_tokens_plan ON plan_access_tokens(plan_id, feature);
