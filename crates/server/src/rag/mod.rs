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

mod indexing;
mod nlp;
mod playbooks;
mod retriever;
mod web;

#[allow(unused_imports)]
pub use indexing::{chunk_markdown_document, sync_plan_index};
#[allow(unused_imports)]
pub use nlp::build_expanded_query_terms;
pub use playbooks::ensure_global_corpus;
pub use retriever::retrieve_for_stage;
#[allow(unused_imports)]
pub use web::{build_web_search_queries, ensure_web_rag_for_idea, list_web_sources};

use nlp::truncate_clean;

pub const GLOBAL_PLAN_ID: &str = "__global__";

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Attachment, Plan};
    use sqlx::sqlite::SqlitePoolOptions;
    use sqlx::SqlitePool;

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
            user_id: None,
            guest_id: None,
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
            user_id: None,
            guest_id: None,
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
        assert_eq!(
            web::strip_html_tags("Hey <p>world &#x27;test&#x27; &amp; ok</p>"),
            "Hey world 'test' & ok"
        );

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
            user_id: None,
            guest_id: None,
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
