use std::collections::HashMap;

use sqlx::SqlitePool;

use crate::db;
use crate::error::AppResult;
use crate::model::{Attachment, Plan};
use crate::util::format_answer_value;

use super::nlp::{extract_key_tags, tail_chars, truncate_clean};
use super::NewChunk;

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
        ("Auth", &plan.tech_stack.auth),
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

    db::replace_plan_chunks(pool, &plan.id, true, &chunks).await?;
    let total = db::count_rag_chunks(pool, &plan.id).await.unwrap_or(0);
    Ok(total as usize)
}
