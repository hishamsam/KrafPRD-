use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use crate::components::*;
use crate::i18n::{fill, strings};
use crate::icons::Icon;
use crate::pages::prd::{
    group_tasks, resolve_task_feature, set_task_status_optimistic, split_task_scope,
    tasks_to_markdown, toggle_task,
};
use crate::store::use_store;
use crate::types::*;
use crate::utils::*;

const COLUMNS: [(&str, &str, &str); 3] = [
    ("todo", "Senarai Tugas", "List Task"),
    ("in_progress", "Sedang Berjalan", "On Progress"),
    ("done", "Selesai", "Done"),
];

#[component]
pub fn TasksWorkspace() -> impl IntoView {
    let store = use_store();
    let params = use_params_map();
    let lang = store.lang;

    let plan_id = RwSignal::new(String::new());
    let payload = RwSignal::new(PlanPayload::default());
    let tasks = RwSignal::new(Vec::<GeneratedTask>::new());
    let loading = RwSignal::new(true);
    let generating = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let view = RwSignal::new("board".to_string());
    let selected_feature = RwSignal::new("__all__".to_string());
    let dragging_id = RwSignal::new(Option::<String>::None);
    let drag_col = RwSignal::new(Option::<&'static str>::None);

    let live_stream = StoredValue::new_local(Option::<web_sys::EventSource>::None);
    let active_stream = StoredValue::new_local(Option::<web_sys::EventSource>::None);
    on_cleanup(move || {
        live_stream.update_value(|slot| {
            if let Some(source) = slot.take() {
                source.close();
            }
        });
        active_stream.update_value(|slot| {
            if let Some(source) = slot.take() {
                source.close();
            }
        });
    });

    Effect::new(move |_| {
        let Some(id) = params.read().get("id").filter(|value| !value.is_empty()) else {
            return;
        };
        if plan_id.get_untracked() == id {
            return;
        }
        plan_id.set(id.clone());
        loading.set(true);
        let id_stream = id.clone();
        leptos::task::spawn_local(async move {
            match crate::api::get_plan(&id).await {
                Ok(loaded) => {
                    tasks.set(loaded.tasks.clone());
                    payload.set(loaded);
                }
                Err(message) => error.set(Some(message)),
            }
            loading.set(false);
        });
        if let Ok(source) = crate::api::subscribe_generation(
            &id_stream,
            move |job| {
                if job.status == "running" {
                    generating.set(true);
                } else if job.status == "done" || job.status == "error" {
                    generating.set(false);
                    if let Some(message) = job.error {
                        error.set(Some(message));
                    }
                }
            },
            move |incoming| tasks.set(incoming),
        ) {
            live_stream.update_value(|slot| {
                if let Some(prev) = slot.replace(source) {
                    prev.close();
                }
            });
        }
    });

    let move_task = Callback::new(move |(task_id, status): (String, &'static str)| {
        let Some(existing) = tasks.get_untracked().into_iter().find(|t| t.id == task_id) else {
            return;
        };
        set_task_status_optimistic(tasks, &existing, status, error);
    });

    let generate = Callback::new({
        move |_: ()| {
            if generating.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let id = plan_id.get_untracked();
            let byom = store.byom.get_untracked();
            generating.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::start_generation(&id, &byom).await {
                    Ok(()) => {
                        let tasks_signal = tasks;
                        let finished = generating;
                        let id_done = id.clone();
                        if let Ok(source) = crate::api::subscribe_generation(
                            &id,
                            move |job| {
                                if job.status == "done" || job.status == "error" {
                                    finished.set(false);
                                    if let Some(message) = job.error {
                                        error.set(Some(message));
                                    }
                                    if job.status == "done" {
                                        let id = id_done.clone();
                                        leptos::task::spawn_local(async move {
                                            if let Ok(fresh) = crate::api::list_tasks(&id).await {
                                                if !fresh.is_empty() {
                                                    tasks_signal.set(fresh);
                                                }
                                            }
                                        });
                                    }
                                    active_stream.update_value(|slot| {
                                        if let Some(source) = slot.take() {
                                            source.close();
                                        }
                                    });
                                }
                            },
                            move |incoming| tasks_signal.set(incoming),
                        ) {
                            active_stream.update_value(|slot| {
                                if let Some(prev) = slot.replace(source) {
                                    prev.close();
                                }
                            });
                        }
                    }
                    Err(message) => {
                        error.set(Some(message));
                        generating.set(false);
                    }
                }
            });
        }
    });

    let plan_title = Memo::new(move |_| payload.get().plan.display_title());
    let back_href = Memo::new(move |_| format!("/plans/{}?step=5", plan_id.get()));

    let filtered_tasks = Memo::new(move |_| {
        let all = tasks.get();
        let current_payload = payload.get();
        let selected = selected_feature.get();
        if selected == "__all__" {
            all
        } else if selected == "__general__" {
            all.into_iter()
                .filter(|t| resolve_task_feature(&current_payload, t).is_none())
                .collect()
        } else {
            all.into_iter()
                .filter(|t| {
                    resolve_task_feature(&current_payload, t)
                        .map(|(k, _)| k == selected)
                        .unwrap_or(false)
                })
                .collect()
        }
    });

    let board = move || {
            let all = filtered_tasks.get();
            let current_payload = payload.get();
            COLUMNS
                .into_iter()
                .map(|(status, ms, en)| {
                    let items: Vec<GeneratedTask> = all
                        .iter()
                        .filter(|task| task.status == status)
                        .cloned()
                        .collect();
                    let count = items.len();
                    let payload_col = current_payload.clone();
                    view! {
                        <div
                            class=move || if drag_col.get() == Some(status) { "board-column drag-over" } else { "board-column" }
                            on:dragover=move |ev: web_sys::DragEvent| {
                                ev.prevent_default();
                                if drag_col.get_untracked() != Some(status) {
                                    drag_col.set(Some(status));
                                }
                            }
                            on:dragleave=move |_| {
                                if drag_col.get_untracked() == Some(status) {
                                    drag_col.set(None);
                                }
                            }
                            on:drop=move |ev: web_sys::DragEvent| {
                                ev.prevent_default();
                                drag_col.set(None);
                                if let Some(tid) = dragging_id.get_untracked() {
                                    dragging_id.set(None);
                                    move_task.run((tid, status));
                                }
                            }
                        >
                            <div class="board-column-head">
                                <span>{move || lang.get().pick(ms, en)}</span>
                                <span class="badge subtle">{count}</span>
                            </div>
                            <div class="board-column-body">
                                {items.into_iter().map(|task| {
                                    let id_drag = task.id.clone();
                                    let id_prev = task.id.clone();
                                    let id_next = task.id.clone();
                                    let id_done = task.id.clone();
                                    let task_status = task.status.clone();
                                    let feat_label = resolve_task_feature(&payload_col, &task).map(|(_, n)| n);
                                    let task_for_prompt = task.clone();
                                    let feat_for_prompt = feat_label.clone();
                                    let payload_for_prompt = payload_col.clone();
                                    let (sub_tag, clean_desc) = task
                                        .description
                                        .as_deref()
                                        .map(split_task_scope)
                                        .unwrap_or((None, String::new()));
                                    let expanded = RwSignal::new(false);
                                    let is_long = clean_desc.chars().count() > 210;
                                    view! {
                                        <div
                                            class="task-card"
                                            draggable="true"
                                            on:dragstart=move |_| dragging_id.set(Some(id_drag.clone()))
                                            on:dragend=move |_| {
                                                dragging_id.set(None);
                                                drag_col.set(None);
                                            }
                                        >
                                            <div class="task-card-head">
                                                <div class="task-badges">
                                                    <span class="badge subtle">
                                                        {move || feat_label.clone().unwrap_or_else(|| strings(lang.get()).tasks_general.to_string())}
                                                    </span>
                                                    {sub_tag.map(|sub| view! {
                                                        <span class="badge subtle">{sub}</span>
                                                    })}
                                                </div>
                                            </div>
                                            <strong>{task.title.clone()}</strong>
                                            {(!clean_desc.is_empty()).then(|| view! {
                                                <div class="task-desc-wrap">
                                                    <p class=move || if is_long && !expanded.get() { "muted small task-desc clamped" } else { "muted small task-desc" }>
                                                        {clean_desc}
                                                    </p>
                                                    {is_long.then(|| view! {
                                                        <button
                                                            type="button"
                                                            class="link subtle small"
                                                            on:click=move |_| expanded.update(|v| *v = !*v)
                                                        >
                                                            {move || if expanded.get() {
                                                                strings(lang.get()).tasks_show_less
                                                            } else {
                                                                strings(lang.get()).tasks_show_more
                                                            }}
                                                        </button>
                                                    })}
                                                </div>
                                            })}
                                            <div class="task-card-actions">
                                                <button
                                                    class=if task_status == "todo" { "btn ghost xs active" } else { "btn ghost xs" }
                                                    on:click=move |_| move_task.run((id_prev.clone(), "todo"))
                                                >
                                                    {move || strings(lang.get()).tasks_move_todo}
                                                </button>
                                                <button
                                                    class=if task_status == "in_progress" { "btn ghost xs active" } else { "btn ghost xs" }
                                                    on:click=move |_| move_task.run((id_next.clone(), "in_progress"))
                                                >
                                                    {move || strings(lang.get()).tasks_move_progress}
                                                </button>
                                                <button
                                                    class=if task_status == "done" { "btn ghost xs active" } else { "btn ghost xs" }
                                                    on:click=move |_| move_task.run((id_done.clone(), "done"))
                                                >
                                                    <Icon name="check" size=12/>
                                                    {move || strings(lang.get()).tasks_move_done}
                                                </button>
                                                <button
                                                    class="btn ghost xs"
                                                    on:click=move |_| {
                                                        let prompt = build_task_prompt(
                                                            &task_for_prompt,
                                                            feat_for_prompt.as_deref(),
                                                            &payload_for_prompt,
                                                            lang.get_untracked(),
                                                        );
                                                        copy_to_clipboard(&prompt);
                                                        store.notify(strings(lang.get_untracked()).common_copied);
                                                    }
                                                >
                                                    <Icon name="copy" size=12/>
                                                    {move || strings(lang.get()).tasks_copy_prompt}
                                                </button>
                                            </div>
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                    }
                })
                .collect_view()
    };

    let list = {
        move || {
            let grouped = group_tasks(&payload.get(), &filtered_tasks.get(), lang.get());
            grouped
                .into_iter()
                .map(|(heading, items)| {
                    view! {
                        <div class="task-group">
                            <h4>{heading}</h4>
                            <ul class="task-list wide">
                                {items.into_iter().map(|task| {
                                    let done = task.status == "done";
                                    let class = if done { "task-item done" } else { "task-item" };
                                    let task_for_click = task.clone();
                                    let status = task.status.clone();
                                    view! {
                                        <li class=class>
                                            <button class="task-check" on:click=move |_| {
                                                toggle_task(tasks, &task_for_click, error);
                                            }>
                                                {done.then(|| view! { <Icon name="check" size=12/> })}
                                            </button>
                                            <div class="task-body">
                                                <strong>{task.title.clone()}</strong>
                                                {task.description.clone().map(|description| view! {
                                                    <p class="muted small">{description}</p>
                                                })}
                                                <span class="badge subtle">{status}</span>
                                            </div>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        </div>
                    }
                })
                .collect_view()
        }
    };

    let feature_filters = move || {
        let all = tasks.get();
        if all.is_empty() {
            return ().into_any();
        }
        let current_payload = payload.get();
        let mut counts_by_key: std::collections::HashMap<String, (String, usize)> =
            std::collections::HashMap::new();
        let mut ordered_keys: Vec<String> = Vec::new();
        let mut general_count = 0usize;

        for task in &all {
            if let Some((key, name)) = resolve_task_feature(&current_payload, task) {
                if !counts_by_key.contains_key(&key) {
                    ordered_keys.push(key.clone());
                }
                counts_by_key
                    .entry(key)
                    .and_modify(|(_, c)| *c += 1)
                    .or_insert((name, 1));
            } else {
                general_count += 1;
            }
        }
        let total = all.len();
        view! {
            <div class="filter-pills">
                <button
                    class=move || if selected_feature.get() == "__all__" { "filter-pill active" } else { "filter-pill" }
                    on:click=move |_| selected_feature.set("__all__".into())
                >
                    {move || format!("{} ({})", strings(lang.get()).tasks_all_features, total)}
                </button>
                {ordered_keys.into_iter().filter_map(|key| {
                    let (name, count) = counts_by_key.remove(&key)?;
                    let fid = key.clone();
                    let fid_class = key;
                    Some(view! {
                        <button
                            class=move || if selected_feature.get() == fid_class { "filter-pill active" } else { "filter-pill" }
                            on:click=move |_| selected_feature.set(fid.clone())
                        >
                            {format!("{name} ({count})")}
                        </button>
                    })
                }).collect_view()}
                {(general_count > 0).then(|| view! {
                    <button
                        class=move || if selected_feature.get() == "__general__" { "filter-pill active" } else { "filter-pill" }
                        on:click=move |_| selected_feature.set("__general__".into())
                    >
                        {move || format!("{} ({})", strings(lang.get()).tasks_general, general_count)}
                    </button>
                })}
            </div>
        }
        .into_any()
    };

    let progress = move || {
        let all = tasks.get();
        let done = all.iter().filter(|task| task.status == "done").count();
        fill(
            &strings(lang.get()).prd_tasks_progress,
            &[("done", &done.to_string()), ("total", &all.len().to_string())],
        )
    };

    view! {
        <div class="tasks-page">
            <TopBar
                plan_id=Signal::derive(move || Some(plan_id.get()).filter(|id| !id.is_empty()))
                step=Signal::derive(|| 6usize)
                max_step=Signal::derive(|| 6usize)
            />

            <div class="tasks-page-head">
                <div>
                    <a class="link" href=move || back_href.get()>
                        <Icon name="arrow-left"/>{move || strings(lang.get()).tasks_back}
                    </a>
                    <h1>{move || plan_title.get()}</h1>
                </div>
                <div class="toolbar-right">
                    <div class="seg">
                        <button
                            class=move || if view.get() == "board" { "active" } else { "" }
                            on:click=move |_| view.set("board".into())
                        >
                            <Icon name="board"/>{move || strings(lang.get()).tasks_view_board}
                        </button>
                        <button
                            class=move || if view.get() == "list" { "active" } else { "" }
                            on:click=move |_| view.set("list".into())
                        >
                            <Icon name="list"/>{move || strings(lang.get()).tasks_view_list}
                        </button>
                    </div>
                    <Show when=move || !tasks.get().is_empty()>
                        <button class="btn ghost sm" on:click=move |_| {
                            let prompt = build_batch_prompt(
                                &tasks.get_untracked(),
                                &payload.get_untracked(),
                                lang.get_untracked(),
                            );
                            copy_to_clipboard(&prompt);
                            store.notify(strings(lang.get_untracked()).prd_tasks_copied);
                        }>
                            <Icon name="copy"/>{move || strings(lang.get()).tasks_copy_all}
                        </button>
                        <button class="btn ghost sm" on:click=move |_| {
                            let cmd = build_connected_cli(&plan_id.get_untracked());
                            copy_to_clipboard(&cmd);
                            store.notify(strings(lang.get_untracked()).common_copied);
                        }>
                            <Icon name="external"/>{move || strings(lang.get()).tasks_copy_connected}
                        </button>
                    </Show>
                    <button class="btn ghost sm" on:click=move |_| generate.run(()) disabled=move || generating.get()>
                        {move || if generating.get() {
                            view! { <span class="spinner sm"></span> }.into_any()
                        } else {
                            view! { <Icon name="refresh"/> }.into_any()
                        }}
                        {move || if generating.get() {
                            strings(lang.get()).prd_generating_tasks
                        } else {
                            strings(lang.get()).tasks_regenerate
                        }}
                    </button>
                </div>
            </div>

            {move || error.get().map(|message| view! {
                <p class="alert error"><Icon name="alert"/>" "{message}</p>
            })}

            <Show when=move || loading.get()>
                <div class="center-pad"><Spinner label=strings(lang.get()).common_loading.to_string()/></div>
            </Show>

            <Show when=move || generating.get() && tasks.get().is_empty()>
                <div class="center-pad"><Spinner label=strings(lang.get()).tasks_generating.to_string()/></div>
            </Show>

            <Show when=move || !loading.get() && !generating.get() && tasks.get().is_empty()>
                <div class="center-pad">
                    <Icon name="tasks" size=32/>
                    <h2>{move || strings(lang.get()).tasks_empty_title}</h2>
                    <p class="muted">{move || strings(lang.get()).tasks_empty_subtitle}</p>
                    <button class="btn primary" on:click=move |_| generate.run(())>
                        <Icon name="sparkles"/>{move || strings(lang.get()).tasks_generate_now}
                    </button>
                </div>
            </Show>

            <Show when=move || !loading.get() && generating.get() && !tasks.get().is_empty()>
                <div class="tasks-tab wide-tab" style="padding-bottom:0">
                    <div class="streaming-banner" style="margin-bottom:0">
                        <span class="spinner sm"></span>
                        {move || strings(lang.get()).tasks_generating}
                    </div>
                </div>
            </Show>

            <Show when=move || !loading.get() && !tasks.get().is_empty()>
                {move || {
                    let all = tasks.get();
                    let total = all.len();
                    let todo_cnt = all.iter().filter(|t| t.status == "todo").count();
                    let prog_cnt = all.iter().filter(|t| t.status == "in_progress").count();
                    let done_cnt = all.iter().filter(|t| t.status == "done").count();
                    let pct = if total == 0 { 0 } else { (done_cnt * 100) / total };
                    view! {
                        <div class="task-progress-strip tasks-page-strip">
                            <div class="task-progress-meta">
                                <strong>{progress}</strong>
                                <span class="muted small">
                                    {format!(
                                        "{pct}% · {todo_cnt} {} · {prog_cnt} {} · {done_cnt} {} · {}",
                                        strings(lang.get()).tasks_status_todo,
                                        strings(lang.get()).tasks_status_progress,
                                        strings(lang.get()).tasks_status_done,
                                        strings(lang.get()).tasks_drag_hint,
                                    )}
                                </span>
                            </div>
                            <div class="progress-track">
                                <div class="progress-fill" style=format!("width:{pct}%")></div>
                            </div>
                        </div>
                    }
                }}
                {feature_filters}
                {move || if view.get() == "board" {
                    view! { <div class="board">{board()}</div> }.into_any()
                } else {
                    view! { <div class="tasks-tab wide-tab">{list()}</div> }.into_any()
                }}
            </Show>

            <div class="tasks-foot">
                <button class="btn ghost sm" on:click=move |_| {
                    let markdown = tasks_to_markdown(
                        &tasks.get_untracked(),
                        &strings(store.lang.get_untracked()).prd_tasks_title,
                    );
                    download_text("speckraf-tasks.md", &markdown, "text/markdown");
                }>
                    <Icon name="download"/>{move || strings(lang.get()).tasks_download}
                </button>
                <span class="muted small">{progress}</span>
            </div>
        </div>
    }
}

fn current_origin() -> String {
    web_sys::window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_else(|| "http://localhost:8787".to_string())
}

fn build_connected_cli(plan_id: &str) -> String {
    let origin = current_origin();
    format!(
        "curl -fsSL {origin}/api/plan/{plan_id}/agent-handoff?context7=1"
    )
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
        if en { "Full PRD & Handoff" } else { "Rujukan PRD Penuh" },
        payload.plan.id
    ));
    if let Some(desc) = task.description.as_deref().filter(|d| !d.trim().is_empty()) {
        lines.push(String::new());
        lines.push(if en { "### Technical Scope" } else { "### Skop Teknikal" }.into());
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

fn build_batch_prompt(tasks: &[GeneratedTask], payload: &PlanPayload, lang: Lang) -> String {
    let origin = current_origin();
    let title = payload.plan.display_title();
    let label = if lang == Lang::En {
        "Full Handoff"
    } else {
        "Rujukan Penuh"
    };
    let mut lines = vec![
        format!("# SpecKraf Task Backlog — {title}"),
        format!(
            "{label}: `curl -fsSL {origin}/api/plan/{}/agent-handoff?context7=1`",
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
