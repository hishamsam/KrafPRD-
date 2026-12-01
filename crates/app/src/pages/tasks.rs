use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use crate::components::*;
use crate::i18n::{fill, strings, KANBAN_COLUMNS};
use crate::icons::Icon;
use krafprd_markdown::render_inline;
use crate::store::use_store;
use crate::task_helpers::{
    build_batch_prompt, build_task_prompt, current_origin, free_copies_note, group_tasks,
    resolve_task_feature, set_task_status_optimistic, split_task_scope, tasks_to_markdown,
    toggle_task,
};
use crate::types::*;
use crate::utils::*;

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
    let paid = RwSignal::new(crate::api::Entitlements::default());
    let purchasing = RwSignal::new(false);
    let progress = RwSignal::new(Option::<GenerateJob>::None);
    let skill_context7 = RwSignal::new(true);
    let skill_security = RwSignal::new(true);
    let skill_playwright = RwSignal::new(true);
    let skill_impeccable = RwSignal::new(true);
    let skill_quality = RwSignal::new(true);
    let handoff_panel_open = RwSignal::new(true);
    let handoff_preview_text = RwSignal::new(Option::<String>::None);
    let handoff_fetching = RwSignal::new(false);

    // Percentage for the inline generation progress. The server reports finished
    // features only, so the roadmap's feature count is the total.
    let gen_pct = Signal::derive(move || {
        if !generating.get() {
            return 0;
        }
        let total = progress
            .get()
            .map(|j| j.total_features)
            .filter(|total| *total > 0)
            .unwrap_or_else(|| {
                payload
                    .get()
                    .plan
                    .roadmap
                    .as_ref()
                    .map(|r| r.features.len() as i64)
                    .unwrap_or(0)
            });
        if total <= 0 {
            return 0;
        }
        let done = progress.get().map(|j| j.done_features).unwrap_or(0);
        (((done * 100) / total).clamp(0, 95)) as u32
    });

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
        let id_paid = id.clone();
        leptos::task::spawn_local(async move {
            let result = crate::api::get_plan(&id).await;
            if let Ok(entitlements) = crate::api::get_entitlements(&id_paid).await {
                paid.set(entitlements);
            }
            match result {
                Ok(loaded) => {
                    let web = is_web_stack(&loaded.plan);
                    skill_playwright.set(web);
                    skill_impeccable.set(web);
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
                progress.set(Some(job.clone()));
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
            let byom = store.effective_byom();
            generating.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::start_generation(&id, &byom).await {
                    Ok(()) => {
                        let tasks_signal = tasks;
                        let finished = generating;
                        let id_done = id.clone();
                        match crate::api::subscribe_generation(
                            &id,
                            move |job| {
                                if job.status == "done" || job.status == "error" || job.status == "idle" {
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
                            Ok(source) => {
                                active_stream.update_value(|slot| {
                                    if let Some(prev) = slot.replace(source) {
                                        prev.close();
                                    }
                                });
                            }
                            Err(message) => {
                                error.set(Some(message));
                                generating.set(false);
                            }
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
            let full_list = tasks.get();
            let order_by_id: std::collections::HashMap<String, usize> = full_list
                .iter()
                .enumerate()
                .map(|(idx, t)| (t.id.clone(), idx + 1))
                .collect();
            let current_payload = payload.get();
            let feat_code_by_name: std::collections::HashMap<String, String> = current_payload
                .plan
                .roadmap
                .as_ref()
                .map(|rm| {
                    rm.features
                        .iter()
                        .enumerate()
                        .map(|(i, f)| (f.name.trim().to_lowercase(), format!("F{}", i + 1)))
                        .collect()
                })
                .unwrap_or_default();

            KANBAN_COLUMNS
                .into_iter()
                .map(|col| {
                    let status = col.status;
                    let ms = col.ms;
                    let en = col.en;
                    let items: Vec<GeneratedTask> = all
                        .iter()
                        .filter(|task| task.status == status)
                        .cloned()
                        .collect();
                    let count = items.len();
                    let payload_col = current_payload.clone();
                    let order_map_col = order_by_id.clone();
                    let code_map_col = feat_code_by_name.clone();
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
                                <span class="board-col-title">
                                    <span class=format!("col-dot col-{status}") aria-hidden="true"></span>
                                    <span>{move || lang.get().pick(ms, en)}</span>
                                </span>
                                <span class="badge subtle">{count}</span>
                            </div>
                            <div class="board-column-body">
                                {(count == 0).then(|| view! {
                                    <div class="board-empty">
                                        <span>
                                            {move || match status {
                                                "in_progress" => strings(lang.get()).tasks_empty_progress,
                                                "done" => strings(lang.get()).tasks_empty_done,
                                                _ => strings(lang.get()).tasks_empty_todo,
                                            }}
                                        </span>
                                    </div>
                                })}
                                {items.into_iter().map(|task| {
                                    let id_drag = task.id.clone();
                                    let id_prev = task.id.clone();
                                    let id_next = task.id.clone();
                                    let id_done = task.id.clone();
                                    let seq_num = order_map_col.get(&task.id).copied().unwrap_or(0);
                                    let task_status = task.status.clone();
                                    let feat_label = resolve_task_feature(&payload_col, &task).map(|(_, n)| n);
                                    let feat_code = feat_label
                                        .as_ref()
                                        .and_then(|n| code_map_col.get(&n.trim().to_lowercase()).cloned());
                                    let task_for_prompt = task.clone();
                                    let feat_for_prompt = feat_label.clone();
                                    let payload_for_prompt = payload_col.clone();
                                    let (sub_tag, clean_desc) = task
                                        .description
                                        .as_deref()
                                        .map(split_task_scope)
                                        .unwrap_or((None, String::new()));
                                    let expanded = RwSignal::new(false);
                                    let is_long = clean_desc.chars().count() > 175;
                                    let rendered_desc = render_inline(&clean_desc);
                                    let scope_label = sub_tag.clone().or_else(|| feat_label.clone());
                                    let full_crumb = match (&feat_label, &sub_tag) {
                                        (Some(f), Some(s)) => format!("{f} · {s}"),
                                        (Some(f), None) => f.clone(),
                                        (None, Some(s)) => s.clone(),
                                        (None, None) => String::new(),
                                    };
                                    view! {
                                        <div
                                            class=format!("task-card status-{task_status}")
                                            draggable="true"
                                            on:dragstart=move |_| dragging_id.set(Some(id_drag.clone()))
                                            on:dragend=move |_| {
                                                dragging_id.set(None);
                                                drag_col.set(None);
                                            }
                                        >
                                            <div class="task-card-head">
                                                <div class="task-meta-crumb" title=full_crumb>
                                                    {feat_code.map(|code| view! {
                                                        <span class="task-fcode">{code}</span>
                                                    })}
                                                    <span class="task-scope-text">
                                                        {move || scope_label.clone().unwrap_or_else(|| strings(lang.get()).tasks_general.to_string())}
                                                    </span>
                                                </div>
                                                {(seq_num > 0).then(|| view! {
                                                    <span class="task-seq">{format!("#{seq_num:02}")}</span>
                                                })}
                                            </div>
                                            <strong class="task-card-title">{task.title.clone()}</strong>
                                            {(!clean_desc.is_empty()).then(|| view! {
                                                <div class="task-desc-wrap">
                                                    <p
                                                        class=move || if is_long && !expanded.get() { "muted small task-desc clamped" } else { "muted small task-desc" }
                                                        inner_html=rendered_desc.clone()
                                                    ></p>
                                                    {is_long.then(|| view! {
                                                        <button
                                                            type="button"
                                                            class="link subtle small task-expand-btn"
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
                                            <div class="task-card-foot">
                                                <div class="task-status-group" role="group">
                                                    <button
                                                        type="button"
                                                        class=if task_status == "todo" { "task-status-btn active" } else { "task-status-btn" }
                                                        on:click=move |_| move_task.run((id_prev.clone(), "todo"))
                                                    >
                                                        {move || strings(lang.get()).tasks_move_todo}
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class=if task_status == "in_progress" { "task-status-btn active" } else { "task-status-btn" }
                                                        on:click=move |_| move_task.run((id_next.clone(), "in_progress"))
                                                    >
                                                        {move || strings(lang.get()).tasks_move_progress}
                                                    </button>
                                                    <button
                                                        type="button"
                                                        class=if task_status == "done" { "task-status-btn active done" } else { "task-status-btn" }
                                                        on:click=move |_| move_task.run((id_done.clone(), "done"))
                                                    >
                                                        {move || strings(lang.get()).tasks_move_done}
                                                    </button>
                                                </div>
                                                <button
                                                    type="button"
                                                    class="btn ghost xs task-copy-btn"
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
            let cur_payload = payload.get();
            let grouped = group_tasks(&cur_payload, &filtered_tasks.get(), lang.get());
            grouped
                .into_iter()
                .map(|(heading, items)| {
                    let group_count = items.len();
                    let payload_group = cur_payload.clone();
                    view! {
                        <div class="task-group">
                            <div class="task-group-head">
                                <h4>{heading.clone()}</h4>
                                <span class="badge subtle">{group_count}</span>
                            </div>
                            <ul class="task-list wide">
                                {items.into_iter().map(|task| {
                                    let done = task.status == "done";
                                    let class = if done { "task-item done" } else { "task-item" };
                                    let task_for_click = task.clone();
                                    let task_todo = task.clone();
                                    let task_prog = task.clone();
                                    let task_done = task.clone();
                                    let task_prompt = task.clone();
                                    let payload_prompt = payload_group.clone();
                                    let feat_for_prompt = heading.clone();
                                    let status = task.status.clone();
                                    let (sub_tag, clean_desc) = task
                                        .description
                                        .as_deref()
                                        .map(split_task_scope)
                                        .unwrap_or((None, String::new()));
                                    view! {
                                        <li class=class>
                                            <button class="task-check" on:click=move |_| {
                                                toggle_task(tasks, &task_for_click, error);
                                            }>
                                                {done.then(|| view! { <Icon name="check" size=12/> })}
                                            </button>
                                            <div class="task-body">
                                                <div class="task-body-top">
                                                    <strong class="task-item-title">{task.title.clone()}</strong>
                                                    {sub_tag.map(|sub| view! {
                                                        <span class="badge subtle">{sub}</span>
                                                    })}
                                                </div>
                                                {(!clean_desc.is_empty()).then(|| {
                                                    let html = render_inline(&clean_desc);
                                                    view! {
                                                        <p class="muted small task-desc-inline" inner_html=html></p>
                                                    }
                                                })}
                                                <div class="task-item-foot">
                                                    <div class="task-status-group" role="group">
                                                        <button
                                                            type="button"
                                                            class=if status == "todo" { "task-status-btn active" } else { "task-status-btn" }
                                                            on:click=move |_| set_task_status_optimistic(tasks, &task_todo, "todo", error)
                                                        >
                                                            {move || strings(lang.get()).tasks_status_todo}
                                                        </button>
                                                        <button
                                                            type="button"
                                                            class=if status == "in_progress" { "task-status-btn active" } else { "task-status-btn" }
                                                            on:click=move |_| set_task_status_optimistic(tasks, &task_prog, "in_progress", error)
                                                        >
                                                            {move || strings(lang.get()).tasks_status_progress}
                                                        </button>
                                                        <button
                                                            type="button"
                                                            class=if status == "done" { "task-status-btn active done" } else { "task-status-btn" }
                                                            on:click=move |_| set_task_status_optimistic(tasks, &task_done, "done", error)
                                                        >
                                                            {move || strings(lang.get()).tasks_status_done}
                                                        </button>
                                                    </div>
                                                    <button
                                                        type="button"
                                                        class="btn ghost xs task-copy-btn"
                                                        on:click=move |_| {
                                                            let prompt = build_task_prompt(
                                                                &task_prompt,
                                                                Some(feat_for_prompt.as_str()),
                                                                &payload_prompt,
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
        let feat_code_by_name: std::collections::HashMap<String, String> = current_payload
            .plan
            .roadmap
            .as_ref()
            .map(|rm| {
                rm.features
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (f.name.trim().to_lowercase(), format!("F{}", i + 1)))
                    .collect()
            })
            .unwrap_or_default();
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
                    <span>{move || strings(lang.get()).tasks_all_features}</span>
                    <span class="filter-pill-count">{total}</span>
                </button>
                {ordered_keys.into_iter().filter_map(|key| {
                    let (name, count) = counts_by_key.remove(&key)?;
                    let code = feat_code_by_name.get(&name.trim().to_lowercase()).cloned();
                    let fid = key.clone();
                    let fid_class = key;
                    Some(view! {
                        <button
                            class=move || if selected_feature.get() == fid_class { "filter-pill active" } else { "filter-pill" }
                            on:click=move |_| selected_feature.set(fid.clone())
                        >
                            {code.map(|c| view! { <span class="filter-pill-code">{c}</span> })}
                            <span>{name}</span>
                            <span class="filter-pill-count">{count}</span>
                        </button>
                    })
                }).collect_view()}
                {(general_count > 0).then(|| view! {
                    <button
                        class=move || if selected_feature.get() == "__general__" { "filter-pill active" } else { "filter-pill" }
                        on:click=move |_| selected_feature.set("__general__".into())
                    >
                        <span>{move || strings(lang.get()).tasks_general}</span>
                        <span class="filter-pill-count">{general_count}</span>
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
                    <Show when=move || generating.get()>
                        <span class="gen-inline-progress">
                            <span class="prd-progress-track">
                                <span style=move || format!("width:{}%", gen_pct.get())></span>
                            </span>
                            <span class="prd-progress-pct">{move || format!("{}%", gen_pct.get())}</span>
                        </span>
                    </Show>
                    <Show when=move || !tasks.get().is_empty()>
                        <button class="btn ghost sm" on:click=move |_| {
                            let is_paid = paid.get_untracked().has_handoff();
                            let mut prompt = build_batch_prompt(
                                &tasks.get_untracked(),
                                &payload.get_untracked(),
                                lang.get_untracked(),
                            );
                            if !is_paid {
                                prompt.push('\n');
                                prompt.push_str(&free_copies_note(lang.get_untracked()));
                            }
                            copy_to_clipboard(&prompt);
                            store.notify(if is_paid {
                                strings(lang.get_untracked()).prd_tasks_copied
                            } else {
                                strings(lang.get_untracked()).tasks_copy_all_free
                            });
                        }>
                            <Icon name="copy"/>{move || strings(lang.get()).tasks_copy_all}
                        </button>
                        <button class="btn ghost sm" on:click=move |_| {
                            let handoff = paid.get_untracked();
                            let id = plan_id.get_untracked();
                            let q = build_handoff_query(
                                skill_context7.get_untracked(),
                                skill_security.get_untracked(),
                                skill_playwright.get_untracked(),
                                skill_impeccable.get_untracked(),
                                skill_quality.get_untracked(),
                                handoff.handoff_token.as_deref(),
                            );
                            let cmd = build_connected_cli(&id, &q);
                            copy_to_clipboard(&cmd);
                            if handoff.has_handoff() {
                                store.notify(strings(lang.get_untracked()).common_copied);
                            } else {
                                store.notify(strings(lang.get_untracked()).tasks_preview_copied);
                            }
                        }>
                            <Icon name="external"/>{move || if paid.get().has_handoff() {
                                strings(lang.get()).tasks_copy_connected
                            } else {
                                strings(lang.get()).tasks_copy_preview
                            }}
                        </button>
                        <button
                            class=move || if handoff_panel_open.get() { "btn ghost sm active" } else { "btn ghost sm" }
                            data-testid="handoff-skills-toggle"
                            on:click=move |_| handoff_panel_open.update(|v| *v = !*v)
                        >
                            <Icon name="settings"/>{move || strings(lang.get()).tasks_handoff_panel_title}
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

            {move || (!paid.get().has_handoff() && paid.get().payments_enabled).then(|| view! {
                <div class="tasks-tab wide-tab" style="padding-bottom:0">
                    <div class="handoff-upsell">
                        <div>
                            <strong>{move || strings(lang.get()).tasks_handoff_upsell_title}</strong>
                            <p class="muted small">{move || strings(lang.get()).tasks_handoff_upsell_body}</p>
                            <ul class="handoff-perks small">
                                <li>{move || strings(lang.get()).tasks_handoff_perk_prompt}</li>
                                <li>{move || strings(lang.get()).tasks_handoff_perk_context7}</li>
                                <li>{move || strings(lang.get()).tasks_handoff_perk_details}</li>
                            </ul>
                        </div>
                        <button
                            class="btn primary sm"
                            disabled=move || purchasing.get()
                            on:click=move |_| {
                                let id = plan_id.get_untracked();
                                if id.is_empty() {
                                    return;
                                }
                                if store.user.get_untracked().is_none() {
                                    store.auth_open.set(true);
                                    return;
                                }
                                purchasing.set(true);
                                let store = store;
                                leptos::task::spawn_local(async move {
                                    match crate::api::create_subscription_checkout().await {
                                        Ok(url) => {
                                            let _ = web_sys::window()
                                                .and_then(|w| w.open_with_url_and_target(&url, "_blank").ok());
                                        }
                                        Err(message) => store.notify(message),
                                    }
                                    purchasing.set(false);
                                });
                            }
                        >
                            <Icon name="sparkles"/>{move || if purchasing.get() {
                                strings(lang.get()).common_loading
                            } else {
                                strings(lang.get()).tasks_buy_handoff
                            }}
                        </button>
                    </div>
                </div>
            })}

            {move || paid.get().claim_url.clone().map(|url| view! {
                <div class="tasks-tab wide-tab" style="padding-bottom:0">
                    <div class="handoff-recovery">
                        <div>
                            <strong>{move || strings(lang.get()).tasks_claim_title}</strong>
                            <p class="muted small">{move || strings(lang.get()).tasks_claim_body}</p>
                            <code class="claim-code">{url.clone()}</code>
                        </div>
                        <button class="btn ghost sm" on:click=move |_| {
                            copy_to_clipboard(&url);
                            store.notify(strings(lang.get_untracked()).common_copied);
                        }>
                            <Icon name="copy"/>{move || strings(lang.get()).common_copy}
                        </button>
                    </div>
                </div>
            })}

            {move || (!paid.get().has_handoff() && !paid.get().payments_enabled).then(|| view! {
                <div class="tasks-tab wide-tab" style="padding-bottom:0">
                    <p class="muted small">{move || strings(lang.get()).tasks_handoff_soon}</p>
                </div>
            })}

            {move || error.get().map(|message| view! {
                <div class="tasks-tab wide-tab" style="padding-bottom:0">
                    <ErrorAlert message=message/>
                </div>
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
                {move || handoff_panel_open.get().then(|| view! {
                    <div class="tasks-tab wide-tab" style="padding-bottom:0">
                        <section class="handoff-skills-panel" data-testid="handoff-skills-panel">
                            <div class="handoff-skills-head">
                                <div>
                                    <div class="handoff-skills-title-row">
                                        <strong>{move || strings(lang.get()).tasks_handoff_panel_title}</strong>
                                        <span class=move || if paid.get().has_handoff() { "tier-badge premium" } else { "tier-badge free" }>
                                            {move || if paid.get().has_handoff() {
                                                strings(lang.get()).tasks_handoff_full_badge
                                            } else {
                                                strings(lang.get()).tasks_handoff_preview_badge
                                            }}
                                        </span>
                                    </div>
                                    <p class="muted small">{move || strings(lang.get()).tasks_handoff_panel_subtitle}</p>
                                </div>
                                <button
                                    type="button"
                                    class="icon-btn sm"
                                    aria-label=move || strings(lang.get()).common_close
                                    on:click=move |_| handoff_panel_open.set(false)
                                >
                                    <Icon name="x" size=14/>
                                </button>
                            </div>
                            <div class="handoff-skills-grid">
                                <label class="skill-toggle">
                                    <input
                                        type="checkbox"
                                        data-skill="context7"
                                        prop:checked=move || skill_context7.get()
                                        on:change=move |ev| skill_context7.set(event_checked(&ev))
                                    />
                                    <span>{move || strings(lang.get()).tasks_skill_context7}</span>
                                </label>
                                <label class="skill-toggle">
                                    <input
                                        type="checkbox"
                                        data-skill="security"
                                        prop:checked=move || skill_security.get()
                                        on:change=move |ev| skill_security.set(event_checked(&ev))
                                    />
                                    <span>{move || strings(lang.get()).tasks_skill_security}</span>
                                </label>
                                <label class="skill-toggle">
                                    <input
                                        type="checkbox"
                                        data-skill="playwright"
                                        prop:checked=move || skill_playwright.get()
                                        on:change=move |ev| skill_playwright.set(event_checked(&ev))
                                    />
                                    <span>{move || strings(lang.get()).tasks_skill_playwright}</span>
                                </label>
                                <label class="skill-toggle">
                                    <input
                                        type="checkbox"
                                        data-skill="impeccable"
                                        prop:checked=move || skill_impeccable.get()
                                        on:change=move |ev| skill_impeccable.set(event_checked(&ev))
                                    />
                                    <span>{move || strings(lang.get()).tasks_skill_impeccable}</span>
                                </label>
                                <label class="skill-toggle">
                                    <input
                                        type="checkbox"
                                        data-skill="quality"
                                        prop:checked=move || skill_quality.get()
                                        on:change=move |ev| skill_quality.set(event_checked(&ev))
                                    />
                                    <span>{move || strings(lang.get()).tasks_skill_quality}</span>
                                </label>
                            </div>
                            <div class="handoff-skills-actions">
                                <code class="handoff-cli-preview" data-testid="handoff-cli-preview">
                                    {move || {
                                        let q = build_handoff_query(
                                            skill_context7.get(),
                                            skill_security.get(),
                                            skill_playwright.get(),
                                            skill_impeccable.get(),
                                            skill_quality.get(),
                                            paid.get().handoff_token.as_deref(),
                                        );
                                        build_connected_cli(&plan_id.get(), &q)
                                    }}
                                </code>
                                <div class="handoff-skills-btns">
                                    <button
                                        type="button"
                                        class="btn ghost sm"
                                        disabled=move || handoff_fetching.get()
                                        data-testid="handoff-preview-btn"
                                        on:click=move |_| {
                                            let id = plan_id.get_untracked();
                                            let q = build_handoff_query(
                                                skill_context7.get_untracked(),
                                                skill_security.get_untracked(),
                                                skill_playwright.get_untracked(),
                                                skill_impeccable.get_untracked(),
                                                skill_quality.get_untracked(),
                                                paid.get_untracked().handoff_token.as_deref(),
                                            );
                                            handoff_fetching.set(true);
                                            leptos::task::spawn_local(async move {
                                                match crate::api::fetch_agent_handoff(&id, &q).await {
                                                    Ok(md) => handoff_preview_text.set(Some(md)),
                                                    Err(err) => store.notify(err),
                                                }
                                                handoff_fetching.set(false);
                                            });
                                        }
                                    >
                                        <Icon name="doc" size=14/>
                                        {move || strings(lang.get()).tasks_preview_handoff_btn}
                                    </button>
                                    <button
                                        type="button"
                                        class="btn primary sm"
                                        disabled=move || handoff_fetching.get()
                                        data-testid="handoff-copy-md-btn"
                                        on:click=move |_| {
                                            let id = plan_id.get_untracked();
                                            let is_paid = paid.get_untracked().has_handoff();
                                            let q = build_handoff_query(
                                                skill_context7.get_untracked(),
                                                skill_security.get_untracked(),
                                                skill_playwright.get_untracked(),
                                                skill_impeccable.get_untracked(),
                                                skill_quality.get_untracked(),
                                                paid.get_untracked().handoff_token.as_deref(),
                                            );
                                            handoff_fetching.set(true);
                                            leptos::task::spawn_local(async move {
                                                match crate::api::fetch_agent_handoff(&id, &q).await {
                                                    Ok(md) => {
                                                        copy_to_clipboard(&md);
                                                        handoff_preview_text.set(Some(md));
                                                        store.notify(if is_paid {
                                                            strings(lang.get_untracked()).common_copied
                                                        } else {
                                                            strings(lang.get_untracked()).tasks_preview_copied
                                                        });
                                                    }
                                                    Err(err) => store.notify(err),
                                                }
                                                handoff_fetching.set(false);
                                            });
                                        }
                                    >
                                        <Icon name="copy" size=14/>
                                        {move || if paid.get().has_handoff() {
                                            strings(lang.get()).tasks_copy_handoff_md
                                        } else {
                                            strings(lang.get()).tasks_copy_preview_md
                                        }}
                                    </button>
                                </div>
                            </div>
                            {move || handoff_preview_text.get().map(|md| view! {
                                <pre class="handoff-preview-box" data-testid="handoff-preview-box">{md}</pre>
                            })}
                        </section>
                    </div>
                })}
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
                    download_text("krafprd-tasks.md", &markdown, "text/markdown");
                }>
                    <Icon name="download"/>{move || strings(lang.get()).tasks_download}
                </button>
                <span class="muted small">{progress}</span>
            </div>
        </div>
    }
}

fn event_checked(ev: &web_sys::Event) -> bool {
    use wasm_bindgen::JsCast;
    ev.target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
        .map(|el| el.checked())
        .unwrap_or(false)
}

fn is_web_stack(plan: &Plan) -> bool {
    let frontend = plan.tech_stack.frontend.trim().to_ascii_lowercase();
    if !frontend.is_empty() {
        return !matches!(
            frontend.as_str(),
            "none" | "tiada" | "cli" | "api" | "api-only" | "backend-only" | "library" | "crate" | "daemon"
        );
    }
    let combined = format!("{} {}", plan.idea, plan.tech_stack.backend).to_ascii_lowercase();
    let has_web_hint = ["web", "ui", "frontend", "dashboard", "saas", "portal", "html", "react", "next", "vue", "svelte", "leptos", "laman"]
        .iter()
        .any(|kw| combined.contains(kw));
    if has_web_hint {
        return true;
    }
    let has_cli_hint = ["cli", "command-line", "daemon", "crate", "library"]
        .iter()
        .any(|kw| combined.contains(kw));
    !has_cli_hint
}

fn build_handoff_query(
    context7: bool,
    security: bool,
    playwright: bool,
    impeccable: bool,
    quality: bool,
    token: Option<&str>,
) -> String {
    let b = |v: bool| if v { "1" } else { "0" };
    let mut query = format!(
        "context7={}&security={}&playwright={}&impeccable={}&quality={}",
        b(context7),
        b(security),
        b(playwright),
        b(impeccable),
        b(quality),
    );
    if let Some(tok) = token.filter(|t| !t.is_empty()) {
        query.push_str(&format!("&token={tok}"));
    }
    query
}

fn build_connected_cli(plan_id: &str, query: &str) -> String {
    let origin = current_origin();
    format!("curl -fsSL \"{origin}/api/plan/{plan_id}/agent-handoff?{query}\"")
}
