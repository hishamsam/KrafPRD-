use sqlx::SqlitePool;

use crate::db;
use crate::error::AppResult;

use super::{GLOBAL_PLAN_ID, NewChunk};

const CORPUS_VERSION: &str = "rag_corpus_v1";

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
        let count = db::count_rag_chunks(pool, GLOBAL_PLAN_ID)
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

    db::replace_plan_chunks(pool, GLOBAL_PLAN_ID, false, &chunks).await?;
    db::set_setting(
        pool,
        "rag_corpus_version",
        &serde_json::Value::String(CORPUS_VERSION.to_string()),
    )
    .await?;
    Ok(())
}
