use crate::llm::Msg;
use crate::model::{ChatMessage, Plan};
use crate::rag::RagContextPack;

use super::format::{is_en, msg, roadmap_text};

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

