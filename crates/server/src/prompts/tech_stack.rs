use crate::llm::Msg;
use crate::model::Plan;
use crate::rag::RagContextPack;

use super::format::{is_en, msg, qa_block};

const TECH_SYSTEM_EN: &str = r###"You are a Pragmatic Software Architect.
Based on the product idea, discovery answers, and reference notes, recommend the most cohesive, production-ready modern tech stack.
Respond ONLY with valid JSON:
{"frontend":"...","backend":"...","database":"...","auth":"...","deployment":"...","rationale":"3-5 concrete sentences explaining why each layer fits the product's workflows, data consistency/query patterns, authentication/security needs, and operational simplicity."}
Rules:
- Use clear canonical technology names (e.g. "Next.js", "TanStack Start", "React (Vite)", "SvelteKit", "Flutter", "Node.js (Fastify)", "Hono (TypeScript / Edge)", "Python (FastAPI)", "Go (Chi / Fiber)", "Rust (Axum)", "Laravel Rust (laravel-rust)", "PHP (Laravel)", "Supabase (BaaS)", "PostgreSQL", "Neon (Serverless Postgres)", "SQLite", "Better Auth", "Clerk", "Supabase Auth", "Auth.js (NextAuth)", "Vercel", "Railway", "Laravel Cloud", "Docker / VPS").
- If a layer is not applicable (e.g. pure CLI tool with no frontend or no auth), put "None (CLI)" or "None".
- Output language for rationale MUST be English."###;

const TECH_SYSTEM_MS: &str = r###"Anda ialah Arkitek Perisian yang pragmatik.
Berdasarkan idea produk, jawapan penemuan, dan nota rujukan, cadangkan timbunan teknologi moden yang paling kohesif dan sedia untuk produksi.
Balas HANYA JSON yang sah:
{"frontend":"...","backend":"...","database":"...","auth":"...","deployment":"...","rationale":"3-5 ayat padat dan teknikal menerangkan sebab setiap lapisan sesuai dengan aliran kerja, keperluan konsistensi data/laporan, pengesahan/keselamatan, serta kemudahan operasi."}
Peraturan:
- Guna nama teknologi yang jelas dan standard (contoh: "Next.js", "TanStack Start", "React (Vite)", "SvelteKit", "Flutter", "Node.js (Fastify)", "Hono (TypeScript / Edge)", "Python (FastAPI)", "Go (Chi / Fiber)", "Rust (Axum)", "Laravel Rust (laravel-rust)", "PHP (Laravel)", "Supabase (BaaS)", "PostgreSQL", "Neon (Serverless Postgres)", "SQLite", "Better Auth", "Clerk", "Supabase Auth", "Auth.js (NextAuth)", "Vercel", "Railway", "Laravel Cloud", "Docker / VPS").
- Jika sesuatu lapisan tidak diperlukan (contoh: alat CLI tanpa antaramuka web atau tanpa pengesahan), nyatakan "Tiada (CLI)" atau "Tiada".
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

