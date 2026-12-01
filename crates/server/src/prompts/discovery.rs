use crate::llm::Msg;
use crate::model::Plan;
use crate::rag::RagContextPack;

use super::format::{is_en, msg, qa_block, tech_line};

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

