//! Hybrid Retrieval-Augmented Generation (RAG) engine for KrafPRD.
//!
//! Combines two complementary knowledge layers in SQLite:
//! 1. Curated Domain & Engineering Playbooks (`plan_id = "__global__"`):
//!    archetype schemas, business rules, edge cases, state machines, NFRs, and
//!    stack-specific implementation contracts in Bahasa Melayu & English.
//! 2. Live Per-Plan Knowledge Chunks (`plan_id = <plan.id>`):
//!    semantic heading/paragraph chunks of user attachments, discovery Q&A
//!    decisions, tech stack, feature blueprint, and generated PRD sections.
//!
//! Retrieval uses SQLite FTS5 `bm25()` candidate generation with bilingual
//! Malay/English query expansion, Malay affix stemming, character 3-gram
//! similarity reranking, and Maximal Marginal Relevance (MMR) deduplication.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use serde_json::Value;
use sqlx::{Row, SqlitePool};

use crate::db::{self, new_id, now_iso};
use crate::error::AppResult;
use crate::model::{Attachment, Plan};

pub const GLOBAL_PLAN_ID: &str = "__global__";
const CORPUS_VERSION: &str = "rag_corpus_v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RagStage {
    Questions,
    FollowUpQuestions,
    Tech,
    Roadmap,
    Prd,
    Revise,
    Tasks,
}

#[derive(Debug, Clone)]
pub struct NewChunk {
    pub source_type: String,
    pub source_id: String,
    pub title: String,
    pub section: String,
    pub tags: String,
    pub language: String,
    pub content: String,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetrievedChunk {
    pub id: String,
    pub source_type: String,
    pub title: String,
    pub section: String,
    pub tags: String,
    pub content: String,
    pub score: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WebRagSource {
    pub title: String,
    pub url: String,
    pub provider: String,
    pub snippet: String,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RagContextPack {
    pub detected_domains: Vec<String>,
    pub domain_chunks: Vec<RetrievedChunk>,
    pub project_chunks: Vec<RetrievedChunk>,
    pub stack_chunks: Vec<RetrievedChunk>,
    pub web_sources: Vec<WebRagSource>,
    pub unresolved_gaps: Vec<String>,
    pub total_indexed_chunks: usize,
}

impl RagContextPack {
    pub fn total_retrieved(&self) -> usize {
        self.domain_chunks.len() + self.project_chunks.len() + self.stack_chunks.len()
    }

    /// Formats retrieved knowledge into a compact, high-signal prompt section.
    pub fn format_for_prompt(&self, language: &str, max_chars: usize) -> String {
        let en = language == "en";
        let mut sections = Vec::new();
        let mut budget = max_chars;

        if !self.detected_domains.is_empty() {
            let label = if en {
                "DETECTED PRODUCT ARCHETYPE(S)"
            } else {
                "ARKETIP DOMAIN DIKENAL PASTI"
            };
            sections.push(format!("{label}: {}", self.detected_domains.join(", ")));
        }

        let mut push_group = |heading: &str, items: &[RetrievedChunk]| {
            if items.is_empty() || budget < 160 {
                return;
            }
            let mut lines = vec![format!("### {heading}")];
            for (idx, item) in items.iter().enumerate() {
                if budget < 120 {
                    break;
                }
                let header = if item.section.is_empty() {
                    format!("[R{}] {} ({})", idx + 1, item.title, item.source_type)
                } else {
                    format!(
                        "[R{}] {} — {} ({})",
                        idx + 1,
                        item.title,
                        item.section,
                        item.source_type
                    )
                };
                let take_len = budget.saturating_sub(header.len() + 4).min(1400);
                let snippet = truncate_clean(&item.content, take_len);
                if snippet.is_empty() {
                    continue;
                }
                let entry = format!("{header}\n{snippet}");
                budget = budget.saturating_sub(entry.len() + 2);
                lines.push(entry);
            }
            if lines.len() > 1 {
                sections.push(lines.join("\n\n"));
            }
        };

        push_group(
            if en {
                "Retrieved Project, Attachment & Web Research Context"
            } else {
                "Konteks Projek, Lampiran & Carian Internet (Web-RAG)"
            },
            &self.project_chunks,
        );

        push_group(
            if en {
                "Retrieved Domain Reference Patterns & Edge-Case Checklist (Apply Where Relevant, Never Fabricate Business Facts)"
            } else {
                "Rujukan Corak Domain & Senarai Semak Kes Terpinggir RAG (Panduan Seni Bina — Jangan Reka Keputusan Perniagaan)"
            },
            &self.domain_chunks,
        );

        push_group(
            if en {
                "Retrieved Tech-Stack Implementation Patterns"
            } else {
                "Corak Pelaksanaan Timbunan Teknologi (RAG)"
            },
            &self.stack_chunks,
        );

        if !self.unresolved_gaps.is_empty() {
            let heading = if en {
                "### Unresolved / Skipped Items (Route to Open Questions / TBD if Still Undecided)"
            } else {
                "### Perkara Belum Diputuskan / Dilangkau (Senaraikan di Bab 12 Soalan Terbuka / TBD Jika Tiada Jawapan)"
            };
            sections.push(format!(
                "{heading}\n{}",
                self.unresolved_gaps
                    .iter()
                    .map(|g| format!("- {g}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ));
        }

        sections.join("\n\n")
    }
}

/* ---------------------------- corpus seeding ----------------------------- */

struct PlaybookSeed {
    id: &'static str,
    source_type: &'static str,
    title: &'static str,
    section: &'static str,
    tags: &'static str,
    content: &'static str,
}

const GLOBAL_PLAYBOOKS: &[PlaybookSeed] = &[
    PlaybookSeed {
        id: "dom-portfolio-linktree",
        source_type: "domain_playbook",
        title: "Personal Website, Portfolio & Link-in-Bio CMS (Linktree Style)",
        section: "Domain Entities, Discovery Ambiguities & Workflows",
        tags: "portfolio website peribadi personal profil profile linktree link-in-bio bio pautan sosial karya projek project showcase resume cv blog creator cms seo",
        content: "Archetype: Personal Portfolio & Link-in-Bio CMS.\n\
Critical Discovery Questions to Resolve:\n\
1. Content Block Types: social icon links, prioritized CTA buttons (Linktree cards), project/case-study gallery with tech tags, rich bio/experience timeline, downloadable CV PDF, embedded media (YouTube/Spotify/GitHub pinned repos), testimonials.\n\
2. Publishing & Preview Workflow: immediate live update vs Draft -> Preview -> Published state machine with version rollback, scheduled link activation/expiry dates, drag-and-drop `sort_order` re-sequencing.\n\
3. Public URL, Branding & SEO: single-owner root domain vs multi-profile `/@username` slugs, custom theme tokens (light/dark, accent, card layout), dynamic OpenGraph image, meta title/description, `sitemap.xml`, JSON-LD `Person` schema.\n\
4. Lead Capture & Contact: contact form fields, anti-spam protection (honeypot, rate-limit per IP, Turnstile), email/Telegram/WhatsApp notification routing, inbox status (`unread`, `read`, `replied`, `archived`).\n\
5. Analytics & Privacy: privacy-friendly pageview & per-link click tracking (`referrer`, `utm_source`, `device_type`, `country`), daily rollup aggregation without storing raw visitor PII.\n\
Core `snake_case` Entities: `profiles`, `link_blocks` (`id`, `profile_id`, `block_type`, `title`, `url`, `icon`, `sort_order`, `status`, `starts_at`, `ends_at`), `projects` (`slug`, `summary`, `body_md`, `cover_asset_id`, `demo_url`, `repo_url`, `tags`, `is_featured`, `status`), `content_revisions`, `media_assets` (MIME JPG/PNG/WebP/PDF, size cap, width/height, alt_text), `contact_messages`, `analytics_events`.",
    },
    PlaybookSeed {
        id: "dom-invoicing-sme",
        source_type: "domain_playbook",
        title: "SME Invoicing, Quotation, Accounting & Tax (Malaysia SST / e-Invois)",
        section: "Calculations, State Machine & Compliance",
        tags: "invois invoice sebut harga quotation bil billing akaun accounting cukai tax sst lhdn e-invois myinvois pks sme resit receipt bayaran payment nota kredit credit note cashflow aliran tunai",
        content: "Archetype: Invoicing, Quotation & Billing System.\n\
Critical Discovery Questions to Resolve:\n\
1. Document Lifecycle & Numbering: Quotation (`QT-YYYYMM-NNNN`) one-click conversion to Invoice (`INV-YYYYMM-NNNN`), immutable sequential numbering upon issue, Credit Note / Void rules (never hard-delete issued invoices).\n\
2. Pricing & Tax Formulas: line-item quantity × unit_price (`NUMERIC(12,2)` or integer sen/cents), line discount (% or fixed) vs invoice-level discount, Malaysia SST (6% / 8% service tax or tax-exempt per item), rounding to 2 decimal places (`HALF_UP`), multi-currency vs MYR only.\n\
3. Compliance (LHDN MyInvois): optional/mandatory TIN, BRN/SSM registration, MSIC code, buyer classification, e-Invoice validation status.\n\
4. Payment & Reconciliation: partial payments (`Draft` -> `Issued` -> `Partially Paid` -> `Paid` -> `Overdue` -> `Void`), payment proof upload vs online gateway (FPX / DuitNow QR / Stripe) with idempotent webhook signature verification, automated WhatsApp/email overdue reminders (H-3, Due Date, H+7), AR aging report (0-30, 31-60, 61-90, >90 days).\n\
Core `snake_case` Entities: `organizations`, `customers`, `catalog_items`, `quotations`, `invoices`, `invoice_lines`, `payments`, `credit_notes`, `reminder_logs`, `audit_logs`.",
    },
    PlaybookSeed {
        id: "dom-booking-clinic",
        source_type: "domain_playbook",
        title: "Appointment Booking, Clinic, Salon & Service Scheduling",
        section: "Slot Concurrency, Deposits & Patient/Client Records",
        tags: "tempahan booking janji temu appointment klinik clinic doktor doctor pesakit patient kalendar calendar slot jadual schedule salon spa servis deposit peringatan sms whatsapp",
        content: "Archetype: Appointment & Resource Scheduling Portal.\n\
Critical Discovery Questions to Resolve:\n\
1. Slot & Roster Model: fixed slot duration (e.g. 30m) vs service-dependent duration + cleanup buffer, provider/doctor working hours, break times, public holiday blackouts, multi-room/chair constraints.\n\
2. Concurrency & Hold Rules: atomic double-booking prevention (unique constraint / serializable lock returning HTTP 409 Conflict), temporary slot hold TTL (e.g. 10-15 min `Pending Deposit` before auto-release), walk-in queue integration.\n\
3. Deposit, Reschedule & Cancellation Policy: full vs fixed/% deposit via FPX/card, minimum notice window (e.g. 24h) for free reschedule, forfeiture vs credit wallet on no-show.\n\
4. Records & PDPA Compliance: patient/customer profile, allergies/treatment notes visibility (doctor-only RBAC vs reception), PDPA consent capture, audit log on medical record reads/edits, automated 24h & 2h SMS/WhatsApp reminders.\n\
Core `snake_case` Entities: `providers`, `services`, `provider_schedules`, `schedule_exceptions`, `patients`, `appointments` (`status`: `pending_deposit`, `confirmed`, `checked_in`, `completed`, `cancelled`, `no_show`), `payments`, `treatment_notes`, `notification_jobs`.",
    },
    PlaybookSeed {
        id: "dom-inventory-pos",
        source_type: "domain_playbook",
        title: "Multi-Branch Inventory, Warehouse & Retail POS",
        section: "Stock Ledger, Barcode & Outlet Sync",
        tags: "inventori inventory stok stock gudang warehouse kedai store runcit retail pos kod bar barcode sku cawangan branch pesanan belian supplier pembekal jualan",
        content: "Archetype: Inventory & Retail Operations.\n\
Critical Discovery Questions to Resolve:\n\
1. Product & SKU Granularity: simple SKU vs matrix variants (size/color), batch/expiry tracking (FEFO), unit of measure conversions (box -> piece), barcode/QR format (EAN-13, Code128).\n\
2. Stock Integrity & Ledger: append-only `stock_movements` (`sale`, `purchase_receive`, `transfer_out`, `transfer_in`, `adjustment`, `return`) updating cached `stock_balances` inside ACID transactions; negative stock prevention vs backorder policy.\n\
3. Multi-Branch & Transfers: branch-isolated staff roles vs HQ global visibility, two-step stock transfer (`Dispatched` -> `Received` with variance logging), per-branch `min_reorder_level` alerts.\n\
4. Offline/Mobile Resilience: mobile camera barcode scanning, offline POS queue with client `idempotency_key` sync, shift cash drawer open/close reconciliation.\n\
Core `snake_case` Entities: `branches`, `categories`, `products`, `product_variants`, `stock_balances`, `stock_movements`, `suppliers`, `purchase_orders`, `stock_transfers`, `sales_orders`.",
    },
    PlaybookSeed {
        id: "dom-ecommerce-marketplace",
        source_type: "domain_playbook",
        title: "E-Commerce Storefront & Multi-Vendor Marketplace",
        section: "Catalog, Checkout, Fulfillment & Refunds",
        tags: "edagang e-dagang ecommerce marketplace pasaran kedai online troli cart checkout pesanan order penghantaran shipping kurier baucar voucher diskaun vendor penjual",
        content: "Archetype: E-Commerce / Marketplace.\n\
Critical Discovery Questions to Resolve:\n\
1. Seller Structure: single-merchant storefront vs multi-vendor marketplace with seller onboarding, commission split, and escrow payout settlement.\n\
2. Cart, Inventory Hold & Promotions: guest vs authenticated cart merge, stock deduction timing (at payment creation vs webhook confirmation), voucher usage caps (atomic decrement) & stacking rules.\n\
3. Shipping & Fulfillment: weight/zone shipping matrix vs courier API (PosLaju/J&T/DHL), tracking number lifecycle (`paid` -> `packed` -> `shipped` -> `delivered`), digital product instant download.\n\
4. Returns, Refunds & Disputes: return window, partial/full refund state transitions, payment gateway webhook signature & replay protection.\n\
Core `snake_case` Entities: `products`, `product_variants`, `carts`, `cart_items`, `orders`, `order_items`, `payments`, `shipments`, `vouchers`, `refund_requests`, `reviews`.",
    },
    PlaybookSeed {
        id: "dom-b2b-saas-ops",
        source_type: "domain_playbook",
        title: "B2B SaaS, Internal Operations, CRM, HR & Approval Workflows",
        section: "Multi-Tenancy, RBAC, Approvals & Auditability",
        tags: "saas b2b crm erp hr cuti leave tuntutan claim kelulusan approval organisasi tenant syarikat staf pekerja projek tiket helpdesk operasi papan pemuka dashboard",
        content: "Archetype: B2B SaaS & Internal Operations Platform.\n\
Critical Discovery Questions to Resolve:\n\
1. Tenancy & Access Control: single-company deployment vs multi-tenant SaaS (`organization_id` row isolation), RBAC role matrix (`owner`, `admin`, `approver`, `member`, `viewer`), SSO/magic-link/password auth, user invitation expiry.\n\
2. Approval & State Workflows: single-stage vs multi-level sequential approvals, delegation/escalation rules, rejection with mandatory reason, resubmission audit history.\n\
3. Reporting, Imports & Quotas: CSV/XLSX bulk import validation (dry-run row error report), filtered exports, dashboard KPI aggregations, plan tier limits (seats, storage, monthly records).\n\
Core `snake_case` Entities: `organizations`, `users`, `memberships`, `roles_permissions`, `invitations`, `workflow_requests`, `approval_steps`, `attachments`, `audit_logs`, `notifications`.",
    },
    PlaybookSeed {
        id: "dom-lms-edtech",
        source_type: "domain_playbook",
        title: "Learning Management System (LMS), Courses & Assessments",
        section: "Curriculum, Progress Tracking, Quizzes & Certificates",
        tags: "kursus course pembelajaran lms pendidikan edtech pelajar student guru pengajar kuiz quiz peperiksaan exam sijil certificate video modul kelas",
        content: "Archetype: LMS & Online Education Platform.\n\
Critical Discovery Questions to Resolve:\n\
1. Enrollment & Access: open self-enrollment, paid per-course/subscription, or cohort-based drip schedule; prerequisite lesson locking.\n\
2. Content & Media Delivery: Markdown/text lessons, hosted video streaming (signed URLs, resume playback timestamp), downloadable worksheets.\n\
3. Assessment & Certification: auto-graded MCQ vs instructor-graded rubric, attempt limits, randomized question bank, passing score threshold, verifiable PDF certificate with unique verification code.\n\
Core `snake_case` Entities: `courses`, `course_modules`, `lessons`, `enrollments`, `lesson_progress`, `quizzes`, `quiz_questions`, `quiz_attempts`, `certificates`.",
    },
    PlaybookSeed {
        id: "dom-ai-rag-workflow",
        source_type: "domain_playbook",
        title: "AI Assistant, RAG Knowledge Base, Chatbot & Agent Automation",
        section: "Ingestion, Retrieval Grounding, Streaming & Quotas",
        tags: "ai llm chatbot ejen agent rag carian semantik dokumen prompt automasi ringkasan generasi sembang pembantu pintar",
        content: "Archetype: AI / LLM / RAG Application.\n\
Critical Discovery Questions to Resolve:\n\
1. Knowledge Ingestion & Grounding: supported file types (PDF/MD/TXT/URL), chunking & re-indexing triggers, strict citation links back to source passages, hallucination fallback behavior when confidence is low.\n\
2. Model Routing & Privacy: BYOM user keys vs platform-managed keys, PII redaction before upstream calls, streaming SSE token rendering, fallback model on rate-limit/timeout.\n\
3. Cost Guardrails & Evaluation: per-user daily token/message quotas, prompt injection input sanitization, user feedback (`thumbs_up`/`thumbs_down`) and conversation export.\n\
Core `snake_case` Entities: `knowledge_sources`, `document_chunks`, `conversations`, `messages`, `citations`, `usage_ledgers`, `feedback_ratings`.",
    },
    PlaybookSeed {
        id: "dom-devtool-api-cli",
        source_type: "domain_playbook",
        title: "Developer Tool, CLI, Webhook Service & Public API Platform",
        section: "API Keys, Idempotency, Webhooks & DX",
        tags: "cli terminal api sdk developer pembangun webhook token integrasi devops pemantauan log",
        content: "Archetype: Developer Tool / API Service / CLI.\n\
Critical Discovery Questions to Resolve:\n\
1. Interface & Config: interactive TUI vs non-interactive flags (`--json`, `--yes`), exit code contract, config precedence (flags > env vars > config file).\n\
2. Auth & Security: SHA-256 hashed API keys with visible prefix, scoped permissions, token-bucket rate limiting (`429 Too Many Requests` + `Retry-After`).\n\
3. Reliability: `Idempotency-Key` header deduplication, outbound webhook HMAC-SHA256 signatures, dead-letter queue & exponential backoff retries.\n\
Core `snake_case` Entities: `projects`, `api_keys`, `webhook_endpoints`, `webhook_deliveries`, `request_logs`, `rate_limit_counters`.",
    },
    PlaybookSeed {
        id: "stack-nextjs-prisma-supabase",
        source_type: "stack_pattern",
        title: "Next.js (App Router) + Tailwind + Prisma/PostgreSQL + Supabase/Vercel",
        section: "Architecture, Auth, Validation & Storage Contracts",
        tags: "next.js nextjs app router tailwind prisma postgresql postgres supabase vercel typescript server actions route handlers",
        content: "Tech Stack Reference: Next.js App Router + PostgreSQL (Prisma / Supabase) + Vercel.\n\
- Routing & Mutations: Use Server Components for fast initial reads (`revalidateTag` / ISR for public pages like portfolios/catalogs) and Route Handlers (`/api/...`) or Server Actions validated strictly with Zod schemas for mutations.\n\
- Auth & Authorization: Enforce session + role checks inside server-side data-access/API handlers (never rely solely on client UI hiding or edge middleware). Use Supabase Auth or Auth.js with HTTP-only secure cookies.\n\
- Media Uploads: Upload binary files (images/PDFs) via signed upload URLs directly to Supabase Storage / S3-compatible bucket (enforce MIME whitelist & max byte size), storing canonical path + metadata in PostgreSQL.\n\
- Database Discipline: Use `UUID` or `CUID` primary keys, explicit foreign key indexes, `TIMESTAMPTZ` (`created_at`, `updated_at`), and interactive Prisma `$transaction` for multi-table state changes.",
    },
    PlaybookSeed {
        id: "stack-api-backend-relational",
        source_type: "stack_pattern",
        title: "REST API Backend (Node Fastify/Express, Python FastAPI, Go, Rust Axum) + SQL",
        section: "API Contracts, Pagination, Concurrency & Error Envelopes",
        tags: "node.js fastify express nestjs python fastapi django go fiber chi rust axum laravel spring boot postgresql mysql sqlite docker railway vps",
        content: "Tech Stack Reference: Modular REST API + Relational Database.\n\
- API Contract Standard: Versioned JSON endpoints (`/api/v1/...`), uniform error payload (`{\"error\":{\"code\":\"...\",\"message\":\"...\"}}`), explicit HTTP status codes (`200`, `201`, `400` validation, `401` unauthenticated, `403` forbidden, `404` missing, `409` state/uniqueness conflict, `422` domain rule violation, `429` rate-limited).\n\
- Concurrency & Integrity: Wrap state transitions and counters in ACID transactions; enforce unique constraints at the database level; support cursor/offset pagination with bounded `limit` (max 100).\n\
- Background Work: Decouple slow side effects (emails, WhatsApp/SMS webhooks, PDF rendering, CSV exports) from synchronous request latency with retry logging.",
    },
    PlaybookSeed {
        id: "stack-mobile-offline",
        source_type: "stack_pattern",
        title: "Mobile & Cross-Platform Apps (Flutter, React Native Expo, PWA)",
        section: "Responsive Touch UX, Push Notifications & Offline Sync",
        tags: "flutter react native expo mobile mudah alih ios android pwa kamera imbasan offline push notification",
        content: "Tech Stack Reference: Mobile / Offline-Capable Client.\n\
- Connectivity Resilience: Cache critical read views locally (SQLite / MMKV / IndexedDB), queue offline mutations with client-generated UUIDs, and surface clear sync/conflict banners.\n\
- Device Capabilities: Handle camera/gallery permission denial gracefully, compress uploaded photos client-side (< 1.5MB), and manage FCM/APNs push token registration & revocation on logout.",
    },
    PlaybookSeed {
        id: "nfr-security-compliance-my",
        source_type: "nfr_playbook",
        title: "Production NFRs, Security, Audit Trail & Malaysia PDPA Baseline",
        section: "Measurable Non-Functional Targets",
        tags: "keselamatan security pdpa privasi audit prestasi performance backup sandaran rpo rto logging rate limit rbac owasp",
        content: "Standard Production Non-Functional & Compliance Patterns:\n\
- Performance: Public/read pages p95 < 400ms (cached/SSR LCP < 2.0s), authenticated API mutations p95 < 500ms, indexed foreign keys & composite filter columns.\n\
- Security & Auth: Argon2id/bcrypt password hashing or OAuth/magic-link, CSRF/SameSite cookies, server-side RBAC on every mutation, rate limiting on login/public forms (e.g. 5–10 req/min/IP), strict file upload MIME + size validation.\n\
- Data Integrity & Audit: Immutable `audit_logs` (`actor_id`, `action`, `entity_type`, `entity_id`, `before_json`, `after_json`, `ip_address`, `created_at`) for sensitive state changes; automated daily DB backups (RPO <= 24h, RTO <= 2h).\n\
- Privacy (PDPA Malaysia): Collect minimal necessary PII, encrypt secrets/tokens at rest, TLS 1.2+ in transit, support account/data export and deletion/anonymization.",
    },
];

/// Ensures the curated global RAG playbooks are indexed in SQLite.
pub async fn ensure_global_corpus(pool: &SqlitePool) -> AppResult<()> {
    let current = db::get_setting(pool, "rag_corpus_version")
        .await?
        .and_then(|v| v.as_str().map(str::to_string));
    if current.as_deref() == Some(CORPUS_VERSION) {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rag_chunks WHERE plan_id = ?")
            .bind(GLOBAL_PLAN_ID)
            .fetch_one(pool)
            .await
            .unwrap_or(0);
        if count >= GLOBAL_PLAYBOOKS.len() as i64 {
            return Ok(());
        }
    }

    let chunks: Vec<NewChunk> = GLOBAL_PLAYBOOKS
        .iter()
        .map(|seed| NewChunk {
            source_type: seed.source_type.to_string(),
            source_id: seed.id.to_string(),
            title: seed.title.to_string(),
            section: seed.section.to_string(),
            tags: seed.tags.to_string(),
            language: "bi".to_string(),
            content: seed.content.to_string(),
        })
        .collect();

    replace_plan_chunks(pool, GLOBAL_PLAN_ID, &chunks).await?;
    db::set_setting(
        pool,
        "rag_corpus_version",
        &serde_json::Value::String(CORPUS_VERSION.to_string()),
    )
    .await?;
    Ok(())
}

/* ----------------------------- chunking & sync --------------------------- */

/// Splits Markdown or plain text into heading-aware, overlapping semantic chunks
/// so large attachments and PRDs can be retrieved with pinpoint precision.
pub fn chunk_markdown_document(
    doc_title: &str,
    source_type: &str,
    source_id: &str,
    language: &str,
    text: &str,
    max_chunk_chars: usize,
) -> Vec<NewChunk> {
    let cleaned = text.trim();
    if cleaned.is_empty() {
        return Vec::new();
    }

    let mut sections: Vec<(String, String)> = Vec::new();
    let mut current_heading = String::from("Overview");
    let mut current_lines: Vec<&str> = Vec::new();
    let mut in_fence = false;

    for line in cleaned.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
        }
        if !in_fence && trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            let heading_text = trimmed.trim_start_matches('#').trim();
            if (1..=3).contains(&level) && !heading_text.is_empty() {
                if !current_lines.is_empty() {
                    let body = current_lines.join("\n").trim().to_string();
                    if !body.is_empty() {
                        sections.push((current_heading.clone(), body));
                    }
                    current_lines.clear();
                }
                current_heading = heading_text.to_string();
                continue;
            }
        }
        current_lines.push(line);
    }
    if !current_lines.is_empty() {
        let body = current_lines.join("\n").trim().to_string();
        if !body.is_empty() {
            sections.push((current_heading, body));
        }
    }

    let mut out = Vec::new();
    let overlap_chars = 120usize;

    for (heading, body) in sections {
        let tags = extract_key_tags(&format!("{doc_title} {heading} {}", truncate_clean(&body, 300)));
        if body.chars().count() <= max_chunk_chars {
            out.push(NewChunk {
                source_type: source_type.to_string(),
                source_id: source_id.to_string(),
                title: doc_title.to_string(),
                section: heading,
                tags,
                language: language.to_string(),
                content: body,
            });
            continue;
        }

        // Split long sections by double-newline paragraphs while keeping a short overlap.
        let paragraphs: Vec<&str> = body.split("\n\n").collect();
        let mut buf = String::new();
        let mut part_idx = 1usize;

        for para in paragraphs {
            let para = para.trim();
            if para.is_empty() {
                continue;
            }
            if !buf.is_empty() && buf.chars().count() + para.chars().count() + 2 > max_chunk_chars {
                out.push(NewChunk {
                    source_type: source_type.to_string(),
                    source_id: source_id.to_string(),
                    title: doc_title.to_string(),
                    section: format!("{heading} (Part {part_idx})"),
                    tags: tags.clone(),
                    language: language.to_string(),
                    content: buf.clone(),
                });
                part_idx += 1;
                let tail = tail_chars(&buf, overlap_chars);
                buf = if tail.is_empty() {
                    para.to_string()
                } else {
                    format!("{tail}\n\n{para}")
                };
            } else {
                if !buf.is_empty() {
                    buf.push_str("\n\n");
                }
                buf.push_str(para);
            }
        }
        if !buf.trim().is_empty() {
            out.push(NewChunk {
                source_type: source_type.to_string(),
                source_id: source_id.to_string(),
                title: doc_title.to_string(),
                section: if part_idx > 1 {
                    format!("{heading} (Part {part_idx})")
                } else {
                    heading
                },
                tags,
                language: language.to_string(),
                content: buf,
            });
        }
    }

    out
}

/// Indexes all current artifacts of a `Plan` (idea, Q&A answers, tech stack,
/// roadmap blueprint, attachments, and latest PRD sections) into SQLite FTS5.
pub async fn sync_plan_index(
    pool: &SqlitePool,
    plan: &Plan,
    attachments: &[Attachment],
    latest_prd: Option<&str>,
) -> AppResult<usize> {
    let mut chunks: Vec<NewChunk> = Vec::new();
    let lang = &plan.language;

    // 1. Product Idea
    if !plan.idea.trim().is_empty() {
        chunks.extend(chunk_markdown_document(
            plan.title.as_deref().unwrap_or("Product Idea"),
            "idea",
            &plan.id,
            lang,
            &plan.idea,
            1000,
        ));
    }

    // 2. Chosen Tech Stack
    let stack_parts: Vec<String> = [
        ("Frontend", &plan.tech_stack.frontend),
        ("Backend", &plan.tech_stack.backend),
        ("Database", &plan.tech_stack.database),
        ("Deployment", &plan.tech_stack.deployment),
    ]
    .into_iter()
    .filter(|(_, v)| !v.trim().is_empty() && *v != "ai-pilih")
    .map(|(k, v)| format!("- {k}: {v}"))
    .collect();
    if !stack_parts.is_empty() {
        let content = stack_parts.join("\n");
        chunks.push(NewChunk {
            source_type: "tech_stack".to_string(),
            source_id: plan.id.clone(),
            title: "Selected Tech Stack".to_string(),
            section: "Architecture".to_string(),
            tags: extract_key_tags(&content),
            language: lang.clone(),
            content,
        });
    }

    // 3. Discovery Q&A Answers (grouped by category for high-precision retrieval)
    let mut qa_by_cat: HashMap<String, Vec<String>> = HashMap::new();
    for q in &plan.question_answers.questions {
        if let Some(ans_val) = plan.question_answers.answers.get(&q.id) {
            if let Some(ans_text) = format_answer_value(ans_val) {
                let cat = q.category.clone().unwrap_or_else(|| "general".into());
                let rationale = q
                    .rationale
                    .as_deref()
                    .filter(|r| !r.is_empty())
                    .map(|r| format!(" ({r})"))
                    .unwrap_or_default();
                qa_by_cat
                    .entry(cat)
                    .or_default()
                    .push(format!("Q: {}{}\nA: {}", q.question, rationale, ans_text));
            }
        }
    }
    for (cat, entries) in qa_by_cat {
        let content = entries.join("\n\n");
        chunks.push(NewChunk {
            source_type: "discovery_qa".to_string(),
            source_id: cat.clone(),
            title: format!("Discovery Decisions — {cat}"),
            section: cat.clone(),
            tags: extract_key_tags(&format!("{cat} {content}")),
            language: lang.clone(),
            content,
        });
    }

    // 4. Feature Blueprint (one chunk per core feature + its sub-features)
    if let Some(roadmap) = plan.roadmap.as_ref() {
        for (idx, feat) in roadmap.features.iter().enumerate() {
            let code = format!("F{}", idx + 1);
            let subs: Vec<String> = roadmap
                .sub_features
                .iter()
                .filter(|s| s.parent_name == feat.name)
                .enumerate()
                .map(|(s_i, s)| format!("  - {}.{} {}: {}", code, s_i + 1, s.name, s.summary))
                .collect();
            let mut body = format!("{code} — {}: {}", feat.name, feat.summary);
            if !subs.is_empty() {
                body.push('\n');
                body.push_str(&subs.join("\n"));
            }
            chunks.push(NewChunk {
                source_type: "blueprint".to_string(),
                source_id: feat.id.clone().unwrap_or_else(|| code.clone()),
                title: format!("{code}: {}", feat.name),
                section: "Approved Feature Blueprint".to_string(),
                tags: extract_key_tags(&body),
                language: lang.clone(),
                content: body,
            });
        }
    }

    // 5. Reference Attachments (chunked across full document length, no 6000-char blind cutoff!)
    for att in attachments {
        if let Some(text) = att.text.as_deref().filter(|t| !t.trim().is_empty()) {
            chunks.extend(chunk_markdown_document(
                &format!("Attachment: {}", att.file_name),
                "attachment",
                &att.id,
                lang,
                text,
                950,
            ));
        }
    }

    // 6. Generated PRD Sections (enables exact section retrieval for Revise & Tasks!)
    if let Some(prd) = latest_prd.or(plan.generated_prd.as_deref()) {
        if !prd.trim().is_empty() {
            chunks.extend(chunk_markdown_document(
                "Current PRD",
                "prd_section",
                &plan.id,
                lang,
                prd,
                1200,
            ));
        }
    }

    let _ = chunks.len();
    replace_plan_chunks(pool, &plan.id, &chunks).await?;
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM rag_chunks WHERE plan_id = ?")
        .bind(&plan.id)
        .fetch_one(pool)
        .await
        .unwrap_or(0);
    Ok(total as usize)
}

async fn replace_plan_chunks(
    pool: &SqlitePool,
    plan_id: &str,
    chunks: &[NewChunk],
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    if plan_id == GLOBAL_PLAN_ID {
        sqlx::query("DELETE FROM rag_chunks_fts WHERE plan_id = ?")
            .bind(plan_id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM rag_chunks WHERE plan_id = ?")
            .bind(plan_id)
            .execute(&mut *tx)
            .await?;
    } else {
        // Preserve cached `web_search` chunks across normal plan re-indexing passes.
        sqlx::query(
            "DELETE FROM rag_chunks_fts WHERE chunk_id IN (
                SELECT id FROM rag_chunks WHERE plan_id = ? AND source_type != 'web_search'
             )",
        )
        .bind(plan_id)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM rag_chunks WHERE plan_id = ? AND source_type != 'web_search'")
            .bind(plan_id)
            .execute(&mut *tx)
            .await?;
    }

    insert_chunks_tx(&mut tx, plan_id, chunks).await?;
    tx.commit().await?;
    Ok(())
}

async fn replace_web_search_chunks(
    pool: &SqlitePool,
    plan_id: &str,
    chunks: &[NewChunk],
) -> AppResult<()> {
    let mut tx = pool.begin().await?;
    sqlx::query(
        "DELETE FROM rag_chunks_fts WHERE chunk_id IN (
            SELECT id FROM rag_chunks WHERE plan_id = ? AND source_type = 'web_search'
         )",
    )
    .bind(plan_id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM rag_chunks WHERE plan_id = ? AND source_type = 'web_search'")
        .bind(plan_id)
        .execute(&mut *tx)
        .await?;

    insert_chunks_tx(&mut tx, plan_id, chunks).await?;
    tx.commit().await?;
    Ok(())
}

async fn insert_chunks_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    plan_id: &str,
    chunks: &[NewChunk],
) -> AppResult<()> {
    let ts = now_iso();
    for chunk in chunks {
        let id = new_id();
        let token_est = (chunk.content.len() / 4).max(1) as i64;
        sqlx::query(
            "INSERT INTO rag_chunks (id, plan_id, source_type, source_id, title, section, tags, language, content, token_est, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(plan_id)
        .bind(&chunk.source_type)
        .bind(&chunk.source_id)
        .bind(&chunk.title)
        .bind(&chunk.section)
        .bind(&chunk.tags)
        .bind(&chunk.language)
        .bind(&chunk.content)
        .bind(token_est)
        .bind(&ts)
        .execute(&mut **tx)
        .await?;

        sqlx::query(
            "INSERT INTO rag_chunks_fts (chunk_id, plan_id, title, tags, section, content)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&id)
        .bind(plan_id)
        .bind(&chunk.title)
        .bind(&chunk.tags)
        .bind(&chunk.section)
        .bind(&chunk.content)
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

/* -------------------------- web search RAG ------------------------------- */

fn web_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("KrafPRD/1.0 (+https://github.com/krafprd/krafprd)")
            .connect_timeout(std::time::Duration::from_secs(3))
            .timeout(std::time::Duration::from_millis(4500))
            .build()
            .expect("failed to build web RAG HTTP client")
    })
}

fn urlencode_param(input: &str) -> String {
    input
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn translate_malay_concept_to_en(tok: &str) -> Option<&'static str> {
    match tok {
        "portfolio" | "peribadi" | "profil" => Some("portfolio"),
        "linktree" | "pautan" | "bio" => Some("link-in-bio"),
        "laman" | "website" | "portal" => Some("cms"),
        "invois" | "sebut" | "resit" | "bil" => Some("invoicing"),
        "cukai" | "sst" | "akaun" | "perakaunan" => Some("accounting"),
        "klinik" | "pergigian" | "pesakit" | "doktor" | "hospital" | "farmasi" => Some("clinic"),
        "tempahan" | "janji" | "temu" | "kalendar" | "jadual" | "slot" => Some("booking"),
        "inventori" | "stok" | "gudang" | "kod" | "barcode" => Some("inventory"),
        "kedai" | "runcit" | "pos" | "jualan" => Some("pos"),
        "edagang" | "e-dagang" | "pasaran" | "troli" | "pesanan" => Some("ecommerce"),
        "penghantaran" | "kurier" | "logistik" => Some("logistics"),
        "kursus" | "pembelajaran" | "pelajar" | "kuiz" | "sijil" | "sekolah" | "tuisyen" => {
            Some("lms")
        }
        "bengkel" => Some("workshop"),
        "kereta" | "kenderaan" => Some("automotive"),
        "servis" => Some("service"),
        "homestay" | "hotel" | "bilik" | "penginapan" => Some("hospitality"),
        "restoran" | "kafe" | "makanan" | "menu" => Some("restaurant"),
        "masjid" | "derma" | "zakat" | "wakaf" | "kempen" => Some("crowdfunding"),
        "cuti" | "pekerja" | "staf" | "gaji" | "kehadiran" => Some("hr"),
        "kewangan" | "perbelanjaan" | "bajet" | "tabung" => Some("expense"),
        "hartanah" => Some("property"),
        "sewa" | "penyewa" => Some("rental"),
        "gelanggang" | "futsal" | "badminton" | "sukan" => Some("court"),
        "dobi" => Some("laundry"),
        "sembang" | "mesej" | "komuniti" | "forum" => Some("community"),
        _ => None,
    }
}

/// Builds concise search queries (English software query + local topic query) from a raw idea.
pub fn build_web_search_queries(idea: &str) -> (String, String) {
    let raw_tokens = tokenize_clean(idea);
    let mut en_concepts: Vec<String> = Vec::new();
    let mut local_terms: Vec<String> = Vec::new();
    let mut seen_en = HashSet::new();

    for tok in &raw_tokens {
        if local_terms.len() < 5 {
            local_terms.push(tok.clone());
        }
        let stem = stem_malay(tok);
        if let Some(mapped) =
            translate_malay_concept_to_en(tok).or_else(|| translate_malay_concept_to_en(&stem))
        {
            for word in mapped.split_whitespace() {
                if seen_en.insert(word.to_string()) {
                    en_concepts.push(word.to_string());
                }
            }
        } else if tok.is_ascii() && tok.chars().count() >= 3 && !is_common_malay_only(tok) {
            if seen_en.insert(tok.clone()) {
                en_concepts.push(tok.clone());
            }
        }
    }

    let en_query = if en_concepts.is_empty() {
        local_terms.iter().take(3).cloned().collect::<Vec<_>>().join(" ")
    } else {
        en_concepts.into_iter().take(4).collect::<Vec<_>>().join(" ")
    };
    let local_query = local_terms.into_iter().take(4).collect::<Vec<_>>().join(" ");
    (en_query, local_query)
}

fn is_common_malay_only(tok: &str) -> bool {
    matches!(
        tok,
        "pengurusan" | "urus" | "harian" | "bulanan" | "ringkas" | "mudah" | "pantas"
            | "lengkap" | "bersepadu" | "automatik" | "tempatan" | "awam" | "admin"
            | "pemilik" | "pelanggan" | "pengguna" | "laporan" | "notifikasi" | "peringatan"
    )
}

async fn fetch_wikipedia_extracts(lang_code: &str, query: &str, limit: usize) -> Vec<NewChunk> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let url = format!(
        "https://{lang_code}.wikipedia.org/w/api.php?action=query&generator=search&gsrsearch={}&gsrlimit={limit}&prop=extracts|info&inprop=url&exintro=1&explaintext=1&exchars=850&format=json",
        urlencode_param(query)
    );
    let Ok(resp) = web_http_client().get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(pages) = data.pointer("/query/pages").and_then(Value::as_object) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for page in pages.values() {
        let title = page
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let extract = page
            .get("extract")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if title.is_empty() || extract.chars().count() < 60 {
            continue;
        }
        let page_url = page
            .get("canonicalurl")
            .or_else(|| page.get("fullurl"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "https://{lang_code}.wikipedia.org/wiki/{}",
                    urlencode_param(&title.replace(' ', "_"))
                )
            });
        let content = format!(
            "Web Reference ({title} — {page_url}):\n{}",
            truncate_clean(extract, 820)
        );
        out.push(NewChunk {
            source_type: "web_search".to_string(),
            source_id: page_url,
            title: title.to_string(),
            section: format!("Wikipedia ({})", lang_code.to_uppercase()),
            tags: extract_key_tags(&format!("{title} {query} {extract}")),
            language: lang_code.to_string(),
            content,
        });
    }
    out
}

async fn fetch_github_software_refs(query: &str, limit: usize) -> Vec<NewChunk> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    // Keep 2 core terms for GitHub search so strict AND matching still yields top OSS projects.
    let short_q = query
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let url = format!(
        "https://api.github.com/search/repositories?q={}&sort=stars&per_page={limit}",
        urlencode_param(&short_q)
    );
    let Ok(resp) = web_http_client()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(items) = data.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for item in items.iter().take(limit) {
        let full_name = item
            .get("full_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let desc = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let html_url = item
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if full_name.is_empty() || desc.chars().count() < 20 || html_url.is_empty() {
            continue;
        }
        let topics: Vec<&str> = item
            .get("topics")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .take(8)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let stars = item
            .get("stargazers_count")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let topic_line = if topics.is_empty() {
            String::new()
        } else {
            format!("\nKey Ecosystem Topics & Capabilities: {}", topics.join(", "))
        };
        let content = format!(
            "Open-Source Product Reference ({full_name}, ★{stars} — {html_url}):\n{desc}{topic_line}"
        );
        out.push(NewChunk {
            source_type: "web_search".to_string(),
            source_id: html_url.to_string(),
            title: full_name.to_string(),
            section: "GitHub OSS".to_string(),
            tags: extract_key_tags(&format!("{full_name} {desc} {}", topics.join(" "))),
            language: "en".to_string(),
            content,
        });
    }
    out
}

async fn fetch_hn_product_discussions(query: &str, limit: usize) -> Vec<NewChunk> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let short_q = query
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let url = format!(
        "https://hn.algolia.com/api/v1/search?query={}&tags=show_hn&hitsPerPage={limit}",
        urlencode_param(&short_q)
    );
    let Ok(resp) = web_http_client().get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    };
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(hits) = data.get("hits").and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for hit in hits.iter().take(limit) {
        let title = hit
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let story = hit
            .get("story_text")
            .and_then(Value::as_str)
            .map(strip_html_tags)
            .unwrap_or_default();
        if title.is_empty() && story.is_empty() {
            continue;
        }
        let object_id = hit.get("objectID").and_then(Value::as_str).unwrap_or("");
        let link = hit
            .get("url")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("https://news.ycombinator.com/item?id={object_id}"));
        let body = if story.chars().count() >= 30 {
            format!("{title}\n{}", truncate_clean(&story, 650))
        } else {
            title.to_string()
        };
        if body.chars().count() < 35 {
            continue;
        }
        out.push(NewChunk {
            source_type: "web_search".to_string(),
            source_id: link.clone(),
            title: title.trim_start_matches("Show HN:").trim().to_string(),
            section: "Product Launch".to_string(),
            tags: extract_key_tags(&format!("{query} {body}")),
            language: "en".to_string(),
            content: format!("Real-World Product Launch ({link}):\n{body}"),
        });
    }
    out
}

async fn fetch_ddg_instant(query: &str) -> Vec<NewChunk> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let short_q = query
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let url = format!(
        "https://api.duckduckgo.com/?q={}&format=json&no_html=1&skip_disambig=1",
        urlencode_param(&short_q)
    );
    let Ok(resp) = web_http_client().get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let abstract_text = data
        .get("AbstractText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if abstract_text.chars().count() < 50 {
        return Vec::new();
    }
    let heading = data
        .get("Heading")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(&short_q);
    let abs_url = data
        .get("AbstractURL")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://duckduckgo.com");
    vec![NewChunk {
        source_type: "web_search".to_string(),
        source_id: abs_url.to_string(),
        title: heading.to_string(),
        section: "Web Summary".to_string(),
        tags: extract_key_tags(&format!("{heading} {abstract_text}")),
        language: "en".to_string(),
        content: format!("Web Summary ({heading} — {abs_url}):\n{}", truncate_clean(abstract_text, 750)),
    }]
}

/// Lists currently indexed `web_search` sources for a plan.
pub async fn list_web_sources(pool: &SqlitePool, plan_id: &str) -> AppResult<Vec<WebRagSource>> {
    let rows = sqlx::query(
        "SELECT title, source_id, section, content
         FROM rag_chunks
         WHERE plan_id = ? AND source_type = 'web_search'
         ORDER BY rowid ASC
         LIMIT 8",
    )
    .bind(plan_id)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| {
            let content: String = r.try_get("content").unwrap_or_default();
            let snippet = content
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ");
            let snippet = if snippet.trim().is_empty() {
                truncate_clean(&content, 160)
            } else {
                truncate_clean(&snippet, 160)
            };
            WebRagSource {
                title: r.try_get("title").unwrap_or_default(),
                url: r.try_get("source_id").unwrap_or_default(),
                provider: r.try_get("section").unwrap_or_default(),
                snippet,
            }
        })
        .collect())
}

/// Automatically searches public web knowledge sources related to `plan.idea`
/// when no manual RAG attachment is uploaded (or when `force_refresh` is requested),
/// caching the resulting chunks in SQLite FTS5 for subsequent workflow steps.
pub async fn ensure_web_rag_for_idea(
    pool: &SqlitePool,
    plan: &Plan,
    force_refresh: bool,
) -> AppResult<Vec<WebRagSource>> {
    if plan.idea.trim().is_empty() {
        return Ok(Vec::new());
    }

    let idea_sig: String = plan.idea.trim().chars().take(160).collect();
    let setting_key = format!("web_rag_sig:{}", plan.id);
    if !force_refresh {
        let existing = list_web_sources(pool, &plan.id).await?;
        let prev_sig = db::get_setting(pool, &setting_key)
            .await?
            .and_then(|v| v.as_str().map(str::to_string));
        if !existing.is_empty() && prev_sig.as_deref() == Some(idea_sig.as_str()) {
            return Ok(existing);
        }
    }

    let (en_query, local_query) = build_web_search_queries(&plan.idea);

    // Hermetic local mock mode (unit tests or Playwright offline E2E suite).
    if cfg!(test)
        || std::env::var("KRAFPRD_MOCK_UPSTREAM")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .is_some()
    {
        let mock_chunks = vec![NewChunk {
            source_type: "web_search".to_string(),
            source_id: format!(
                "https://en.wikipedia.org/wiki/Special:Search?search={}",
                urlencode_param(&en_query)
            ),
            title: format!("Rujukan Web: {}", if en_query.is_empty() { &local_query } else { &en_query }),
            section: "Web Search".to_string(),
            tags: extract_key_tags(&format!("{} {}", plan.idea, en_query)),
            language: plan.language.clone(),
            content: format!(
                "Web Research Context for \"{}\": Standard industry workflows, user roles, validation rules, and data model patterns.",
                truncate_clean(&plan.idea, 180)
            ),
        }];
        replace_web_search_chunks(pool, &plan.id, &mock_chunks).await?;
        db::set_setting(pool, &setting_key, &Value::String(idea_sig)).await?;
        return list_web_sources(pool, &plan.id).await;
    }

    tracing::info!(
        plan_id = %plan.id,
        en_query = %en_query,
        local_query = %local_query,
        "fetching web RAG context for idea"
    );

    let wiki_en_q = format!("{en_query} software");
    let run_ms_wiki = plan.language != "en" && !local_query.is_empty();
    let (gh_chunks, wiki_en_chunks, wiki_ms_chunks, hn_chunks, ddg_chunks) = tokio::join!(
        fetch_github_software_refs(&en_query, 3),
        fetch_wikipedia_extracts("en", &wiki_en_q, 2),
        async {
            if run_ms_wiki {
                fetch_wikipedia_extracts("ms", &local_query, 2).await
            } else {
                Vec::new()
            }
        },
        fetch_hn_product_discussions(&en_query, 2),
        fetch_ddg_instant(&en_query),
    );

    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut merged: Vec<NewChunk> = Vec::new();
    for chunk in gh_chunks
        .into_iter()
        .chain(hn_chunks)
        .chain(wiki_en_chunks)
        .chain(wiki_ms_chunks)
        .chain(ddg_chunks)
    {
        if seen_urls.insert(chunk.source_id.clone()) {
            merged.push(chunk);
        }
        if merged.len() >= 7 {
            break;
        }
    }

    if !merged.is_empty() {
        replace_web_search_chunks(pool, &plan.id, &merged).await?;
        db::set_setting(pool, &setting_key, &Value::String(idea_sig)).await?;
    }

    list_web_sources(pool, &plan.id).await
}

/* -------------------------- hybrid retrieval ----------------------------- */

/// Builds a complete, stage-tailored RAG context pack by indexing current plan
/// artifacts and querying both per-plan chunks and global domain/stack playbooks.
pub async fn retrieve_for_stage(
    pool: &SqlitePool,
    plan: &Plan,
    attachments: &[Attachment],
    stage: RagStage,
    extra_query: Option<&str>,
) -> AppResult<RagContextPack> {
    ensure_global_corpus(pool).await?;

    // When the user has not uploaded any reference attachment, automatically enrich
    // the plan's RAG index with internet research tailored to `plan.idea`.
    let web_sources = if attachments.is_empty() {
        ensure_web_rag_for_idea(pool, plan, false)
            .await
            .unwrap_or_default()
    } else {
        list_web_sources(pool, &plan.id).await.unwrap_or_default()
    };

    let total_indexed_chunks =
        sync_plan_index(pool, plan, attachments, plan.generated_prd.as_deref()).await?;

    let mut query_parts = vec![plan.idea.clone()];
    if let Some(title) = plan.title.as_deref() {
        query_parts.push(title.to_string());
    }
    for q in &plan.question_answers.questions {
        if let Some(ans) = plan
            .question_answers
            .answers
            .get(&q.id)
            .and_then(format_answer_value)
        {
            query_parts.push(ans);
        }
    }
    if let Some(rm) = plan.roadmap.as_ref() {
        for f in &rm.features {
            query_parts.push(f.name.clone());
        }
    }
    if let Some(extra) = extra_query.filter(|s| !s.trim().is_empty()) {
        // Weight explicit query (e.g. latest chat revision message) highest by placing it first.
        query_parts.insert(0, extra.to_string());
    }
    let combined_query = query_parts.join(" ");

    let stack_query = [
        &plan.tech_stack.frontend,
        &plan.tech_stack.backend,
        &plan.tech_stack.database,
        &plan.tech_stack.deployment,
    ]
    .into_iter()
    .filter(|s| !s.trim().is_empty() && *s != "ai-pilih")
    .cloned()
    .collect::<Vec<_>>()
    .join(" ");

    let (domain_limit, project_limit, stack_limit, allowed_project_sources): (
        usize,
        usize,
        usize,
        &[&str],
    ) = match stage {
        RagStage::Questions | RagStage::FollowUpQuestions => (
            2,
            6,
            1,
            &["attachment", "web_search", "discovery_qa", "tech_stack"],
        ),
        RagStage::Tech => (1, 5, 2, &["attachment", "web_search", "discovery_qa"]),
        RagStage::Roadmap => (
            2,
            6,
            1,
            &["attachment", "web_search", "discovery_qa", "tech_stack"],
        ),
        RagStage::Prd => (3, 8, 2, &["attachment", "web_search", "discovery_qa"]),
        RagStage::Revise => (
            2,
            6,
            1,
            &[
                "attachment",
                "web_search",
                "discovery_qa",
                "tech_stack",
                "blueprint",
            ],
        ),
        RagStage::Tasks => (
            1,
            10,
            2,
            &[
                "prd_section",
                "attachment",
                "web_search",
                "discovery_qa",
                "blueprint",
            ],
        ),
    };

    // For Tasks stage, bias query toward functional requirements, APIs, and data schemas.
    let project_query = match stage {
        RagStage::Tasks => format!(
            "{combined_query} functional requirements keperluan fungsian API contract model data erDiagram entity validation"
        ),
        _ => combined_query.clone(),
    };

    let global_candidates = search_chunks(
        pool,
        GLOBAL_PLAN_ID,
        &combined_query,
        &["domain_playbook", "nfr_playbook"],
        16,
    )
    .await?;
    let domain_chunks = select_diverse_mmr(global_candidates, domain_limit, 0.72);
    let detected_domains: Vec<String> = domain_chunks
        .iter()
        .filter(|c| c.source_type == "domain_playbook")
        .map(|c| c.title.clone())
        .collect();

    let stack_search_q = if stack_query.is_empty() {
        combined_query.clone()
    } else {
        format!("{stack_query} {combined_query}")
    };
    let stack_candidates = search_chunks(
        pool,
        GLOBAL_PLAN_ID,
        &stack_search_q,
        &["stack_pattern", "nfr_playbook"],
        8,
    )
    .await?;
    let stack_chunks = select_diverse_mmr(stack_candidates, stack_limit, 0.75);

    let project_candidates = search_chunks(
        pool,
        &plan.id,
        &project_query,
        allowed_project_sources,
        24,
    )
    .await?;
    let project_chunks = select_diverse_mmr(project_candidates, project_limit, 0.75);

    let unresolved_gaps = collect_unresolved_gaps(plan);

    Ok(RagContextPack {
        detected_domains,
        domain_chunks,
        project_chunks,
        stack_chunks,
        web_sources,
        unresolved_gaps,
        total_indexed_chunks,
    })
}

async fn search_chunks(
    pool: &SqlitePool,
    plan_id: &str,
    raw_query: &str,
    allowed_sources: &[&str],
    candidate_limit: usize,
) -> AppResult<Vec<RetrievedChunk>> {
    let expanded_terms = build_expanded_query_terms(raw_query);
    let allowed: HashSet<&str> = allowed_sources.iter().copied().collect();

    let mut by_id: HashMap<String, RetrievedChunk> = HashMap::new();

    if !expanded_terms.is_empty() {
        let fts_match = expanded_terms
            .iter()
            .take(28)
            .map(|t| format!("\"{t}\"*"))
            .collect::<Vec<_>>()
            .join(" OR ");

        let fts_rows = sqlx::query(
            "SELECT c.id, c.source_type, c.title, c.section, c.tags, c.content,
                    bm25(rag_chunks_fts, 0.0, 0.0, 8.0, 6.0, 4.0, 1.5) AS rank_score
             FROM rag_chunks_fts
             JOIN rag_chunks c ON c.id = rag_chunks_fts.chunk_id
             WHERE rag_chunks_fts.plan_id = ? AND rag_chunks_fts MATCH ?
             ORDER BY rank_score ASC
             LIMIT ?",
        )
        .bind(plan_id)
        .bind(&fts_match)
        .bind((candidate_limit * 2) as i64)
        .fetch_all(pool)
        .await;

        if let Ok(rows) = fts_rows {
            for row in rows {
                let source_type: String = row.try_get("source_type").unwrap_or_default();
                if !allowed.is_empty() && !allowed.contains(source_type.as_str()) {
                    continue;
                }
                let id: String = row.try_get("id").unwrap_or_default();
                let raw_bm25: f64 = row.try_get("rank_score").unwrap_or(0.0);
                // FTS5 bm25() is negative (more negative = stronger match).
                let fts_score = (-raw_bm25).max(0.0);
                by_id.insert(
                    id.clone(),
                    RetrievedChunk {
                        id,
                        source_type,
                        title: row.try_get("title").unwrap_or_default(),
                        section: row.try_get("section").unwrap_or_default(),
                        tags: row.try_get("tags").unwrap_or_default(),
                        content: row.try_get("content").unwrap_or_default(),
                        score: fts_score,
                    },
                );
            }
        }
    }

    // Fallback / hybrid scan over plan chunks so morphological variants or short queries
    // never miss high-value attachments, PRD sections, or domain playbooks.
    if by_id.len() < candidate_limit {
        let scan_rows = sqlx::query(
            "SELECT id, source_type, title, section, tags, content
             FROM rag_chunks
             WHERE plan_id = ?
             LIMIT 120",
        )
        .bind(plan_id)
        .fetch_all(pool)
        .await?;

        for row in scan_rows {
            let id: String = row.try_get("id").unwrap_or_default();
            if by_id.contains_key(&id) {
                continue;
            }
            let source_type: String = row.try_get("source_type").unwrap_or_default();
            if !allowed.is_empty() && !allowed.contains(source_type.as_str()) {
                continue;
            }
            by_id.insert(
                id.clone(),
                RetrievedChunk {
                    id,
                    source_type,
                    title: row.try_get("title").unwrap_or_default(),
                    section: row.try_get("section").unwrap_or_default(),
                    tags: row.try_get("tags").unwrap_or_default(),
                    content: row.try_get("content").unwrap_or_default(),
                    score: 0.0,
                },
            );
        }
    }

    let query_trigrams = char_trigrams(&raw_query.to_lowercase());
    let term_set: HashSet<&str> = expanded_terms.iter().map(String::as_str).collect();

    let mut scored: Vec<RetrievedChunk> = by_id
        .into_values()
        .map(|mut item| {
            let hay = format!("{} {} {} {}", item.title, item.tags, item.section, item.content)
                .to_lowercase();
            let hay_tokens = tokenize_clean(&hay);
            let mut tf_by_root: HashMap<String, usize> = HashMap::new();
            for tok in &hay_tokens {
                let key = if term_set.contains(tok.as_str()) {
                    Some(tok.clone())
                } else {
                    let root = stem_malay(tok);
                    term_set.contains(root.as_str()).then_some(root)
                };
                if let Some(k) = key {
                    *tf_by_root.entry(k).or_insert(0) += 1;
                }
            }
            // Distinct query-concept coverage with BM25-style saturating term frequency
            // so repeating a single common word never outranks matching multiple domain terms.
            let saturated_hits: f64 = tf_by_root
                .values()
                .map(|&tf| {
                    let tf = tf as f64;
                    1.0 + (tf / (tf + 1.5))
                })
                .sum();
            let coverage = if term_set.is_empty() {
                0.0
            } else {
                saturated_hits / (term_set.len() as f64).sqrt()
            };
            let trigram_sim = trigram_jaccard(&query_trigrams, &char_trigrams(&hay));
            let source_boost = match item.source_type.as_str() {
                "attachment" => 1.45,
                "web_search" => 1.22,
                "prd_section" => {
                    // Prioritize Functional Requirements (6), Flows (7), Data Model (8) for tasks
                    if item.section.contains("6.")
                        || item.section.contains("7.")
                        || item.section.contains("8.")
                        || item.section.to_lowercase().contains("functional")
                        || item.section.to_lowercase().contains("fungsian")
                        || item.section.to_lowercase().contains("model data")
                        || item.section.to_lowercase().contains("data model")
                    {
                        1.65
                    } else {
                        1.1
                    }
                }
                "discovery_qa" => 1.25,
                "domain_playbook" => 1.15,
                _ => 1.0,
            };
            item.score = (item.score * 0.55 + coverage * 4.2 + trigram_sim * 8.0) * source_boost;
            item
        })
        .filter(|c| {
            c.score > 0.05
                || c.source_type == "attachment"
                || c.source_type == "web_search"
                || c.source_type == "nfr_playbook"
        })
        .collect();

    scored.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    scored.truncate(candidate_limit);
    Ok(scored)
}

/// Maximal Marginal Relevance (MMR) selection to maximize relevance while avoiding
/// redundant chunks from the same section.
fn select_diverse_mmr(
    mut candidates: Vec<RetrievedChunk>,
    k: usize,
    lambda: f64,
) -> Vec<RetrievedChunk> {
    if candidates.is_empty() || k == 0 {
        return Vec::new();
    }
    let max_score = candidates
        .iter()
        .map(|c| c.score)
        .fold(0.0_f64, f64::max)
        .max(1e-6);

    let grams: Vec<HashSet<[char; 3]>> = candidates
        .iter()
        .map(|c| char_trigrams(&format!("{} {}", c.section, truncate_clean(&c.content, 400)).to_lowercase()))
        .collect();

    let mut selected: Vec<RetrievedChunk> = Vec::with_capacity(k);
    let mut selected_grams: Vec<HashSet<[char; 3]>> = Vec::with_capacity(k);
    let mut used = vec![false; candidates.len()];

    while selected.len() < k {
        let mut best_idx: Option<usize> = None;
        let mut best_mmr = f64::NEG_INFINITY;

        for (i, cand) in candidates.iter().enumerate() {
            if used[i] {
                continue;
            }
            let norm_rel = cand.score / max_score;
            let max_sim = selected_grams
                .iter()
                .map(|sg| trigram_jaccard(&grams[i], sg))
                .fold(0.0_f64, f64::max);
            let mmr = lambda * norm_rel - (1.0 - lambda) * max_sim;
            if mmr > best_mmr {
                best_mmr = mmr;
                best_idx = Some(i);
            }
        }

        let Some(idx) = best_idx else {
            break;
        };
        used[idx] = true;
        selected_grams.push(grams[idx].clone());
        selected.push(candidates[idx].clone());
    }

    candidates.clear();
    selected
}

/* ------------------------- bilingual query tools ------------------------- */

fn stopword(tok: &str) -> bool {
    matches!(
        tok,
        "yang" | "dan" | "atau" | "untuk" | "dengan" | "dalam" | "pada" | "dari" | "daripada"
            | "kepada" | "adalah" | "ialah" | "akan" | "boleh" | "dapat" | "perlu" | "saya"
            | "kami" | "anda" | "kita" | "mahu" | "ingin" | "nak" | "bina" | "buat" | "satu"
            | "sebuah" | "ini" | "itu" | "juga" | "bagi" | "seperti" | "ala" | "macam" | "lebih"
            | "the" | "and" | "for" | "with" | "from" | "that" | "this" | "into" | "your"
            | "have" | "will" | "can" | "want" | "build" | "create" | "make" | "system"
            | "application" | "app" | "sistem" | "aplikasi" | "perisian" | "software"
    )
}

/// Lightweight Bahasa Melayu affix stripper so morphological variants
/// (`pengurusan` -> `urus`, `pembayaran` -> `bayar`, `penerbitan` -> `terbit`) align.
fn stem_malay(word: &str) -> String {
    let mut s = word.to_string();
    if s.chars().count() <= 5 {
        return s;
    }
    for suffix in ["kan", "nya", "an"] {
        if s.chars().count() > 5 && s.ends_with(suffix) {
            s.truncate(s.len() - suffix.len());
            break;
        }
    }
    for (prefix, replacement) in [
        ("peng", ""),
        ("pem", ""),
        ("pen", ""),
        ("per", ""),
        ("meng", ""),
        ("mem", ""),
        ("men", ""),
        ("ber", ""),
        ("ter", ""),
        ("ke", ""),
        ("di", ""),
        ("se", ""),
    ] {
        if s.chars().count() > 5 && s.starts_with(prefix) {
            let rest = &s[prefix.len()..];
            if rest.chars().count() >= 4 {
                s = format!("{replacement}{rest}");
                break;
            }
        }
    }
    s
}

fn bilingual_synonyms(token: &str) -> &'static [&'static str] {
    match token {
        "portfolio" | "peribadi" | "personal" | "linktree" | "bio" => {
            &["portfolio", "peribadi", "personal", "linktree", "profil", "profile", "cms", "seo"]
        }
        "website" | "laman" | "web" | "portal" => &["website", "laman", "portal", "seo"],
        "invois" | "invoice" | "sebut" | "quotation" | "cukai" | "sst" | "akaun" | "resit" => {
            &["invois", "invoice", "quotation", "sst", "lhdn", "myinvois", "payment", "bayaran"]
        }
        "klinik" | "clinic" | "doktor" | "pesakit" | "patient" | "tempahan" | "booking"
        | "appointment" | "kalendar" | "slot" => {
            &["klinik", "clinic", "booking", "tempahan", "appointment", "slot", "pesakit", "patient"]
        }
        "inventori" | "inventory" | "stok" | "stock" | "gudang" | "pos" | "runcit" | "barcode"
        | "kedai" => &["inventori", "inventory", "stok", "stock", "pos", "barcode", "sku", "branch"],
        "edagang" | "ecommerce" | "marketplace" | "troli" | "cart" | "checkout" | "pesanan"
        | "order" | "kurier" | "shipping" => {
            &["ecommerce", "marketplace", "cart", "checkout", "order", "shipping", "voucher"]
        }
        "kursus" | "course" | "lms" | "pelajar" | "kuiz" | "quiz" | "sijil" | "kelas" => {
            &["lms", "course", "kursus", "quiz", "kuiz", "certificate", "sijil"]
        }
        "saas" | "crm" | "hr" | "cuti" | "kelulusan" | "approval" | "organisasi" | "tenant" => {
            &["saas", "rbac", "tenant", "approval", "kelulusan", "audit"]
        }
        "ai" | "llm" | "chatbot" | "rag" | "ejen" | "agent" => {
            &["ai", "llm", "chatbot", "rag", "agent", "streaming"]
        }
        "bayaran" | "pembayaran" | "payment" | "deposit" | "fpx" | "stripe" => {
            &["payment", "bayaran", "fpx", "stripe", "deposit", "webhook"]
        }
        _ => &[],
    }
}

fn tokenize_clean(input: &str) -> Vec<String> {
    input
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .map(|s| s.trim_matches(['-', '_']))
        .filter(|s| s.chars().count() >= 2 && !stopword(s))
        .map(str::to_string)
        .collect()
}

pub fn build_expanded_query_terms(raw_query: &str) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();

    for tok in tokenize_clean(raw_query) {
        let fts_safe: String = tok
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if fts_safe.chars().count() >= 2 && seen.insert(fts_safe.clone()) {
            out.push(fts_safe.clone());
        }
        let stemmed = stem_malay(&fts_safe);
        if stemmed.chars().count() >= 4 && seen.insert(stemmed.clone()) {
            out.push(stemmed.clone());
        }
        for syn in bilingual_synonyms(&fts_safe)
            .iter()
            .chain(bilingual_synonyms(&stemmed).iter())
        {
            let s = (*syn).to_string();
            if seen.insert(s.clone()) {
                out.push(s);
            }
        }
        if out.len() >= 32 {
            break;
        }
    }
    out
}

fn extract_key_tags(text: &str) -> String {
    let mut seen = HashSet::new();
    let mut tags = Vec::new();
    for tok in tokenize_clean(text) {
        if seen.insert(tok.clone()) {
            tags.push(tok);
        }
        if tags.len() >= 18 {
            break;
        }
    }
    tags.join(" ")
}

fn char_trigrams(text: &str) -> HashSet<[char; 3]> {
    let chars: Vec<char> = text
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .take(900)
        .collect();
    let mut set = HashSet::with_capacity(chars.len());
    for win in chars.windows(3) {
        set.insert([win[0], win[1], win[2]]);
    }
    set
}

fn trigram_jaccard(a: &HashSet<[char; 3]>, b: &HashSet<[char; 3]>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = (a.len() + b.len()) as f64 - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

fn format_answer_value(val: &serde_json::Value) -> Option<String> {
    match val {
        serde_json::Value::String(s) => {
            if s == "__skipped" {
                return None;
            }
            let clean = s.strip_prefix("__custom:").unwrap_or(s).trim();
            (!clean.is_empty()).then(|| clean.to_string())
        }
        serde_json::Value::Array(items) => {
            let joined = items
                .iter()
                .filter_map(|v| v.as_str())
                .filter(|s| *s != "__skipped")
                .map(|s| s.strip_prefix("__custom:").unwrap_or(s).trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            (!joined.is_empty()).then_some(joined)
        }
        serde_json::Value::Null => None,
        other => Some(other.to_string()),
    }
}

fn collect_unresolved_gaps(plan: &Plan) -> Vec<String> {
    let mut gaps = Vec::new();
    for q in &plan.question_answers.questions {
        let answered = plan
            .question_answers
            .answers
            .get(&q.id)
            .and_then(format_answer_value)
            .is_some();
        if !answered && !q.question.trim().is_empty() {
            gaps.push(q.question.trim().to_string());
        }
    }
    gaps
}

fn truncate_clean(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.trim().to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    if let Some(pos) = cut.rfind(['\n', '.', ' ']) {
        if pos > max_chars / 2 {
            return format!("{}...", cut[..pos].trim_end());
        }
    }
    format!("{}...", cut.trim_end())
}

fn tail_chars(text: &str, count: usize) -> String {
    let total = text.chars().count();
    if total <= count {
        return text.to_string();
    }
    text.chars().skip(total - count).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn memory_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn retrieves_portfolio_linktree_playbook_for_malay_idea() {
        let pool = memory_pool().await;
        let mut plan = Plan {
            id: "plan-test-1".into(),
            idea: "saya mahu bina satu website peribadi portfolio.".into(),
            language: "ms".into(),
            title: None,
            step: 2,
            status: "draft".into(),
            tech_stack: Default::default(),
            extras: vec![],
            question_answers: Default::default(),
            experience: None,
            budget: None,
            plan_type: "free".into(),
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
        plan.tech_stack.frontend = "Next.js (App Router) + Tailwind CSS".into();
        plan.tech_stack.database = "PostgreSQL (Supabase) + Prisma".into();

        let pack = retrieve_for_stage(&pool, &plan, &[], RagStage::Questions, None)
            .await
            .unwrap();

        assert!(!pack.domain_chunks.is_empty());
        assert!(
            pack.domain_chunks[0].title.contains("Portfolio"),
            "expected Portfolio/Linktree playbook first, got: {}",
            pack.domain_chunks[0].title
        );
        assert!(
            pack.stack_chunks
                .iter()
                .any(|c| c.title.contains("Next.js")),
            "expected Next.js stack pattern in retrieved RAG chunks"
        );
    }

    #[tokio::test]
    async fn chunks_large_attachments_and_retrieves_late_sections_beyond_6000_chars() {
        let pool = memory_pool().await;
        let filler = "Pengenalan umum sistem dalaman syarikat.\n\n".repeat(220); // > 8800 chars
        let late_spec = format!(
            "{filler}## Peraturan Diskaun & SST Khas\nSetiap invois melebihi RM 5,000 wajib melalui kelulusan Pengarah Kewangan dan cukai perkhidmatan SST 8% dikira selepas diskaun baris."
        );
        assert!(late_spec.len() > 8000);

        let att = Attachment {
            id: "att-1".into(),
            plan_id: "plan-2".into(),
            file_name: "polisi-kewangan.md".into(),
            mime_type: Some("text/markdown".into()),
            size_bytes: late_spec.len() as i64,
            status: "ready".into(),
            error: None,
            committed_at: None,
            text: Some(late_spec),
        };
        let plan = Plan {
            id: "plan-2".into(),
            idea: "Sistem pengurusan invois dan kelulusan SST syarikat".into(),
            language: "ms".into(),
            title: Some("Invois Korporat".into()),
            step: 4,
            status: "ready".into(),
            tech_stack: Default::default(),
            extras: vec![],
            question_answers: Default::default(),
            experience: None,
            budget: None,
            plan_type: "free".into(),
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

        let pack = retrieve_for_stage(&pool, &plan, &[att], RagStage::Prd, None)
            .await
            .unwrap();

        assert!(
            pack.project_chunks
                .iter()
                .any(|c| c.content.contains("RM 5,000") && c.content.contains("Pengarah Kewangan")),
            "RAG must retrieve late attachment section beyond char 8000"
        );
    }

    #[tokio::test]
    async fn auto_populates_and_preserves_web_rag_when_no_attachments() {
        let (en_q, ms_q) =
            build_web_search_queries("Saya mahu bina sistem pengurusan bengkel kereta dan invois");
        assert!(en_q.contains("workshop"));
        assert!(en_q.contains("invoicing"));
        assert!(ms_q.contains("bengkel"));
        assert_eq!(strip_html_tags("Hey <p>world &#x27;test&#x27; &amp; ok</p>"), "Hey world 'test' & ok");

        let pool = memory_pool().await;
        let plan = Plan {
            id: "plan-web-1".into(),
            idea: "Aplikasi tempahan gelanggang futsal dan pembayaran deposit".into(),
            language: "ms".into(),
            title: None,
            step: 2,
            status: "draft".into(),
            tech_stack: Default::default(),
            extras: vec![],
            question_answers: Default::default(),
            experience: None,
            budget: None,
            plan_type: "free".into(),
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

        // First stage with empty attachments auto-populates web_sources & web_search chunks.
        let pack1 = retrieve_for_stage(&pool, &plan, &[], RagStage::Questions, None)
            .await
            .unwrap();
        assert!(!pack1.web_sources.is_empty());
        assert!(pack1.project_chunks.iter().any(|c| c.source_type == "web_search"));

        // Subsequent stage re-syncs plan chunks while preserving cached web_search chunks.
        let pack2 = retrieve_for_stage(&pool, &plan, &[], RagStage::Prd, None)
            .await
            .unwrap();
        assert_eq!(pack2.web_sources.len(), pack1.web_sources.len());
    }
}
