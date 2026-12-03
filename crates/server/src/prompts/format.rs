use crate::llm::Msg;
use crate::model::{QuestionAnswers, Roadmap, TechStack};
use crate::util::format_answer_value;

pub(super) fn is_en(language: &str) -> bool {
    language == "en"
}

pub(super) fn tech_line(tech_stack: &TechStack, language: &str) -> String {
    let entries = [
        ("frontend", &tech_stack.frontend),
        ("backend", &tech_stack.backend),
        ("database", &tech_stack.database),
        ("auth", &tech_stack.auth),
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


pub(super) fn qa_block(qa: &QuestionAnswers, language: &str) -> String {
    let rows = qa
        .questions
        .iter()
        .filter_map(|q| {
            let answer = qa.answers.get(&q.id)?;
            let formatted = format_answer_value(answer)?;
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


pub(super) fn roadmap_text(roadmap: &Option<Roadmap>) -> String {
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


pub(super) fn msg(role: &str, content: impl Into<String>) -> Msg {
    Msg {
        role: role.to_string(),
        content: content.into(),
    }
}
