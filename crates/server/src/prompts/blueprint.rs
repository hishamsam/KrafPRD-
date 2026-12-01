use crate::llm::Msg;
use crate::model::{Feature, Plan};
use crate::rag::RagContextPack;

use super::format::{is_en, msg, qa_block, tech_line};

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

