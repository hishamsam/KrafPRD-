//! Shared task helpers and prompt builders used by both the PRD Studio and Tasks Workspace.

use leptos::prelude::*;

use crate::i18n::strings;
use crate::types::*;
use crate::utils::Lang;

pub fn current_origin() -> String {
    web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_else(|| "http://localhost:8787".to_string())
}

pub fn set_task_status_optimistic(
    tasks: RwSignal<Vec<GeneratedTask>>,
    task: &GeneratedTask,
    next: &'static str,
    error: RwSignal<Option<String>>,
) {
    if task.status == next {
        return;
    }
    let id = task.id.clone();
    let prev = task.status.clone();
    error.set(None);
    tasks.update(|list| {
        if let Some(item) = list.iter_mut().find(|entry| entry.id == id) {
            item.status = next.to_string();
        }
    });
    leptos::task::spawn_local(async move {
        match crate::api::update_task_status(&id, next).await {
            Ok(updated) => {
                tasks.update(|list| {
                    if let Some(item) = list.iter_mut().find(|entry| entry.id == updated.id) {
                        *item = updated;
                    }
                });
            }
            Err(message) => {
                tasks.update(|list| {
                    if let Some(item) = list.iter_mut().find(|entry| entry.id == id) {
                        item.status = prev;
                    }
                });
                error.set(Some(message));
            }
        }
    });
}

pub fn toggle_task(
    tasks: RwSignal<Vec<GeneratedTask>>,
    task: &GeneratedTask,
    error: RwSignal<Option<String>>,
) {
    let next = if task.status == "done" { "todo" } else { "done" };
    set_task_status_optimistic(tasks, task, next, error);
}

pub fn split_task_scope(raw: &str) -> (Option<String>, String) {
    let trimmed = raw.trim();
    if let Some(after_open) = trimmed.strip_prefix('[') {
        if let Some(end) = after_open.find(']') {
            let sub = after_open[..end].trim();
            let rest = after_open[end + 1..].trim();
            let sub_opt = (!sub.is_empty()).then(|| sub.to_string());
            return (sub_opt, rest.to_string());
        }
    }
    (None, trimmed.to_string())
}

fn find_feature_code_client(text: &str) -> Option<usize> {
    for raw in text.split(|c: char| !c.is_ascii_alphanumeric()) {
        let rest = raw.strip_prefix('F').or_else(|| raw.strip_prefix('f'));
        if let Some(digits) = rest {
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                if let Some(idx) = digits.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) {
                    return Some(idx);
                }
            }
        }
    }
    None
}

/// Resolves a task's top-level `(feature_key, feature_name)`, falling back across
/// roadmap sub-features and `F<n>` references for tasks saved without `feature_id`.
pub fn resolve_task_feature(payload: &PlanPayload, task: &GeneratedTask) -> Option<(String, String)> {
    let top_generated: Vec<&GeneratedFeature> = payload
        .features
        .iter()
        .filter(|f| f.parent_id.is_none())
        .collect();

    if let Some(fid) = task.feature_id.as_deref() {
        if let Some(feat) = top_generated.iter().find(|f| f.id == fid) {
            return Some((feat.id.clone(), feat.name.clone()));
        }
    }

    let roadmap = payload.plan.roadmap.as_ref()?;
    let by_name = |name: &str| -> Option<(String, String)> {
        let lower = name.trim().to_lowercase();
        if let Some(gf) = top_generated
            .iter()
            .find(|f| f.name.trim().to_lowercase() == lower)
        {
            return Some((gf.id.clone(), gf.name.clone()));
        }
        roadmap
            .features
            .iter()
            .enumerate()
            .find(|(_, f)| f.name.trim().to_lowercase() == lower)
            .map(|(i, f)| (format!("__rm_{i}"), f.name.clone()))
    };

    if let Some(desc) = task.description.as_deref() {
        let (sub_tag, _) = split_task_scope(desc);
        if let Some(sub_name) = sub_tag {
            let sub_lower = sub_name.to_lowercase();
            if let Some(sub) = roadmap.sub_features.iter().find(|s| {
                let sn = s.name.trim().to_lowercase();
                sn == sub_lower || sn.contains(&sub_lower) || sub_lower.contains(&sn)
            }) {
                if let Some(found) = by_name(&sub.parent_name) {
                    return Some(found);
                }
            }
        }
        if let Some(idx) = find_feature_code_client(desc) {
            if let Some(rm_feat) = roadmap.features.get(idx) {
                return by_name(&rm_feat.name)
                    .or_else(|| Some((format!("__rm_{idx}"), rm_feat.name.clone())));
            }
        }
    }

    None
}

pub fn group_tasks(
    payload: &PlanPayload,
    tasks: &[GeneratedTask],
    lang: Lang,
) -> Vec<(String, Vec<GeneratedTask>)> {
    let features = payload
        .plan
        .roadmap
        .as_ref()
        .map(|roadmap| roadmap.features.clone())
        .unwrap_or_default();

    let mut buckets: std::collections::HashMap<String, Vec<GeneratedTask>> =
        std::collections::HashMap::new();
    let mut leftovers: Vec<GeneratedTask> = Vec::new();

    for task in tasks {
        if let Some((_, feat_name)) = resolve_task_feature(payload, task) {
            buckets
                .entry(feat_name.trim().to_lowercase())
                .or_default()
                .push(task.clone());
        } else {
            leftovers.push(task.clone());
        }
    }

    let mut grouped: Vec<(String, Vec<GeneratedTask>)> = Vec::new();
    for feature in &features {
        if let Some(items) = buckets.remove(&feature.name.trim().to_lowercase()) {
            if !items.is_empty() {
                grouped.push((feature.name.clone(), items));
            }
        }
    }
    for (_, items) in buckets {
        if let Some(first) = items.first() {
            if let Some((_, feat_name)) = resolve_task_feature(payload, first) {
                grouped.push((feat_name, items));
            }
        }
    }
    if !leftovers.is_empty() {
        grouped.push((strings(lang).prd_tasks_other.to_string(), leftovers));
    }
    grouped
}

pub fn tasks_to_markdown(tasks: &[GeneratedTask], heading: &str) -> String {
    let mut out = format!("# {heading}\n\n");
    for task in tasks {
        let mark = if task.status == "done" { "x" } else { " " };
        out.push_str(&format!("- [{mark}] {}\n", task.title));
        if let Some(description) = task.description.as_deref().filter(|value| !value.is_empty()) {
            out.push_str(&format!("  - {description}\n"));
        }
    }
    out
}

pub fn build_task_prompt(
    task: &GeneratedTask,
    feature_name: Option<&str>,
    payload: &PlanPayload,
    lang: Lang,
) -> String {
    let origin = current_origin();
    let title = payload.plan.display_title();
    let en = lang == Lang::En;
    let mut lines = vec![
        if en {
            format!("# Implement Task: {}", task.title)
        } else {
            format!("# Laksanakan Tugas: {}", task.title)
        },
        format!("{}: {}", if en { "Project" } else { "Projek" }, title),
    ];
    if let Some(name) = feature_name {
        lines.push(format!("{}: {}", if en { "Feature" } else { "Ciri" }, name));
    }
    lines.push(format!(
        "{}: `curl -fsSL {origin}/api/plan/{}/agent-handoff?context7=1`",
        if en {
            "Full PRD & Handoff"
        } else {
            "Rujukan PRD Penuh"
        },
        payload.plan.id
    ));
    if let Some(desc) = task.description.as_deref().filter(|d| !d.trim().is_empty()) {
        lines.push(String::new());
        lines.push(
            if en {
                "### Technical Scope"
            } else {
                "### Skop Teknikal"
            }
            .into(),
        );
        lines.push(desc.to_string());
    }
    lines.push(String::new());
    lines.push("use context7".into());
    lines.push(format!(
        "- {}: `curl -s -X PATCH {origin}/api/plan/tasks/{}/status -H \"Content-Type: application/json\" -d '{{\"status\":\"in_progress\"}}'`",
        if en { "Start" } else { "Mula" },
        task.id
    ));
    lines.push(format!(
        "- {}: `curl -s -X PATCH {origin}/api/plan/tasks/{}/status -H \"Content-Type: application/json\" -d '{{\"status\":\"done\"}}'`",
        if en { "Complete" } else { "Selesai" },
        task.id
    ));
    lines.join("\n")
}

pub fn build_batch_prompt(tasks: &[GeneratedTask], payload: &PlanPayload, lang: Lang) -> String {
    let origin = current_origin();
    let title = payload.plan.display_title();
    let en = lang == Lang::En;
    let mut lines = vec![
        if en {
            format!("# KrafPRD Task Backlog — {title}")
        } else {
            format!("# Senarai Tugas KrafPRD — {title}")
        },
        format!(
            "{}: `curl -fsSL {origin}/api/plan/{}/agent-handoff?context7=1`",
            if en {
                "Full handoff"
            } else {
                "Handoff penuh"
            },
            payload.plan.id
        ),
        "use context7".to_string(),
        String::new(),
    ];
    for (idx, task) in tasks.iter().enumerate() {
        lines.push(format!("{}. [{}] **{}**", idx + 1, task.status, task.title));
        if let Some(desc) = task.description.as_deref().filter(|d| !d.trim().is_empty()) {
            lines.push(format!("   - {desc}"));
        }
    }
    lines.join("\n")
}

/// Appended to the free copy so the buyer-facing value stays visible without
/// hiding what the paid handoff adds.
pub fn free_copies_note(lang: Lang) -> String {
    if lang == Lang::En {
        "> Task titles and details from KrafPRD. The agent-ready prompt, Context7 setup\n> and PRD reference are included in the paid handoff.\n".to_string()
    } else {
        "> Tajuk dan butiran tugas daripada KrafPRD. Prompt sedia ejen, persediaan Context7\n> dan rujukan PRD disertakan dalam handoff berbayar.\n".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_task_scope_extracts_bracket_tag() {
        assert_eq!(
            split_task_scope("[Auth] Implement login"),
            (Some("Auth".to_string()), "Implement login".to_string())
        );
        assert_eq!(
            split_task_scope("Plain description"),
            (None, "Plain description".to_string())
        );
        assert_eq!(
            split_task_scope("[] Empty tag"),
            (None, "Empty tag".to_string())
        );
    }

    #[test]
    fn tasks_to_markdown_formats_checked_and_unchecked() {
        let tasks = vec![
            GeneratedTask {
                id: "t1".into(),
                plan_id: "p1".into(),
                feature_id: None,
                title: "Setup DB".into(),
                description: Some("SQLite schema".into()),
                status: "done".into(),
            },
            GeneratedTask {
                id: "t2".into(),
                plan_id: "p1".into(),
                feature_id: None,
                title: "Build API".into(),
                description: None,
                status: "todo".into(),
            },
        ];
        let md = tasks_to_markdown(&tasks, "Tasks");
        assert_eq!(
            md,
            "# Tasks\n\n- [x] Setup DB\n  - SQLite schema\n- [ ] Build API\n"
        );
    }
}
