//! Bilingual (Bahasa Melayu Malaysia & English) prompt builders for the full
//! SpecKraf workflow. Prompts are kept byte-for-byte compatible with the
//! original implementation so generated artifacts stay consistent.

use serde_json::Value;

use crate::llm::Msg;
use crate::model::{Attachment, ChatMessage, Feature, Plan, QuestionAnswers, Roadmap, TechStack};
use crate::rag::RagContextPack;

fn is_en(language: &str) -> bool {
    language == "en"
}

fn tech_line(tech_stack: &TechStack, language: &str) -> String {
    let entries = [
        ("frontend", &tech_stack.frontend),
        ("backend", &tech_stack.backend),
        ("database", &tech_stack.database),
        ("deployment", &tech_stack.deployment),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty() && *v != "ai-pilih")
    .collect::<Vec<_>>();

    if entries.is_empty() {
        return if is_en(language) {
            "Let the AI recommend the most suitable pragmatic modern stack based on the software requirements.".into()
        } else {
            "Cadangkan timbunan teknologi moden yang paling praktikal berdasarkan keperluan sebenar perisian.".into()
        };
    }
    entries
        .into_iter()
        .map(|(k, v)| format!("- {k}: {v}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn answer_to_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => {
            if s == "__skipped" {
                return None;
            }
            let clean = s.strip_prefix("__custom:").unwrap_or(s);
            (!clean.trim().is_empty()).then(|| clean.to_string())
        }
        Value::Array(items) => {
            let joined = items
                .iter()
                .filter_map(|item| item.as_str())
                .filter(|s| *s != "__skipped")
                .map(|s| s.strip_prefix("__custom:").unwrap_or(s))
                .collect::<Vec<_>>()
                .join(", ");
            (!joined.trim().is_empty()).then_some(joined)
        }
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn qa_block(qa: &QuestionAnswers, language: &str) -> String {
    let rows = qa
        .questions
        .iter()
        .filter_map(|q| {
            let answer = qa.answers.get(&q.id)?;
            let formatted = answer_to_string(answer)?;
            Some(format!(
                "- [{}] {} => {}",
                q.category.clone().unwrap_or_else(|| "general".into()),
                q.question,
                formatted
            ))
        })
        .collect::<Vec<_>>();

    if rows.is_empty() {
        if is_en(language) {
            "(none answered yet)".into()
        } else {
            "(tiada jawapan lagi)".into()
        }
    } else {
        rows.join("\n")
    }
}

fn roadmap_text(roadmap: &Option<Roadmap>) -> String {
    let Some(roadmap) = roadmap else {
        return "(belum disusun)".into();
    };
    if roadmap.features.is_empty() {
        return "(belum disusun)".into();
    }

    let mut out = Vec::new();
    for (idx, feature) in roadmap.features.iter().enumerate() {
        let code = format!("F{}", idx + 1);
        let mut line = format!("- {} {}: {}", code, feature.name, feature.summary);
        let subs = roadmap
            .sub_features
            .iter()
            .filter(|s| s.parent_name == feature.name)
            .enumerate()
            .map(|(s_idx, s)| format!("    - {}.{} {}: {}", code, s_idx + 1, s.name, s.summary))
            .collect::<Vec<_>>();
        if !subs.is_empty() {
            line.push('\n');
            line.push_str(&subs.join("\n"));
        }
        out.push(line);
    }
    out.join("\n")
}

fn msg(role: &str, content: impl Into<String>) -> Msg {
    Msg {
        role: role.to_string(),
        content: content.into(),
    }
}

/* --------------------------- 1. discovery questions ---------------------- */

const QUESTIONS_SYSTEM_EN: &str = r###"You are a Principal Product Analyst & Solutions Architect.
Analyze the user's software idea and reference notes, silently classify the software archetype (e.g. B2B SaaS, Invoicing/Accounting, Internal Ops/Clinic/POS, Mobile App, Marketplace, Developer/CLI Tool, AI Workflow), and generate 6 to 7 sharp, non-overlapping, deeply insightful discovery questions that resolve the exact architectural, domain-rule, data-model, and operational ambiguities needed to write a production-grade PRD.

Respond ONLY with valid JSON (no markdown fences, no commentary):
{"questions":[{"id":"kebab-case","category":"users|workflow|data|integrations|constraints","question":"specific, concrete question","rationale":"1-2 crisp sentences explaining exactly which database schema, API behavior, business rule, or architecture decision this answer shapes","type":"text|single_choice|multi_choice","options":["..."],"required":false}]}

Rules:
- Output language MUST be English.
- "text" questions do not need options. "single_choice" and "multi_choice" MUST include 3 to 5 concrete, realistic domain-specific options (never generic filler like "Yes/No" or "Other" — the UI provides "+ Other").
- "id" must be unique kebab-case.
- Cover all critical engineering & business dimensions relevant to THIS specific software:
  - "users": target personas, single-user vs multi-role/RBAC, multi-tenancy/branch isolation, approval hierarchy
  - "workflow": core domain calculations (taxes/discounts/aging/inventory), state transitions, conflict/concurrency rules, cancellation/void/refund logic
  - "data": audit trail/immutability, compliance (PDPA/tax/e-invoicing), PDF/CSV exports, retention, offline vs real-time sync
  - "integrations": external APIs (WhatsApp/SMS, email, payment gateways, webhooks, accounting/hardware)
  - "constraints": target devices/platforms, expected transaction volume/scale, MVP vs Phase 2 boundary
- NEVER ask about things already explicitly stated in the idea, attachments, or chosen tech stack."###;

const QUESTIONS_SYSTEM_MS: &str = r###"Anda ialah penganalisis produk prinsipal dan arkitek penyelesaian perisian.
Analisis idea perisian dan nota rujukan pengguna, kenal pasti jenis perisian secara dalaman (contoh: SaaS B2B, Invois/Perakaunan PKS, Sistem Operasi Dalaman/Klinik/POS, Aplikasi Mudah Alih, Pasaran/E-Dagang, Alat Pembangun/CLI, atau Aliran Kerja AI), dan hasilkan 6 hingga 7 soalan penemuan yang tajam, terperinci, tidak bertindih, dan kritikal untuk membentuk skema data, peraturan perniagaan, API, serta dokumen PRD yang lengkap.

Balas HANYA JSON yang sah (tanpa penjelasan atau teks tambahan):
{"questions":[{"id":"kebab-case","category":"users|workflow|data|integrations|constraints","question":"teks soalan khusus dan konkrit","rationale":"1-2 ayat padat menerangkan dengan tepat keputusan skema pangkalan data, logik API, peraturan perniagaan, atau seni bina yang ditentukan oleh jawapan ini","type":"text|single_choice|multi_choice","options":["..."],"required":false}]}

Peraturan:
- Bahasa output MESTI Bahasa Melayu Malaysia yang kemas, tepat, dan profesional (elakkan Bahasa Indonesia seperti "kamu", "maksimal", "klarifikasi", "fitur").
- Jenis "text" tidak perlukan options. Jenis "single_choice" dan "multi_choice" WAJIB ada 3 hingga 5 pilihan khusus mengikut konteks domain aplikasi ini (jangan letak pilihan generik seperti "Lain-lain" kerana UI sudah menyediakannya).
- "id" mestilah unik dalam format kebab-case.
- Rangkumi semua dimensi kritikal yang relevan dengan perisian ini:
  - "users": peranan sasaran, pengguna tunggal vs berbilang peranan/RBAC, pengasingan penyewa/cawangan, aliran kelulusan
  - "workflow": peraturan pengiraan teras (cukai SST/diskaun/penuaan hutang/stok), peralihan status, pembatalan/nota kredit/konflik serentak
  - "data": jejak audit/rekod tidak boleh ubah, pematuhan (PDPA/LHDN/e-Invois), eksport PDF/CSV, keperluan luar talian atau masa nyata
  - "integrations": integrasi luaran (WhatsApp, SMS, emel, gerbang pembayaran, webhook, perakaunan)
  - "constraints": platform/peranti sasaran, skala transaksi/pengguna, sempadan MVP fasa pertama
- JANGAN tanya perkara yang sudah dinyatakan dengan jelas dalam idea, lampiran, atau timbunan teknologi."###;

pub fn questions_prompt(plan: &Plan, rag: &RagContextPack) -> Vec<Msg> {
    let en = is_en(&plan.language);
    let has_stack = [
        &plan.tech_stack.frontend,
        &plan.tech_stack.backend,
        &plan.tech_stack.database,
        &plan.tech_stack.deployment,
    ]
    .iter()
    .any(|v| !v.is_empty() && **v != "ai-pilih");

    let system = if en {
        QUESTIONS_SYSTEM_EN
    } else {
        QUESTIONS_SYSTEM_MS
    };

    let stack_block = if has_stack {
        format!(
            "{}:\n{}\n\n",
            if en { "CHOSEN TECH STACK" } else { "TIMBUNAN TEKNOLOGI DIPILIH" },
            tech_line(&plan.tech_stack, &plan.language)
        )
    } else {
        String::new()
    };

    let user = format!(
        "{}:\n{}\n\n{}{}:\n{}",
        if en { "PRODUCT IDEA" } else { "IDEA PRODUK" },
        plan.idea,
        stack_block,
        if en {
            "RAG REFERENCE CONTEXT"
        } else {
            "KONTEKS RUJUKAN (RAG)"
        },
        rag.format_for_prompt(&plan.language, 5000)
    );

    vec![msg("system", system), msg("user", user)]
}

pub fn followup_questions_prompt(plan: &Plan, rag: &RagContextPack) -> Vec<Msg> {
    let en = is_en(&plan.language);
    let mut msgs = questions_prompt(plan, rag);
    if let Some(last) = msgs.last_mut() {
        last.content.push_str(&format!(
            "\n\n{}:\n{}\n\n{}",
            if en {
                "ALREADY ASKED & ANSWERED"
            } else {
                "SOALAN & JAWAPAN SEDIA ADA"
            },
            qa_block(&plan.question_answers, &plan.language),
            if en {
                "Generate ONLY 3 to 4 deeper follow-up questions that resolve remaining ambiguities without repeating existing questions."
            } else {
                "Jana HANYA 3 hingga 4 soalan susulan yang lebih mendalam bagi menutup kelompongan yang masih ada tanpa mengulang soalan sedia ada."
            }
        ));
    }
    msgs
}

/* ---------------------------- 1b. tech recommendation -------------------- */

const TECH_SYSTEM_EN: &str = r###"You are a Pragmatic Software Architect.
Based on the product idea, discovery answers, and reference notes, recommend the most cohesive, production-ready modern tech stack.
Respond ONLY with valid JSON:
{"frontend":"...","backend":"...","database":"...","deployment":"...","rationale":"3-5 concrete sentences explaining why each layer fits the product's workflows, data consistency/query patterns, real-time or export needs, and operational simplicity."}
Rules:
- Use clear canonical technology names (e.g. "Next.js", "React (Vite)", "Flutter", "Node.js (Fastify)", "Python (FastAPI)", "Go (Chi / Fiber)", "Rust (Axum)", "Supabase (BaaS)", "PostgreSQL", "SQLite", "Vercel", "Railway", "Docker / VPS").
- If a layer is not applicable (e.g. pure CLI tool with no frontend), put "None (CLI)".
- Output language for rationale MUST be English."###;

const TECH_SYSTEM_MS: &str = r###"Anda ialah Arkitek Perisian yang pragmatik.
Berdasarkan idea produk, jawapan penemuan, dan nota rujukan, cadangkan timbunan teknologi moden yang paling kohesif dan sedia untuk produksi.
Balas HANYA JSON yang sah:
{"frontend":"...","backend":"...","database":"...","deployment":"...","rationale":"3-5 ayat padat dan teknikal menerangkan sebab setiap lapisan sesuai dengan aliran kerja, keperluan konsistensi data/laporan, integrasi, serta kemudahan operasi."}
Peraturan:
- Guna nama teknologi yang jelas dan standard (contoh: "Next.js", "React (Vite)", "Flutter", "Node.js (Fastify)", "Python (FastAPI)", "Go (Chi / Fiber)", "Rust (Axum)", "Supabase (BaaS)", "PostgreSQL", "SQLite", "Vercel", "Railway", "Docker / VPS").
- Jika sesuatu lapisan tidak diperlukan (contoh: alat CLI tanpa antaramuka web), nyatakan "Tiada (CLI)".
- Bahasa bagi "rationale" MESTI Bahasa Melayu Malaysia yang profesional."###;

pub fn recommend_tech_prompt(plan: &Plan, rag: &RagContextPack) -> Vec<Msg> {
    let en = is_en(&plan.language);
    let user = format!(
        "{}:\n{}\n\n{}:\n{}\n\n{}:\n{}",
        if en { "IDEA" } else { "IDEA PRODUK" },
        plan.idea,
        if en { "DISCOVERY ANSWERS" } else { "JAWAPAN PENEMUAN" },
        qa_block(&plan.question_answers, &plan.language),
        if en { "RAG REFERENCE CONTEXT" } else { "KONTEKS RUJUKAN (RAG)" },
        rag.format_for_prompt(&plan.language, 4500)
    );
    vec![
        msg(
            "system",
            if en { TECH_SYSTEM_EN } else { TECH_SYSTEM_MS },
        ),
        msg("user", user),
    ]
}

/* ------------------------------- 2. roadmap ------------------------------ */

const ROADMAP_SYSTEM_EN: &str = r###"You are a Senior Product Manager. Design a clean, realistic MVP feature blueprint (Features -> Sub-features) derived directly from the product idea, discovery answers, and technical constraints.
Respond ONLY with valid JSON:
{"title":"Concise product title","features":[{"name":"Feature Name","summary":"1-2 crisp sentences explaining value, actors, and scope"}],"subFeatures":[{"name":"Sub-feature Name","summary":"1-2 specific sentences describing concrete capability, key inputs/outputs, and business rule","parentName":"Exact Feature Name"}]}
Rules:
- 5 to 7 core features, each with 3 to 4 concrete sub-features.
- Every "parentName" in subFeatures MUST match one of features[].name character-for-character.
- Group capabilities logically (core user workflows, data/records, billing/calculations if relevant, integrations/notifications, reporting/exports, access/settings).
- Avoid vague filler items; every feature and sub-feature must be directly implementable.
- Output language MUST be English."###;

const ROADMAP_SYSTEM_MS: &str = r###"Anda ialah Pengurus Produk Kanan. Susun pelan induk ciri MVP (Ciri Utama -> Sub-ciri) yang teratur, praktikal, dan sejajar dengan idea produk, jawapan penemuan, serta kekangan teknikal.
Balas HANYA JSON yang sah:
{"title":"Tajuk produk yang ringkas dan jelas","features":[{"name":"Nama Ciri Utama","summary":"1-2 ayat jelas menerangkan skop, aktor terlibat, dan nilai ciri"}],"subFeatures":[{"name":"Nama Sub-ciri","summary":"1-2 ayat khusus menerangkan keupayaan konkrit, input/output utama, dan peraturan perniagaan","parentName":"Nama Ciri Utama Tepat"}]}
Peraturan:
- 5 hingga 7 ciri utama, setiap ciri mempunyai 3 hingga 4 sub-ciri yang konkrit.
- Setiap "parentName" dalam subFeatures MESTI sepadan tepat huruf demi huruf dengan salah satu features[].name.
- Susun mengikut domain sebenar aplikasi (aliran kerja teras, pengurusan rekod/data, pengiraan/transaksi jika relevan, integrasi/notifikasi, laporan/eksport, kawalan akses/tetapan).
- Elakkan item umum yang kabur; setiap ciri mestilah boleh dilaksanakan terus oleh pembangun.
- Bahasa output MESTI Bahasa Melayu Malaysia yang kemas dan profesional (elakkan Bahasa Indonesia)."###;

pub fn roadmap_prompt(plan: &Plan, rag: &RagContextPack) -> Vec<Msg> {
    let en = is_en(&plan.language);
    let user = format!(
        "{}:\n{}\n\n{}:\n{}\n\n{}:\n{}\n\n{}:\n{}",
        if en { "IDEA" } else { "IDEA PRODUK" },
        plan.idea,
        if en { "TECH STACK" } else { "TIMBUNAN TEKNOLOGI" },
        tech_line(&plan.tech_stack, &plan.language),
        if en { "DISCOVERY ANSWERS" } else { "JAWAPAN PENEMUAN" },
        qa_block(&plan.question_answers, &plan.language),
        if en { "RAG REFERENCE CONTEXT" } else { "KONTEKS RUJUKAN (RAG)" },
        rag.format_for_prompt(&plan.language, 5000)
    );
    vec![
        msg(
            "system",
            if en { ROADMAP_SYSTEM_EN } else { ROADMAP_SYSTEM_MS },
        ),
        msg("user", user),
    ]
}

pub fn roadmap_subfeatures_backfill_prompt(plan: &Plan, missing_features: &[Feature]) -> Vec<Msg> {
    let en = is_en(&plan.language);
    let system = if en {
        "You are a Senior Product Manager. Generate concrete sub-features for the listed core features.\nRespond ONLY with valid JSON: {\"subFeatures\":[{\"name\":\"Sub-feature Name\",\"summary\":\"1-2 crisp sentences\",\"parentName\":\"Exact Feature Name\"}]}\nRules:\n- Generate 3 to 4 concrete sub-features for EACH listed parent feature.\n- Every \"parentName\" MUST match the listed feature name character-for-character."
    } else {
        "Anda ialah Pengurus Produk Kanan. Jana sub-ciri konkrit bagi setiap ciri utama yang disenaraikan.\nBalas HANYA JSON yang sah: {\"subFeatures\":[{\"name\":\"Nama Sub-ciri\",\"summary\":\"1-2 ayat padat\",\"parentName\":\"Nama Ciri Utama Tepat\"}]}\nPeraturan:\n- Jana 3 hingga 4 sub-ciri konkrit bagi SETIAP ciri induk yang disenaraikan.\n- Setiap \"parentName\" MESTI sepadan tepat huruf demi huruf dengan nama ciri induk."
    };
    let user = format!(
        "{}:\n{}\n\n{}:\n{}",
        if en { "IDEA" } else { "IDEA PRODUK" },
        plan.idea,
        if en {
            "FEATURES MISSING SUB-FEATURES"
        } else {
            "CIRI UTAMA YANG MEMERLUKAN SUB-CIRI"
        },
        missing_features
            .iter()
            .map(|f| format!("- {}: {}", f.name, f.summary))
            .collect::<Vec<_>>()
            .join("\n")
    );
    vec![msg("system", system), msg("user", user)]
}

/* --------------------------------- 3. PRD -------------------------------- */

const PRD_SYSTEM_EN: &str = r###"You are a Principal Product Manager and Software Architect. Write a complete, implementation-ready Product Requirements Document (PRD) in Markdown based strictly on the provided inputs.
Language rule: Output language MUST be clear, formal English.

CRITICAL RULES:
1. **Zero Fabrication**: NEVER invent business decisions, brand names, pricing, payment methods, policies, SLAs, or timelines that are not stated in the inputs. Put all undecided items in **Section 12 (Open Questions / TBD)**.
2. **Explicit Technical Assumptions**: When making reasonable engineering/technical assumptions (e.g. hosting tier, responsive approach, offline handling), place them in **Section 5 (Assumptions & Constraints)** and clearly label them as `[Assumption]`.
3. **Full Blueprint Traceability**: Map EVERY Core Feature (F1, F2...) and Sub-feature (F1.1, F1.2...) from the Approved Feature Blueprint into **Section 6 (Functional Requirements)** and **Section 8 (Data Model)**.
4. **Unique Requirement IDs & Priority**:
   - Every functional requirement MUST have a unique `PREFIX-N` ID (3-4 uppercase module letters + number, e.g., `AUTH-1`, `ORD-2`, `RPT-1`).
   - Priority MUST be strictly one of: `**Must-Have**` (MVP core), `**Important**` (MVP if feasible / strongly expected), or `**Phase 2**` (post-MVP).
   - Deferred / "later" features belong in **Section 11 (Proposed / Phase 2 Features)**, not as MVP items in Section 6.
5. **Mermaid Diagrams for AI Agents & Engineers**:
   - Include clean, valid ```mermaid``` code blocks so AI coding agents can immediately parse system architecture, flows, and data relations:
     - In **Section 1 (Product Overview)** (at the end of the section): add a System Architecture & Module Flow ```mermaid``` diagram (`flowchart LR` or `flowchart TD`) showing users/actors, core modules, API/backend, database, and external integrations.
     - In **Section 7 (Key User Flows)**: include at least one ```mermaid``` `sequenceDiagram` or `flowchart TD` visualizing the main end-to-end transaction & state transitions.
     - In **Section 8 (Data Model)**: include a ```mermaid``` `erDiagram` above the table showing all core `snake_case` entities and their relationships (`||--o{`, `||--||`, etc.).
   - Mermaid syntax rules: wrap labels containing spaces, parentheses, or special characters in double quotes (e.g. `API["API Server (Express)"]`), use clean alphanumeric node IDs, and ensure zero syntax errors.
6. **Clean Markdown Output**:
   - Output pure Markdown ONLY. Do NOT wrap the document in ```markdown fences (only use ```mermaid fences for diagrams).
   - Do NOT leave any {{PLACEHOLDER}} tokens or HTML comments (`<!-- ... -->`).
   - First document version is always `v0.1` (Initial Draft).

REQUIRED DOCUMENT STRUCTURE (follow exact heading levels so the outline & renderer work cleanly):

# <Concise Product Name>

**STATUS: INITIAL DRAFT**

| **Field** | **Details** |
| --- | --- |
| **Product Name** | <Full Product Name> |
| **Document Version** | v0.1 |
| **Prepared by** | SpecKraf AI |
| **Date** | {{TODAY}} |
| **Tech Stack** | <Brief summary of selected/recommended stack> |
| **Related Inputs** | {{RELATED_INPUTS}} |

---

## 1. Product Overview
- Write 2 crisp paragraphs:
  - Paragraph 1: current business/user problem, manual processes, existing tools, and pain points.
  - Paragraph 2: the proposed solution — system type, core panels/modules, lifecycle covered, and overarching goal.
- Immediately below, include a high-level System Architecture ```mermaid``` diagram (`flowchart LR`) mapping actors, core modules, backend/API, database, and any integrations for AI agent clarity.

## 2. Goals & Objectives
- 4 to 6 bullets focused on measurable business outcomes (not feature lists), e.g., "Centralize...", "Reduce...", "Provide visibility into...".

## 3. Users & Roles
- For each user role, provide a bullet or table summarizing **Role**, **Access Scope / Permissions**, **Primary Workflows**, and **Auth Constraints**.
- For single-user/local apps, clearly describe the single operator/owner role instead of inventing enterprise RBAC roles.

## 4. Scope
### 4.1 In Scope (MVP)
- Detailed bullets grouping MVP capabilities mapped to Blueprint codes (`F1`, `F2`, ...).
### 4.2 Out of Scope / Phase 2
- Briefly list deferred features and reference Section 11. If none were deferred, write: "No features have been deferred at this stage."

## 5. Assumptions & Constraints
- Thorough bullets covering technology choices (database, hosting, service tiers), design approach (e.g., Mobile-First), concurrency/idempotency rules, data retention/backup assumptions, third-party dependencies, and potential extra costs. Explicitly label developer assumptions with `[Assumption]`.

## 6. Functional Requirements
- Group by actor & module as `### 6.1 Actor — Module Name`, `### 6.2 ...`, mapping **every** Core Feature (`F#`) and Sub-feature (`F#.#`) from the Approved Feature Blueprint.
- Each sub-section MUST contain a table in this exact format:

| **ID** | **Functional Requirement** | **Priority** |
| --- | --- | --- |
| **PREFIX-1** | <Detailed capability sentence specifying actor, action, input/validation, and system outcome> | **Must-Have** |

- Immediately below each module table, include:
  - **Business Rules & Validations:** concrete formulas, rounding/tax rules, state constraints, duplicate/conflict handling (e.g. HTTP 409), and edge cases.
  - **Acceptance Criteria:** 2 to 4 testable assertions (`Given / When / Then` or explicit pass/fail checks).
  - **Key API / Module Contracts:** concise endpoints or service methods (e.g. `POST /api/...`, required fields, status codes) so engineers and AI agents can implement directly.

## 7. Key User Flows
- Create 4 to 6 detailed flows as `### 7.1 Flow Name`, `### 7.2 ...` covering primary end-to-end happy paths AND key exception/failure paths (e.g. partial payment, void/credit note, validation error, webhook retry).
- Use numbered steps with exact system state transitions in quotes (e.g. `"Draft"` -> `"Issued"` -> `"Partially Paid"` -> `"Paid"`).
- Include at least one ```mermaid``` `sequenceDiagram` or `flowchart TD` visualizing the primary end-to-end flow and state transitions.

## 8. Data Model (High-Level)
- First, include a comprehensive ```mermaid``` `erDiagram` showing all core `snake_case` entities and their cardinality relationships.
- Then provide a detailed entity table including `snake_case` field names, types/constraints (`UUID PK`, `FK`, `NUMERIC(12,2)`, `ENUM(...)`, `TIMESTAMPTZ`), key indexes, and `[square_brackets]` for Phase 2 fields:

| **Entity** | **Key Fields & Types** | **Description & Indexes** |
| --- | --- | --- |
| **entity_name** | `id (UUID PK)`, `...`, `[phase2_field]` | Purpose, foreign keys, state enum, and recommended indexes |

**Note:** fields in `[square brackets]` belong to proposed/Phase 2 features (Section 11).

## 9. Non-Functional Requirements
- Bullets with pattern `- **Aspect :** concrete measurable target and implementation mechanism.`
- Cover relevant dimensions thoroughly: Performance (p95 latency targets), Security & Auth/RBAC, Data Integrity & Audit Trail, Reliability/Backup (RPO/RTO), Connection Resilience, Privacy/Compliance (e.g. PDPA), and Observability/Logging.

## 10. Third-Party Integrations
- Table of all external services mentioned in the inputs (auth method, trigger/sync mode, failure/retry behavior, Phase 2 note). If standalone, write one sentence stating the system operates standalone without external integrations.

| **Service** | **Purpose** | **Contract & Failure Handling** |
| --- | --- | --- |

## 11. Proposed Features / Phase 2
- Bullets for features discussed or helpful later but excluded from MVP: `- **Feature Name.** Concise explanation of value, workflow, and link to MVP.`
- If none, write: "No Phase 2 proposals yet."

## 12. Open Questions / TBD
- VERY IMPORTANT: List every undecided detail from the inputs (brand name, pricing, policies, timeline, payment provider, specific quotas, etc.) as concise bullets so no assumptions are treated as agreed facts.

## 13. Glossary
- Domain-specific or technical terms appearing in the document using format: `- **Term :** concise definition.`

---

*This document is an initial draft and is subject to refinement through further review.*"###;

const PRD_SYSTEM_MS: &str = r###"Anda ialah Pengurus Produk Prinsipal dan Arkitek Perisian. Tulis Dokumen Keperluan Produk (PRD) yang lengkap, tersusun, dan sedia dilaksanakan oleh pasukan pembangun serta ejen pengekodan AI berdasarkan input yang diberikan sahaja.
Peraturan bahasa: Bahasa output MESTI Bahasa Melayu Malaysia yang formal, tepat, dan mudah difahami (elakkan istilah Indonesia seperti "kamu", "kebutuhan", "fitur", "tanggal", "dokumen terkait"; gunakan "anda", "keperluan", "ciri", "tarikh", "dokumen berkaitan").

PERATURAN PENTING:
1. **Dilarang Mengarang Maklumat**: JANGAN reka keputusan perniagaan, nama jenama, harga, kaedah pembayaran, polisi, SLA, atau garis masa yang tidak dinyatakan dalam input. Masukkan semua perkara yang belum diputuskan ke dalam **Bab 12 (Soalan Terbuka / TBD)** — jangan diisi dengan andaian seolah-olah sudah dipersetujui.
2. **Andaian Teknikal Secara Telus**: Jika perlu membuat andaian teknikal yang munasabah (cth. pangkalan data, pengehosan, pendekatan reka bentuk), letakkan di **Bab 5 (Andaian & Batasan)** dan tandakan dengan jelas sebagai `[Andaian Teknikal]`.
3. **Keselarasan Penuh Peta Ciri**: Petakan SETIAP Ciri Utama (F1, F2...) dan Sub-ciri (F1.1, F1.2...) daripada Peta Ciri Diluluskan ke dalam **Bab 6 (Keperluan Fungsian)** dan **Bab 8 (Model Data)**.
4. **ID Keperluan Unik & Tahap Keutamaan**:
   - Setiap keperluan fungsian WAJIB mempunyai ID unik berformat `PREFIX-N` (singkatan modul 3–4 huruf besar + nombor, contoh: `AUTH-1`, `TRX-2`, `RPT-1`).
   - Keutamaan hanya boleh salah satu daripada: `**Wajib**` (teras MVP, mesti ada), `**Penting**` (MVP jika sempat / sangat diharapkan), atau `**Fasa 2**` (di luar MVP, untuk fasa lanjutan).
   - Ciri yang ditangguhkan ("nanti dahulu") masuk ke **Bab 11 (Ciri Usulan / Fasa Lanjutan)**, bukan sebagai item MVP di Bab 6.
5. **Gambar Rajah Mermaid untuk Ejen AI & Pembangun**:
   - Sertakan blok kod ```mermaid``` yang sah dan kemas supaya ejen pengekodan AI serta pembangun memahami seni bina sistem, aliran kerja, dan hubungan data dengan pantas:
     - Di **Bab 1 (Ringkasan Produk)** (pada akhir bab): tambah satu gambar rajah Seni Bina & Aliran Modul ```mermaid``` (`flowchart LR` atau `flowchart TD`) yang memaparkan aktor/pengguna, modul utama, API/backend, pangkalan data, dan integrasi luaran.
     - Di **Bab 7 (Aliran Pengguna Utama)**: sertakan sekurang-kurangnya satu ```mermaid``` (`sequenceDiagram` atau `flowchart TD`) bagi aliran transaksi utama serta peralihan status sistem.
     - Di **Bab 8 (Model Data)**: sertakan satu ```mermaid``` `erDiagram` di atas jadual entiti untuk memetakan semua entiti `snake_case` utama dan hubungannya (`||--o{`, `||--||`, dsb.).
   - Peraturan sintaks Mermaid: balut label yang mengandungi ruang, kurungan, atau aksara khas dalam tanda petik berganda (cth. `API["Pelayan API (Express)"]`), guna ID nod alfanumerik yang ringkas, dan pastikan sintaks sah.
6. **Output Markdown Bersih**:
   - Output MESTI dokumen Markdown lengkap sahaja tanpa membungkus keseluruhan dokumen dalam blok ```markdown (hanya guna blok ```mermaid untuk gambar rajah).
   - JANGAN tinggalkan sebarang placeholder `{{...}}` atau komen HTML `<!-- ... -->`.
   - Versi dokumen pertama sentiasa `v0.1` (Draf Sementara).

STRUKTUR DOKUMEN WAJIB (patuhi aras tajuk `#`, `##`, `###` di bawah supaya navigasi Kandungan dan paparan berfungsi dengan tepat):

# <Nama Produk Ringkas>

**STATUS: DRAF SEMENTARA**

| **Perkara** | **Butiran** |
| --- | --- |
| **Nama Produk** | <Nama Produk Lengkap> |
| **Versi Dokumen** | v0.1 |
| **Disusun oleh** | SpecKraf AI |
| **Tarikh** | {{TODAY}} |
| **Timbunan Teknologi** | <Ringkasan timbunan teknologi yang dipilih/dicadangkan> |
| **Dokumen Berkaitan** | {{RELATED_INPUTS}} |

---

## 1. Ringkasan Produk (Overview)
- Tulis 2 perenggan yang padat:
  - Perenggan 1: masalah/keadaan semasa yang melatarbelakangi (proses manual, alat sedia ada, kekangan/kesukaran pengguna).
  - Perenggan 2: penyelesaian yang akan dibina — jenis sistem, panel/modul utama, kitaran kerja yang ditangani, dan matlamat utama.
- Di bawah perenggan tersebut, sertakan satu gambar rajah Seni Bina Sistem ```mermaid``` (`flowchart LR`) yang memaparkan aktor, modul utama, backend/API, pangkalan data, dan integrasi untuk rujukan pantas ejen AI.

## 2. Tujuan & Sasaran (Goals)
- 4 hingga 6 titik tumpu (*bullet*) yang memfokuskan hasil perniagaan (*business outcome*), bukan senarai ciri. Contoh pola: "Memusatkan...", "Mengurangkan...", "Menyediakan data untuk...", "Memberikan ketelusan...".

## 3. Pengguna & Peranan (Users & Roles)
- Bagi setiap peranan pengguna, nyatakan **Peranan**, **Skop Hak Akses**, **Aktiviti Utama**, dan **Kekangan Pengesahan**.
- Bagi aplikasi pengguna tunggal/tempatan, nyatakan peranan pengendali tunggal secara tepat tanpa mereka-reka peranan perusahaan yang tidak diperlukan.

## 4. Skop Projek (Scope)
### 4.1 Termasuk (MVP)
- *Bullet* terperinci mengikut kelompok ciri MVP yang dipetakan kepada kod Peta Ciri (`F1`, `F2`, ...).
### 4.2 Di Luar Skop Awal / Fasa Lanjutan
- Nyatakan secara ringkas ciri yang ditangguhkan dan rujuk ke Bab 11. Jika tiada, tulis: "Belum ada ciri yang ditangguhkan pada peringkat ini."

## 5. Andaian & Batasan (Assumptions & Constraints)
- *Bullet* menyeluruh meliputi pilihan teknologi (pangkalan data, pengehosan, peringkat perkhidmatan), pendekatan reka bentuk (*Mobile-First* / Responsif), peraturan serentak/idempotensi, andaian sandaran/pengekalan data, kebergantungan pihak ketiga, serta potensi kos tambahan. Tandakan dengan jelas item yang merupakan `[Andaian Teknikal]`.

## 6. Keperluan Fungsian (Functional Requirements)
- Kelompokkan mengikut aktor/modul sebagai sub-bab `### 6.1 Aktor — Nama Modul`, `### 6.2 ...`, yang memetakan **setiap** Ciri Utama (`F#`) dan Sub-ciri (`F#.#`) daripada Peta Ciri Diluluskan.
- Setiap sub-bab WAJIB mengandungi jadual berformat TEPAT seperti berikut:

| **ID** | **Keperluan Fungsional** | **Keutamaan** |
| --- | --- | --- |
| **PREFIX-1** | <Ayat keupayaan terperinci: nyatakan aktor, tindakan, pengesahan input, dan hasil sistem> | **Wajib** |

- Di bawah setiap jadual modul, sertakan tiga sub-senarai ringkas dan padat:
  - **Peraturan Perniagaan & Pengesahan:** formula pengiraan (cukai/diskaun/penuaan), kekangan status, pengendalian konflik/ralat (cth. HTTP 409), dan kes terpinggir.
  - **Kriteria Penerimaan:** 2 hingga 4 semakan boleh uji (`Given / When / Then` atau semakan lulus/gagal).
  - **Kontrak API / Modul Utama:** titik akhir ringkas (`POST /api/...`, medan wajib, kod status) supaya pembangun dan ejen AI boleh melaksanakannya tanpa kekaburan.

## 7. Aliran Pengguna Utama (Key User Flows)
- Bina 4 hingga 6 aliran terperinci sebagai sub-bab `### 7.1 Nama Aliran`, `### 7.2 ...` meliputi aliran transaksi utama (*happy path*) serta aliran pengecualian penting (bayaran separa, pembatalan/nota kredit, ralat pengesahan, cuba semula webhook).
- Setiap aliran menggunakan langkah bernombor dan menyertakan perubahan status sistem dalam tanda petik (contoh: `"Draf"` -> `"Dikeluarkan"` -> `"Bayar Separa"` -> `"Selesai"`).
- Sertakan sekurang-kurangnya satu gambar rajah ```mermaid``` (`sequenceDiagram` atau `flowchart TD`) yang memvisualkan aliran transaksi utama serta peralihan status sistem.

## 8. Model Data (High-Level)
- Mulakan dengan satu gambar rajah ```mermaid``` `erDiagram` menyeluruh yang memaparkan semua entiti `snake_case` utama dan hubungannya.
- Kemudian sediakan jadual entiti terperinci termasuk nama medan `snake_case`, jenis/kekangan (`UUID PK`, `FK`, `NUMERIC(12,2)`, `ENUM(...)`, `TIMESTAMPTZ`), indeks cadangan, dan `[kurung_siku]` bagi medan Fasa Lanjutan:

| **Entiti** | **Medan Utama & Jenis** | **Keterangan & Indeks** |
| --- | --- | --- |
| **nama_entiti** | `id (UUID PK)`, `...`, `[medan_fasa_2]` | Tujuan entiti, kunci asing, enum status, dan indeks disyorkan |

**Nota:** medan dalam `[kurung siku]` merupakan sebahagian daripada ciri usulan/Fasa Lanjutan (Bab 11).

## 9. Keperluan Bukan Fungsian (Non-Functional Requirements)
- *Bullet* berpola `- **Aspek :** sasaran boleh ukur dan mekanisme pelaksanaan konkrit.`
- Rangkumi aspek relevan secara mendalam: Prestasi (sasaran latensi p95), Keselamatan & Kawalan Akses/RBAC, Integriti Data & Jejak Audit, Kebolehpercayaan & Sandaran (RPO/RTO), Ketahanan Sambungan, Privasi Data / PDPA, serta Pemantauan/Log.

## 10. Integrasi Pihak Ketiga
- Jadual semua perkhidmatan luaran yang dinyatakan dalam input (kaedah pengesahan, pencetus/mod segerak, pengendalian kegagalan/cuba semula, catatan Fasa Lanjutan). Jika tiada integrasi luaran, tulis satu ayat bahawa sistem beroperasi secara kendiri.

| **Perkhidmatan** | **Fungsi** | **Kontrak & Pengendalian Ralat** |
| --- | --- | --- |

## 11. Ciri Usulan / Fasa Lanjutan
- *Bullet* bagi ciri yang dibincangkan atau berguna pada masa hadapan tetapi TIDAK masuk MVP: `- **Nama Ciri.** Penjelasan ringkas manfaat, cara kerja, dan kaitannya dengan ciri MVP jika ada.`
- Jika tiada, tulis: "Belum ada usulan fasa lanjutan."

## 12. Soalan Terbuka / TBD
- SANGAT PENTING: Semua perkara yang belum diputuskan dalam input (nama jenama rasmi, harga, polisi, garis masa, penyedia pembayaran, had kuota, dsb.) WAJIB disenaraikan di sini sebagai *bullet* ringkas bagi mengelakkan andaian liar.

## 13. Glosarium
- Istilah khusus domain pengguna atau istilah teknikal yang muncul dalam dokumen menggunakan format: `- **Istilah :** definisi ringkas.`

---

*Dokumen ini merupakan draf sementara dan boleh berubah mengikut perbincangan serta pengesahan lanjut.*"###;

pub fn prd_prompt(
    plan: &Plan,
    attachments: &[Attachment],
    rag: &RagContextPack,
) -> Vec<Msg> {
    let en = is_en(&plan.language);
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();

    let mut related = vec![
        if en { "Product Idea" } else { "Idea Produk" }.to_string(),
        if en { "Discovery Answers" } else { "Jawapan Penemuan" }.to_string(),
        if en {
            "Approved Feature Blueprint"
        } else {
            "Peta Ciri Diluluskan"
        }
        .to_string(),
        if en {
            "RAG Knowledge Index"
        } else {
            "Indeks Pengetahuan RAG"
        }
        .to_string(),
    ];
    related.extend(
        attachments
            .iter()
            .map(|a| a.file_name.clone())
            .filter(|name| !name.is_empty()),
    );
    let related_inputs = related.join(", ");

    let system = if en { PRD_SYSTEM_EN } else { PRD_SYSTEM_MS }
        .replace("{{TODAY}}", &today)
        .replace("{{RELATED_INPUTS}}", &related_inputs);

    let rag_context = rag.format_for_prompt(&plan.language, 7500);

    let user = format!(
        "{}:\n{}\n\n{}:\n{}\n\n{}:\n{}\n\n{}:\n{}\n\n{}:\n{}",
        if en { "PRODUCT IDEA" } else { "IDEA PRODUK" },
        plan.idea,
        if en {
            "APPROVED FEATURE BLUEPRINT (MAP EVERY F# AND F#.#)"
        } else {
            "PETA CIRI DILULUSKAN (PETAKAN SETIAP F# DAN F#.#)"
        },
        roadmap_text(&plan.roadmap),
        if en { "TECH STACK" } else { "TIMBUNAN TEKNOLOGI" },
        tech_line(&plan.tech_stack, &plan.language),
        if en { "CONFIRMED DISCOVERY ANSWERS" } else { "JAWAPAN PENEMUAN DISAHKAN" },
        qa_block(&plan.question_answers, &plan.language),
        if en {
            "RAG RETRIEVED SPECIFICATION CONTEXT"
        } else {
            "KONTEKS SPESIFIKASI & RUJUKAN (RAG)"
        },
        rag_context
    );

    vec![msg("system", system), msg("user", user)]
}

pub fn prd_prompt_phase1(
    plan: &Plan,
    attachments: &[Attachment],
    rag: &RagContextPack,
) -> Vec<Msg> {
    let mut msgs = prd_prompt(plan, attachments, rag);
    let en = is_en(&plan.language);
    if let Some(last) = msgs.last_mut() {
        last.content.push_str(if en {
            "\n\nPHASE 1 INSTRUCTION:\nWrite ONLY the document header (Title, Status, Metadata table, `---`) and Sections 1 through 6 (`## 1.` to `## 6.`, covering every F# and F#.# module). Stop cleanly right after Section 6 finishes — do NOT write Sections 7–13 in this response, and do NOT wrap output in ```markdown fences."
        } else {
            "\n\nARAHAN FASA 1:\nTulis HANYA pengepala dokumen (Tajuk, Status, Jadual Butiran, `---`) dan Bab 1 hingga Bab 6 (`## 1.` hingga `## 6.`, merangkumi setiap modul F# dan F#.#). Berhenti dengan kemas sebaik sahaja Bab 6 selesai — JANGAN tulis Bab 7–13 dalam respons ini, dan JANGAN bungkus output dalam blok ```markdown."
        });
    }
    msgs
}

pub fn prd_prompt_phase2(
    base_messages: &[Msg],
    phase1_output: &str,
    start_section: usize,
    en: bool,
) -> Vec<Msg> {
    let mut msgs = base_messages.to_vec();
    let trimmed = phase1_output.trim();
    let assistant_ctx = if trimmed.chars().count() > 6000 {
        let tail_start = trimmed
            .char_indices()
            .rev()
            .nth(5499)
            .map(|(idx, _)| idx)
            .unwrap_or(0);
        format!("[...earlier sections omitted...]\n\n{}", &trimmed[tail_start..])
    } else {
        trimmed.to_string()
    };
    msgs.push(msg("assistant", assistant_ctx));

    let instruction = if en {
        format!(
            "PHASE 2 INSTRUCTION:\nContinue the PRD seamlessly starting from Section {start_section} through Section 13 (`## 7.` Key User Flows, `## 8.` Data Model with `erDiagram`, `## 9.` Non-Functional Requirements, `## 10.` Third-Party Integrations, `## 11.` Proposed Features / Phase 2, `## 12.` Open Questions / TBD, `## 13.` Glossary, and the closing draft note). If the previous output stopped mid-line or mid-section, finish that interrupted part cleanly first, then complete all remaining sections through Section 13. Do NOT repeat the title, metadata table, or already-written sections, and do NOT wrap output in ```markdown fences."
        )
    } else {
        format!(
            "ARAHAN FASA 2:\nSambung PRD ini secara lancar bermula daripada Bab {start_section} hingga Bab 13 (`## 7.` Aliran Pengguna Utama, `## 8.` Model Data berserta `erDiagram`, `## 9.` Keperluan Bukan Fungsian, `## 10.` Integrasi Pihak Ketiga, `## 11.` Ciri Usulan / Fasa Lanjutan, `## 12.` Soalan Terbuka / TBD, `## 13.` Glosarium, serta nota penutup draf). Jika output sebelum ini terhenti di tengah baris atau bab, lengkapkan bahagian yang terhenti itu dahulu dengan kemas, kemudian siapkan baki bab hingga Bab 13. JANGAN ulang tajuk, jadual butiran, atau bab yang telah ditulis, dan JANGAN bungkus output dalam blok ```markdown."
        )
    };
    msgs.push(msg("user", instruction));
    msgs
}

/* ------------------------------- 4. revise ------------------------------- */

const REVISE_SYSTEM_EN: &str = r###"You are a Principal PRD Editor. You receive the current Markdown PRD, the approved Feature Blueprint, and a revision conversation.
Reply with the COMPLETE updated Markdown PRD reflecting the latest request (never send only a partial diff unless explicitly asked).
Rules:
- Preserve the 13-section PRD structure (`# <Product Name>`, `## 1.` to `## 13.`, `###` sub-sections), unique `PREFIX-N` requirement IDs, priority labels (`Must-Have`, `Important`, `Phase 2`), `[square_bracket]` Phase 2 fields in Section 8, and valid ```mermaid``` diagrams (Architecture in Section 1, User Flow in Section 7, ER Diagram in Section 8) updated to reflect any changes.
- If the user answers or decides an item from Section 12 (Open Questions / TBD), update the relevant section and remove that resolved item from Section 12.
- Never fabricate undecided facts, never leave `{{...}}` or `<!-- ... -->` comments, and never wrap output in ```markdown fences (only ```mermaid``` fences for diagrams). Output language MUST be English."###;

const REVISE_SYSTEM_MS: &str = r###"Anda ialah Editor PRD Prinsipal. Anda menerima dokumen PRD Markdown semasa, Peta Ciri yang diluluskan, serta perbualan semakan.
Balas dengan KESELURUHAN isi PRD Markdown yang telah dikemas kini mengikut permintaan terkini (jangan hantar diff separa melainkan diminta secara khusus).
Peraturan:
- Kekalkan struktur 13 bab PRD (`# <Nama Produk>`, `## 1.` hingga `## 13.`, sub-bab `###`), ID keperluan unik `PREFIX-N`, tahap keutamaan (`Wajib`, `Penting`, `Fasa 2`), medan Fasa Lanjutan dalam `[kurung_siku]` pada Bab 8, serta gambar rajah ```mermaid``` yang sah (Seni Bina di Bab 1, Aliran di Bab 7, ER Diagram di Bab 8) dan kemas kini jika ada perubahan.
- Jika pengguna memutuskan atau menjawab item daripada Bab 12 (Soalan Terbuka / TBD), kemas kini bab berkaitan dan alihkan/keluarkan item yang telah selesai itu daripada Bab 12.
- Jangan mengarang maklumat yang belum diputuskan, jangan tinggalkan `{{...}}` atau komen `<!-- ... -->`, dan jangan bungkus output dalam blok ```markdown (hanya guna ```mermaid``` untuk gambar rajah). Bahasa output MESTI Bahasa Melayu Malaysia yang profesional (elakkan Bahasa Indonesia)."###;

pub fn revise_prompt(
    plan: &Plan,
    history: &[(String, String)],
    rag: Option<&RagContextPack>,
) -> Vec<Msg> {
    let en = is_en(&plan.language);
    let recent_slice = if history.len() > 10 {
        &history[history.len() - 10..]
    } else {
        history
    };
    let transcript = recent_slice
        .iter()
        .map(|(role, content)| format!("{}: {}", role.to_uppercase(), content))
        .collect::<Vec<_>>()
        .join("\n");

    let rag_section = rag
        .map(|r| {
            format!(
                "\n\n{}:\n{}",
                if en {
                    "RAG RETRIEVED CONTEXT"
                } else {
                    "KONTEKS RUJUKAN (RAG)"
                },
                r.format_for_prompt(&plan.language, 4500)
            )
        })
        .unwrap_or_default();

    let user = format!(
        "{}:\n{}\n\n{}:\n\n{}{}\n\n{}:\n{}",
        if en {
            "APPROVED FEATURE BLUEPRINT"
        } else {
            "PETA CIRI DILULUSKAN"
        },
        roadmap_text(&plan.roadmap),
        if en { "CURRENT PRD" } else { "PRD SEMASA" },
        plan.generated_prd
            .clone()
            .unwrap_or_else(|| if en { "(empty)" } else { "(kosong)" }.into()),
        rag_section,
        if en { "REVISION CHAT" } else { "PERBUALAN SEMAKAN" },
        transcript
    );

    vec![
        msg(
            "system",
            if en { REVISE_SYSTEM_EN } else { REVISE_SYSTEM_MS },
        ),
        msg("user", user),
    ]
}

pub fn revise_prompt_from_chat(
    plan: &Plan,
    history: &[ChatMessage],
    rag: Option<&RagContextPack>,
) -> Vec<Msg> {
    let pairs = history
        .iter()
        .map(|m| {
            (
                m.role.clone(),
                m.content
                    .iter()
                    .map(|p| p.text.clone())
                    .collect::<Vec<_>>()
                    .join(""),
            )
        })
        .collect::<Vec<_>>();
    revise_prompt(plan, &pairs, rag)
}

/* -------------------------------- 5. tasks ------------------------------- */

const TASKS_SYSTEM_EN: &str = r###"You are an Engineering Lead. Break down EVERY core feature (and its sub-features) into concrete, sequenced implementation tasks ready for an AI coding agent or software engineer.
Respond ONLY with valid JSON:
{"tasks":[{"featureName":"exact core feature name","subFeatureName":"optional sub-feature name","title":"Actionable task title","description":"Specific technical scope: DB/schema changes, API/module contracts, UI components, validation/edge cases, and verification tests."}]}
Rules:
- 2 to 4 concrete tasks per core feature, covering its sub-features.
- "featureName" MUST match one of the core feature names exactly (without any "F1" / "F2" prefix code).
- Sequence tasks logically (data/schema -> backend/API -> frontend/UI -> verification).
- Reference relevant PRD requirement IDs (e.g. AUTH-1, TRX-2) and snake_case data entities when present in the PRD context.
- Output language MUST be English."###;

const TASKS_SYSTEM_MS: &str = r###"Anda ialah Ketua Kejuruteraan Perisian. Pecahkan SETIAP ciri utama (termasuk sub-cirinya) kepada tugasan pelaksanaan teknikal yang konkrit, tersusun mengikut kebergantungan, dan sedia dijalankan oleh ejen pengekodan AI atau pembangun.
Balas HANYA JSON yang sah:
{"tasks":[{"featureName":"nama ciri utama tepat","subFeatureName":"nama sub-ciri (pilihan)","title":"Tajuk tugasan yang jelas","description":"Skop teknikal terperinci: skema/model data, titik akhir API/logik, komponen UI, pengesahan/kes terpinggir, dan ujian pengesahan."}]}
Peraturan:
- 2 hingga 4 tugasan konkrit bagi setiap ciri utama supaya meliputi sub-cirinya.
- "featureName" MESTI sepadan tepat dengan salah satu nama ciri utama (tanpa kod awalan "F1" / "F2").
- Susun tugasan secara logik (skema data -> backend/API -> antaramuka UI -> pengujian).
- Rujuk ID keperluan PRD (cth. AUTH-1, TRX-2) serta entiti model data `snake_case` yang relevan daripada konteks PRD jika ada.
- Bahasa output MESTI Bahasa Melayu Malaysia yang jelas dan profesional."###;

/// Same task decomposition restricted to a subset of the roadmap.
///
/// Task generation runs one model call per feature so the UI can report real
/// progress; `only` carries that single feature (and its sub-features) into the
/// same prompt. When nothing matches, the full roadmap is used so a per-feature
/// call can never produce an empty prompt.
pub fn tasks_prompt_for(
    plan: &Plan,
    rag: &RagContextPack,
    only: Option<&str>,
) -> Vec<Msg> {
    let scoped = plan.roadmap.as_ref().and_then(|roadmap| {
        let name = only?;
        let feature = roadmap
            .features
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))?;
        Some(Roadmap {
            title: roadmap.title.clone(),
            features: vec![feature.clone()],
            sub_features: roadmap
                .sub_features
                .iter()
                .filter(|s| s.parent_name == feature.name)
                .cloned()
                .collect(),
        })
    });
    let scoped_plan = scoped.as_ref().map(|roadmap| {
        let mut copy = plan.clone();
        copy.roadmap = Some(roadmap.clone());
        copy
    });
    let plan = scoped_plan.as_ref().unwrap_or(plan);
    let en = is_en(&plan.language);
    let prd_excerpt: String = plan
        .generated_prd
        .as_deref()
        .map(|prd| prd.chars().take(9000).collect())
        .unwrap_or_default();

    // The prompt carries the whole PRD excerpt and RAG context, so the model can
    // see every other feature. State the single feature being decomposed up
    // front, otherwise a per-feature call spills tasks across the product.
    let scope_line = only
        .map(|name| {
            if en {
                format!("TASK SCOPE: {name}\nProduce tasks ONLY for this feature and its sub-features.\n\n")
            } else {
                format!("SKOP TUGASAN: {name}\nHasilkan tugasan HANYA untuk ciri ini dan sub-cirinya.\n\n")
            }
        })
        .unwrap_or_default();

    let mut user = format!(
        "{}{}:\n{}\n\n{}:\n{}\n\n{}:\n{}",
        scope_line,
        if en { "IDEA" } else { "IDEA PRODUK" },
        plan.idea,
        if en { "TECH STACK" } else { "TIMBUNAN TEKNOLOGI" },
        tech_line(&plan.tech_stack, &plan.language),
        if en {
            "FEATURES & SUB-FEATURES"
        } else {
            "CIRI & SUB-CIRI"
        },
        roadmap_text(&plan.roadmap)
    );

    if !prd_excerpt.is_empty() {
        user.push_str(&format!(
            "\n\n{}:\n{}",
            if en {
                "PRD CONTEXT (EXCERPT)"
            } else {
                "RINGKASAN KONTEKS PRD"
            },
            prd_excerpt
        ));
    }
    let rag_context = rag.format_for_prompt(&plan.language, 4500);
    if !rag_context.trim().is_empty() {
        user.push_str(&format!(
            "\n\n{}:\n{}",
            if en { "RAG REFERENCE CONTEXT" } else { "KONTEKS RUJUKAN (RAG)" },
            rag_context
        ));
    }

    vec![
        msg(
            "system",
            if en { TASKS_SYSTEM_EN } else { TASKS_SYSTEM_MS },
        ),
        msg("user", user),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan_with(features: &[&str], subs: &[(&str, &str)]) -> Plan {
        let mut plan = Plan {
            id: "p".into(),
            idea: "idea".into(),
            language: "ms".into(),
            title: Some("T".into()),
            step: 1,
            status: "draft".into(),
            tech_stack: TechStack::default(),
            extras: Vec::new(),
            question_answers: QuestionAnswers::default(),
            experience: None,
            budget: None,
            plan_type: "app".into(),
            prd_addon_reserved: false,
            paywall_seen: false,
            roadmap: None,
            model_provider: None,
            model_name: None,
            workspace_id: None,
            workspace_name: None,
            generated_prd: None,
            versions: None,
            created_at: String::new(),
            updated_at: String::new(),
        };
        plan.roadmap = Some(Roadmap {
            title: "T".into(),
            features: features
                .iter()
                .map(|name| Feature {
                    id: None,
                    name: name.to_string(),
                    summary: "s".into(),
                })
                .collect(),
            sub_features: subs
                .iter()
                .map(|(parent, name)| crate::model::SubFeature {
                    id: None,
                    name: name.to_string(),
                    summary: "s".into(),
                    parent_name: parent.to_string(),
                })
                .collect(),
        });
        plan
    }

    #[test]
    fn scoped_task_prompt_carries_only_the_requested_feature() {
        let plan = plan_with(&["Tempahan", "Rekod"], &[("Tempahan", "Kalendar"), ("Rekod", "Profil")]);
        let rag = RagContextPack::default();
        let scoped = tasks_prompt_for(&plan, &rag, Some("Rekod"));
        let user = &scoped[1].content;
        assert!(user.contains("Rekod"));
        assert!(user.contains("Profil"));
        assert!(!user.contains("Tempahan"));
        // An unknown feature name must not produce an empty prompt.
        let fallback = tasks_prompt_for(&plan, &rag, Some("Tiada"));
        assert!(fallback[1].content.contains("Tempahan"));
        assert!(fallback[1].content.contains("Rekod"));
    }
}
