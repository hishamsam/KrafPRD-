//! Bilingual (Bahasa Melayu Malaysia & English) prompt builders for the full
//! SpecKraf workflow. Prompts are kept byte-for-byte compatible with the
//! original implementation so generated artifacts stay consistent.

mod blueprint;
mod discovery;
mod format;
mod prd;
mod revision;
mod tasks;
mod tech_stack;

pub use blueprint::{roadmap_prompt, roadmap_subfeatures_backfill_prompt};
pub use discovery::{followup_questions_prompt, questions_prompt};
pub use prd::{prd_prompt, prd_prompt_phase1, prd_prompt_phase2};
pub use revision::{revise_prompt, revise_prompt_from_chat};
pub use tasks::tasks_prompt_for;
pub use tech_stack::recommend_tech_prompt;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Feature, Plan, QuestionAnswers, Roadmap, TechStack};
    use crate::rag::RagContextPack;

    fn plan_with(features: &[&str], subs: &[(&str, &str)]) -> Plan {
        let mut plan = Plan {
            id: "p".into(),
            idea: "idea".into(),
            language: "ms".into(),
            title: Some("T".into()),
            step: 1,
            status: "draft".into(),
            tech_stack: TechStack::default(),
            extras: Vec::new(),
            question_answers: QuestionAnswers::default(),
            experience: None,
            budget: None,
            plan_type: "app".into(),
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
        plan.roadmap = Some(Roadmap {
            title: "T".into(),
            features: features
                .iter()
                .map(|name| Feature {
                    id: None,
                    name: name.to_string(),
                    summary: "s".into(),
                })
                .collect(),
            sub_features: subs
                .iter()
                .map(|(parent, name)| crate::model::SubFeature {
                    id: None,
                    name: name.to_string(),
                    summary: "s".into(),
                    parent_name: parent.to_string(),
                })
                .collect(),
        });
        plan
    }

    #[test]
    fn scoped_task_prompt_carries_only_the_requested_feature() {
        let plan = plan_with(&["Tempahan", "Rekod"], &[("Tempahan", "Kalendar"), ("Rekod", "Profil")]);
        let rag = RagContextPack::default();
        let scoped = tasks_prompt_for(&plan, &rag, Some("Rekod"));
        let user = &scoped[1].content;
        assert!(user.contains("Rekod"));
        assert!(user.contains("Profil"));
        assert!(!user.contains("Tempahan"));
        // An unknown feature name must not produce an empty prompt.
        let fallback = tasks_prompt_for(&plan, &rag, Some("Tiada"));
        assert!(fallback[1].content.contains("Tempahan"));
        assert!(fallback[1].content.contains("Rekod"));
    }
}
