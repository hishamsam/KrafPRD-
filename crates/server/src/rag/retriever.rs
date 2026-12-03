use std::collections::{HashMap, HashSet};

use sqlx::SqlitePool;

use crate::db;
use crate::error::AppResult;
use crate::model::{Attachment, Plan};
use crate::util::format_answer_value;

use super::indexing::sync_plan_index;
use super::nlp::{
    build_expanded_query_terms, char_trigrams, stem_malay, tokenize_clean, trigram_jaccard,
    truncate_clean,
};
use super::playbooks::ensure_global_corpus;
use super::web::{ensure_web_rag_for_idea, list_web_sources};
use super::{GLOBAL_PLAN_ID, RagContextPack, RagStage, RetrievedChunk};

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
        &plan.tech_stack.auth,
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

        if let Ok(rows) =
            db::search_rag_chunks_fts(pool, plan_id, &fts_match, (candidate_limit * 2) as i64).await
        {
            for row in rows {
                if !allowed.is_empty() && !allowed.contains(row.source_type.as_str()) {
                    continue;
                }
                // FTS5 bm25() is negative (more negative = stronger match).
                let fts_score = (-row.rank_score).max(0.0);
                by_id.insert(
                    row.id.clone(),
                    RetrievedChunk {
                        id: row.id,
                        source_type: row.source_type,
                        title: row.title,
                        section: row.section,
                        tags: row.tags,
                        content: row.content,
                        score: fts_score,
                    },
                );
            }
        }
    }

    // Fallback / hybrid scan over plan chunks so morphological variants or short queries
    // never miss high-value attachments, PRD sections, or domain playbooks.
    if by_id.len() < candidate_limit {
        let scan_rows = db::scan_rag_chunks(pool, plan_id, 120).await?;

        for row in scan_rows {
            if by_id.contains_key(&row.id) {
                continue;
            }
            if !allowed.is_empty() && !allowed.contains(row.source_type.as_str()) {
                continue;
            }
            by_id.insert(
                row.id.clone(),
                RetrievedChunk {
                    id: row.id,
                    source_type: row.source_type,
                    title: row.title,
                    section: row.section,
                    tags: row.tags,
                    content: row.content,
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
    candidates: Vec<RetrievedChunk>,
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

    selected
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
