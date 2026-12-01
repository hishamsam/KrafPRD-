use crate::llm::Msg;
use crate::model::{Plan, Roadmap};
use crate::rag::RagContextPack;

use super::format::{is_en, msg, roadmap_text, tech_line};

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
