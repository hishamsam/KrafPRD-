import fs from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import { config } from "./config.js";

fs.mkdirSync(config.dataDir, { recursive: true });

const db = new DatabaseSync(path.join(config.dataDir, "prd.sqlite"));

db.exec(`
  PRAGMA journal_mode = WAL;

  CREATE TABLE IF NOT EXISTS plans (
    id              TEXT PRIMARY KEY,
    idea            TEXT NOT NULL DEFAULT '',
    language        TEXT NOT NULL DEFAULT 'ms',
    title           TEXT,
    step            INTEGER NOT NULL DEFAULT 1,
    status          TEXT NOT NULL DEFAULT 'draft',
    tech_stack      TEXT NOT NULL DEFAULT '{}',
    extras          TEXT NOT NULL DEFAULT '[]',
    question_answers TEXT NOT NULL DEFAULT '{}',
    experience      TEXT,
    budget          TEXT,
    plan_type       TEXT NOT NULL DEFAULT 'free',
    prd_addon_reserved INTEGER NOT NULL DEFAULT 0,
    paywall_seen    INTEGER NOT NULL DEFAULT 0,
    roadmap         TEXT,
    model_provider  TEXT,
    model_name      TEXT,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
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
    id         TEXT PRIMARY KEY,
    plan_id    TEXT NOT NULL,
    parent_id  TEXT,
    name       TEXT NOT NULL,
    summary    TEXT,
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
`);

// Safe additive migration for existing SQLite databases created prior to BYOM metadata columns.
const existingCols = new Set(
  db
    .prepare(`PRAGMA table_info(plans)`)
    .all()
    .map((c) => c.name),
);
if (!existingCols.has("model_provider")) {
  db.exec(`ALTER TABLE plans ADD COLUMN model_provider TEXT`);
}
if (!existingCols.has("model_name")) {
  db.exec(`ALTER TABLE plans ADD COLUMN model_name TEXT`);
}
// Clean up any empty PRD document rows from failed/empty stream attempts.
db.exec(`DELETE FROM documents WHERE trim(content) = ''`);

const now = () => new Date().toISOString();

const normalizeLang = (lang) => (lang === "en" ? "en" : "ms");

/* ------------------------------- plans -------------------------------- */

const DEFAULT_TECH = {
  frontend: "ai-pilih",
  backend: "ai-pilih",
  database: "ai-pilih",
  deployment: "ai-pilih",
};

function hydratePlan(row) {
  if (!row) return null;
  return {
    id: row.id,
    idea: row.idea,
    language: normalizeLang(row.language),
    title: row.title,
    step: row.step,
    status: row.status,
    techStack: JSON.parse(row.tech_stack || "{}"),
    extras: JSON.parse(row.extras || "[]"),
    questionAnswers: JSON.parse(row.question_answers || "{}"),
    experience: row.experience,
    budget: row.budget,
    planType: row.plan_type,
    prdAddonReserved: !!row.prd_addon_reserved,
    paywallSeen: !!row.paywall_seen,
    roadmap: row.roadmap ? JSON.parse(row.roadmap) : null,
    modelProvider: row.model_provider || null,
    modelName: row.model_name || null,
    workspaceId: null,
    workspaceName: row.title,
    createdAt: row.created_at,
    updatedAt: row.updated_at,
  };
}

export const plans = {
  create({ idea, language = "ms", modelProvider = null, modelName = null }) {
    const id = crypto.randomUUID();
    const ts = now();
    db.prepare(
      `INSERT INTO plans (id, idea, language, step, status, tech_stack, model_provider, model_name, created_at, updated_at)
       VALUES (?, ?, ?, 1, 'draft', ?, ?, ?, ?, ?)`,
    ).run(
      id,
      String(idea || "").slice(0, 8000),
      normalizeLang(language),
      JSON.stringify(DEFAULT_TECH),
      modelProvider,
      modelName,
      ts,
      ts,
    );
    return this.get(id);
  },

  get(id) {
    return hydratePlan(db.prepare(`SELECT * FROM plans WHERE id = ?`).get(id));
  },

  list() {
    return db
      .prepare(`SELECT * FROM plans ORDER BY updated_at DESC`)
      .all()
      .map(hydratePlan);
  },

  update(id, patch) {
    const row = db.prepare(`SELECT * FROM plans WHERE id = ?`).get(id);
    if (!row) return null;

    const map = {
      idea: "idea",
      title: "title",
      step: "step",
      status: "status",
      experience: "experience",
      budget: "budget",
      planType: "plan_type",
      modelProvider: "model_provider",
      modelName: "model_name",
    };
    const assignments = [];
    const values = [];
    if (patch.language !== undefined) {
      assignments.push("language = ?");
      values.push(normalizeLang(patch.language));
    }
    for (const [key, column] of Object.entries(map)) {
      if (patch[key] !== undefined) {
        assignments.push(`${column} = ?`);
        values.push(patch[key]);
      }
    }
    if (patch.techStack !== undefined) {
      assignments.push("tech_stack = ?");
      values.push(JSON.stringify(patch.techStack));
    }
    if (patch.extras !== undefined) {
      assignments.push("extras = ?");
      values.push(JSON.stringify(patch.extras));
    }
    if (patch.questionAnswers !== undefined) {
      assignments.push("question_answers = ?");
      values.push(JSON.stringify(patch.questionAnswers));
    }
    if (patch.roadmap !== undefined) {
      assignments.push("roadmap = ?");
      values.push(patch.roadmap === null ? null : JSON.stringify(patch.roadmap));
    }
    if (patch.prdAddonReserved !== undefined) {
      assignments.push("prd_addon_reserved = ?");
      values.push(patch.prdAddonReserved ? 1 : 0);
    }
    if (patch.paywallSeen !== undefined) {
      assignments.push("paywall_seen = ?");
      values.push(patch.paywallSeen ? 1 : 0);
    }

    if (assignments.length) {
      assignments.push("updated_at = ?");
      values.push(now(), id);
      db.prepare(`UPDATE plans SET ${assignments.join(", ")} WHERE id = ?`).run(...values);
    }
    return this.get(id);
  },

  remove(id) {
    db.prepare(`DELETE FROM plans WHERE id = ?`).run(id);
    db.prepare(`DELETE FROM documents WHERE plan_id = ?`).run(id);
    db.prepare(`DELETE FROM chat_messages WHERE plan_id = ?`).run(id);
    db.prepare(`DELETE FROM features WHERE plan_id = ?`).run(id);
    db.prepare(`DELETE FROM tasks WHERE plan_id = ?`).run(id);
    db.prepare(`DELETE FROM attachments WHERE plan_id = ?`).run(id);
  },
};

/* ----------------------------- documents ------------------------------ */

export const documents = {
  list(planId) {
    return db
      .prepare(`SELECT * FROM documents WHERE plan_id = ? ORDER BY version DESC`)
      .all(planId)
      .map((r) => ({ id: r.id, planId: r.plan_id, content: r.content, version: r.version, createdAt: r.created_at }));
  },
  latest(planId) {
    return this.list(planId)[0] ?? null;
  },
  save(planId, content) {
    const versions = this.list(planId);
    const version = (versions[0]?.version ?? 0) + 1;
    const id = crypto.randomUUID();
    db.prepare(
      `INSERT INTO documents (id, plan_id, content, version, created_at) VALUES (?, ?, ?, ?, ?)`,
    ).run(id, planId, content, version, now());
    return this.list(planId);
  },
};

/* --------------------------- chat messages ---------------------------- */

export const chat = {
  list(planId) {
    return db
      .prepare(`SELECT * FROM chat_messages WHERE plan_id = ? ORDER BY created_at ASC`)
      .all(planId)
      .map((r) => ({ id: r.id, planId: r.plan_id, role: r.role, content: JSON.parse(r.content), createdAt: r.created_at }));
  },
  add(planId, role, parts) {
    const id = crypto.randomUUID();
    const ts = now();
    db.prepare(
      `INSERT INTO chat_messages (id, plan_id, role, content, created_at) VALUES (?, ?, ?, ?, ?)`,
    ).run(id, planId, role, JSON.stringify(parts), ts);
    return { id, planId, role, content: parts, createdAt: ts };
  },
};

/* ------------------------------ features ------------------------------ */

export const features = {
  list(planId) {
    return db.prepare(`SELECT * FROM features WHERE plan_id = ? ORDER BY order_index ASC`).all(planId).map((r) => ({
      id: r.id,
      planId: r.plan_id,
      parentId: r.parent_id,
      name: r.name,
      summary: r.summary,
    }));
  },
  replace(planId, list) {
    db.prepare(`DELETE FROM features WHERE plan_id = ?`).run(planId);
    list.forEach((f, i) => {
      db.prepare(`INSERT INTO features (id, plan_id, parent_id, name, summary, order_index) VALUES (?, ?, ?, ?, ?, ?)`).run(
        f.id || crypto.randomUUID(),
        planId,
        f.parentId ?? null,
        f.name,
        f.summary ?? null,
        i,
      );
    });
  },
  syncRoadmap(planId, roadmap) {
    const existing = this.list(planId);
    const existingTopById = new Map(existing.filter((f) => !f.parentId).map((f) => [f.id, f]));
    const existingTopByName = new Map(existing.filter((f) => !f.parentId).map((f) => [f.name.trim().toLowerCase(), f]));

    const rows = [];
    const parentIdByName = new Map();

    (roadmap?.features || []).forEach((f) => {
      const name = String(f.name || "").trim();
      if (!name) return;
      const matched =
        (f.id && existingTopById.get(f.id)) || existingTopByName.get(name.toLowerCase());
      const id = f.id || matched?.id || crypto.randomUUID();
      parentIdByName.set(name, id);
      rows.push({
        id,
        parentId: null,
        name,
        summary: f.summary ? String(f.summary).trim() : null,
      });
    });

    (roadmap?.subFeatures || []).forEach((s) => {
      const name = String(s.name || "").trim();
      const parentName = String(s.parentName || "").trim();
      if (!name || !parentName) return;
      const parentId = parentIdByName.get(parentName);
      if (!parentId) return;
      rows.push({
        id: s.id || crypto.randomUUID(),
        parentId,
        name,
        summary: s.summary ? String(s.summary).trim() : null,
      });
    });

    this.replace(planId, rows);
    return this.list(planId);
  },
};

/* -------------------------------- tasks -------------------------------- */

export const tasks = {
  list(planId) {
    return db.prepare(`SELECT * FROM tasks WHERE plan_id = ? ORDER BY order_index ASC`).all(planId).map((r) => ({
      id: r.id,
      planId: r.plan_id,
      featureId: r.feature_id,
      title: r.title,
      description: r.description,
      status: r.status,
    }));
  },
  replace(planId, list) {
    db.prepare(`DELETE FROM tasks WHERE plan_id = ?`).run(planId);
    list.forEach((t, i) => {
      db.prepare(
        `INSERT INTO tasks (id, plan_id, feature_id, title, description, status, order_index) VALUES (?, ?, ?, ?, ?, ?, ?)`,
      ).run(t.id ?? crypto.randomUUID(), planId, t.featureId ?? null, t.title, t.description ?? null, t.status ?? "todo", i);
    });
  },
  setStatus(taskId, status) {
    const allowed = new Set(["todo", "in_progress", "done"]);
    const clean = allowed.has(status) ? status : "todo";
    db.prepare(`UPDATE tasks SET status = ? WHERE id = ?`).run(clean, taskId);
    const row = db.prepare(`SELECT * FROM tasks WHERE id = ?`).get(taskId);
    return row
      ? {
          id: row.id,
          planId: row.plan_id,
          featureId: row.feature_id,
          title: row.title,
          description: row.description,
          status: row.status,
        }
      : null;
  },
};

/* ------------------------------ attachments ---------------------------- */

export const attachments = {
  list(planId) {
    return db.prepare(`SELECT * FROM attachments WHERE plan_id = ? ORDER BY created_at ASC`).all(planId).map((r) => ({
      id: r.id,
      planId: r.plan_id,
      fileName: r.file_name,
      mimeType: r.mime_type,
      sizeBytes: r.size_bytes,
      status: r.status,
      error: r.error,
      committedAt: r.created_at,
      text: r.text,
    }));
  },
  add(planId, { fileName, mimeType = "text/plain", text = "" }) {
    const id = crypto.randomUUID();
    db.prepare(
      `INSERT INTO attachments (id, plan_id, file_name, mime_type, size_bytes, text, status, created_at)
       VALUES (?, ?, ?, ?, ?, ?, 'ready', ?)`,
    ).run(id, planId, fileName, mimeType, Buffer.byteLength(text), text, now());
    return this.list(planId).find((a) => a.id === id);
  },
  remove(planId, id) {
    db.prepare(`DELETE FROM attachments WHERE plan_id = ? AND id = ?`).run(planId, id);
  },
};

/* ------------------------------ settings ------------------------------ */

export const settings = {
  get(key) {
    const row = db.prepare(`SELECT value FROM app_settings WHERE key = ?`).get(key);
    if (!row) return null;
    try {
      return JSON.parse(row.value);
    } catch {
      return null;
    }
  },
  set(key, value) {
    db.prepare(
      `INSERT INTO app_settings (key, value, updated_at) VALUES (?, ?, ?)
       ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at`,
    ).run(key, JSON.stringify(value), now());
    return value;
  },
};

export default db;
