use leptos::prelude::*;

use crate::components::*;
use crate::i18n::{fill, strings};
use crate::icons::Icon;
use speckraf_markdown::extract_outline;
use crate::pages::wizard::use_plan;
use crate::store::use_store;
use crate::types::*;
use crate::utils::*;

#[component]
pub fn PrdStep() -> impl IntoView {
    let store = use_store();
    let ctx = use_plan();
    let payload = ctx.payload;
    let lang = ctx.lang;
    let plan_id = ctx.plan_id.clone();

    let initial = payload.get_untracked();
    let content = RwSignal::new(initial.plan.generated_prd.clone().unwrap_or_default());
    let chat_messages = RwSignal::new(initial.chat_messages.clone());
    let tasks = RwSignal::new(initial.tasks.clone());
    let versions = RwSignal::new(initial.plan.versions.clone().unwrap_or_default());

    let tab = RwSignal::new("prd".to_string());
    let streaming = RwSignal::new(false);
    let editing = RwSignal::new(false);
    let draft = RwSignal::new(String::new());
    let error = RwSignal::new(Option::<String>::None);
    let chat_input = RwSignal::new(String::new());
    let chat_busy = RwSignal::new(false);
    let generating_tasks = RwSignal::new(false);
    let job = RwSignal::new(Option::<GenerateJob>::None);

    // Mirror refreshed server state into local signals.
    Effect::new(move |_| {
        let fresh = payload.get();
        if fresh.plan.id.is_empty() {
            return;
        }
        if !streaming.get_untracked() && !chat_busy.get_untracked() {
            content.set(fresh.plan.generated_prd.clone().unwrap_or_default());
            versions.set(fresh.plan.versions.clone().unwrap_or_default());
        }
        // A reload triggered by chat revision can resolve *after* SSE-delivered
        // tasks arrive. Never clobber a non-empty local list with an empty one.
        if !fresh.chat_messages.is_empty() {
            chat_messages.set(fresh.chat_messages.clone());
        }
        if !fresh.tasks.is_empty() {
            tasks.set(fresh.tasks.clone());
        }
    });

    let generate_prd = Callback::new({
        let plan_id = plan_id.clone();
        let ctx = ctx.clone();
        move |_: ()| {
            if streaming.get_untracked() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.byom.get_untracked();
            streaming.set(true);
            error.set(None);
            content.set(String::new());
            let ctx = ctx.clone();
            leptos::task::spawn_local(async move {
                let mut buffer = String::new();
                let result = crate::api::generate_prd(&plan_id, &byom, |delta| {
                    buffer.push_str(delta);
                    content.set(buffer.clone());
                })
                .await;
                match result {
                    Ok(full) => content.set(full),
                    Err(message) => error.set(Some(message)),
                }
                streaming.set(false);
                ctx.reload();
            });
        }
    });

    // Generate on first visit when the plan already has a blueprint but no PRD.
    Effect::new({
        move |_| {
            let has_roadmap = payload.get_untracked().plan.roadmap.is_some();
            if has_roadmap && content.get_untracked().trim().is_empty() && !streaming.get_untracked() {
                generate_prd.run(());
            }
        }
    });

    let generate_tasks = Callback::new({
        let plan_id = plan_id.clone();
        move |_: ()| {
            let plan_id = plan_id.clone();
            let byom = store.byom.get_untracked();
            generating_tasks.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::start_generation(&plan_id, &byom).await {
                    Ok(()) => {
                        let tasks_signal = tasks;
                        let job_signal = job;
                        let finished = generating_tasks;
                        if let Ok(source) = crate::api::subscribe_generation(
                            &plan_id,
                            move |update| {
                                if update.status == "done" || update.status == "error" {
                                    finished.set(false);
                                    if let Some(message) = update.error.clone() {
                                        error.set(Some(message));
                                    }
                                }
                                job_signal.set(Some(update));
                            },
                            move |incoming| tasks_signal.set(incoming),
                        ) {
                            std::mem::forget(source);
                        }
                    }
                    Err(message) => {
                        error.set(Some(message));
                        generating_tasks.set(false);
                    }
                }
            });
        }
    });

    let send_chat = Callback::new({
        let plan_id = plan_id.clone();
        let ctx = ctx.clone();
        move |_: ()| {
            let text = chat_input.get_untracked().trim().to_string();
            if text.is_empty() || chat_busy.get_untracked() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.byom.get_untracked();
            chat_input.set(String::new());
            chat_busy.set(true);
            error.set(None);

            let mut history = chat_messages.get_untracked();
            history.push(ChatMessage {
                id: format!("local-{}", js_sys::Date::now()),
                plan_id: plan_id.clone(),
                role: "user".into(),
                content: vec![ChatPart {
                    kind: "text".into(),
                    text,
                }],
                created_at: String::new(),
            });
            chat_messages.set(history.clone());

            let ctx = ctx.clone();
            leptos::task::spawn_local(async move {
                let mut buffer = String::new();
                let result =
                    crate::api::send_chat(&plan_id, &history, &byom, |event| match event {
                        crate::api::ChatStreamEvent::Text(delta) => {
                            buffer.push_str(&delta);
                            content.set(buffer.clone());
                        }
                        crate::api::ChatStreamEvent::Finish(prd) => content.set(prd),
                        crate::api::ChatStreamEvent::Error(message) => error.set(Some(message)),
                    })
                    .await;
                if let Err(message) = result {
                    error.set(Some(message));
                }
                chat_busy.set(false);
                ctx.reload();
            });
        }
    });

    let save_version = Callback::new({
        let plan_id = plan_id.clone();
        let ctx = ctx.clone();
        move |_: ()| {
            let plan_id = plan_id.clone();
            let text = draft.get_untracked();
            let ctx = ctx.clone();
            leptos::task::spawn_local(async move {
                match crate::api::save_document(&plan_id, &text).await {
                    Ok(documents) => {
                        content.set(text);
                        versions.set(documents.clone());
                        editing.set(false);
                        ctx.notify(strings(ctx.lang.get_untracked()).prd_saved);
                        payload.update(|current| {
                            current.plan.generated_prd =
                                documents.first().map(|doc| doc.content.clone());
                            current.plan.versions = Some(documents);
                        });
                    }
                    Err(message) => error.set(Some(message)),
                }
            });
        }
    });

    let _done_count = Memo::new(move |_| {
        tasks
            .get()
            .iter()
            .filter(|task| task.status == "done")
            .count()
    });

    let outline = move || {
        extract_outline(&content.get())
            .into_iter()
            .filter(|item| item.level <= 2)
            .map(|item| {
                let class = format!("outline-item level-{}", item.level);
                let href = format!("#{}", item.id);
                view! { <li class=class><a href=href>{item.text}</a></li> }
            })
            .collect_view()
    };

    let version_options = move || {
        versions
            .get()
            .into_iter()
            .enumerate()
            .map(|(index, version)| {
                view! {
                    <option value=index.to_string()>
                        {format!("v{} · {}", version.version, format_date(&version.created_at))}
                    </option>
                }
            })
            .collect_view()
    };

    let on_version_change = move |ev: web_sys::Event| {
        let index = target_value(&ev).parse::<usize>().unwrap_or(0);
        if let Some(version) = versions.get().get(index) {
            content.set(version.content.clone());
        }
    };

    let doc_pane = move || {
        if editing.get() {
            return view! {
                <textarea
                    class="prd-editor"
                    prop:value=move || draft.get()
                    on:input=move |ev| draft.set(target_value(&ev))
                ></textarea>
            }
            .into_any();
        }
        let text = content.get();
        if text.trim().is_empty() && !streaming.get() {
            return view! {
                <div class="center-pad">
                    <Icon name="doc" size=28/>
                    <p class="muted">{move || strings(lang.get()).prd_empty}</p>
                    <button class="btn primary" on:click=move |_| generate_prd.run(())>
                        <Icon name="sparkles"/>{move || strings(lang.get()).prd_generate_now}
                    </button>
                </div>
            }
            .into_any();
        }
        view! { <MarkdownView content=Signal::derive(move || content.get())/> }.into_any()
    };

    let tasks_pane = move || {
        let groups = group_tasks(&payload.get(), &tasks.get(), lang.get_untracked());
        if tasks.get().is_empty() && !generating_tasks.get() {
            return view! {
                <div class="center-pad">
                    <Icon name="tasks" size=28/>
                    <p class="muted">{move || strings(lang.get()).tasks_empty_subtitle}</p>
                    <button class="btn primary" on:click=move |_| generate_tasks.run(())>
                        <Icon name="sparkles"/>{move || strings(lang.get()).tasks_generate_now}
                    </button>
                </div>
            }
            .into_any();
        }
        view! {
            <div class="tasks-tab">
                {job.get().map(|job| {
                    if job.steps.is_empty() {
                        return view! { <span></span> }.into_any();
                    }
                    view! {
                        <div class="job-steps">
                            {job.steps.into_iter().map(|step| {
                                let class = format!("job-step {}", step.state);
                                view! {
                                    <div class=class>
                                        <span class="dot"></span>
                                        <span>{step.label}</span>
                                    </div>
                                }
                            }).collect_view()}
                        </div>
                    }
                    .into_any()
                })}
                {groups.into_iter().map(|(heading, items)| {
                    view! {
                        <div class="task-group">
                            <h4>{heading}</h4>
                            <ul class="task-list">
                                {items.into_iter().map(|task| {
                                    let task_for_click = task.clone();
                                    let status = task.status.clone();
                                    let done = status == "done";
                                    let class = if done { "task-item done" } else { "task-item" };
                                    view! {
                                        <li class=class>
                                            <button class="task-check" on:click=move |_| {
                                                toggle_task(tasks, &task_for_click);
                                            }>
                                                {done.then(|| view! { <Icon name="check" size=12/> })}
                                            </button>
                                            <div class="task-body">
                                                <strong>{task.title.clone()}</strong>
                                                {task.description.clone().map(|description| view! {
                                                    <p class="muted small">{description}</p>
                                                })}
                                            </div>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                        </div>
                    }
                }).collect_view()}
            </div>
        }
        .into_any()
    };

    let tree_pane = move || {
        let Some(roadmap) = payload.get().plan.roadmap else {
            return view! {
                <p class="empty-note">{move || strings(lang.get()).rm_empty}</p>
            }
            .into_any();
        };
        view! {
            <div class="tree">
                <div class="tree-root"><span class="tree-root-title">{roadmap.title.clone()}</span></div>
                {roadmap.features.into_iter().enumerate().map(|(index, feature)| {
                    let children: Vec<SubFeature> = roadmap.sub_features.iter()
                        .filter(|sub| sub.parent_name == feature.name)
                        .cloned()
                        .collect();
                    view! {
                        <div class="tree-feature static">
                            <div class="tree-feature-head">
                                <span class="f-code">{format!("F{}", index + 1)}</span>
                                <div class="tree-feature-fields">
                                    <strong>{feature.name.clone()}</strong>
                                    <p class="muted small">{feature.summary.clone()}</p>
                                </div>
                            </div>
                            <div class="tree-subs">
                                {children.into_iter().enumerate().map(|(sub_index, sub)| view! {
                                    <div class="tree-sub static">
                                        <span class="s-code">{format!("{}.{}", index + 1, sub_index + 1)}</span>
                                        <div class="tree-sub-fields">
                                            <strong>{sub.name}</strong>
                                            <span class="muted small">{sub.summary}</span>
                                        </div>
                                    </div>
                                }).collect_view()}
                            </div>
                        </div>
                    }
                }).collect_view()}
            </div>
        }
        .into_any()
    };

    let chat_views = move || {
        let messages = chat_messages.get();
        if messages.is_empty() {
            return view! {
                <p class="empty-note">{move || strings(lang.get()).prd_chat_empty}</p>
            }
            .into_any();
        }
        view! {
            <div>
                {messages.into_iter().map(|message| {
                    let is_user = message.role == "user";
                    let class = if is_user { "chat-bubble user" } else { "chat-bubble" };
                    let role = if is_user { "You" } else { "SpecKraf AI" };
                    view! {
                        <div class=class>
                            <span class="chat-role">{role}</span>
                            <p>{message.text()}</p>
                        </div>
                    }
                }).collect_view()}
                {chat_busy.get().then(|| view! {
                    <div class="chat-bubble">
                        <span class="spinner sm"></span>
                        {move || strings(lang.get()).prd_chat_sending}
                    </div>
                })}
            </div>
        }
        .into_any()
    };

    view! {
        <div class="prd-layout">
            <div class="prd-main">
                <div class="prd-head">
                    <div class="tabs">
                        <button
                            class=move || if tab.get() == "prd" { "active" } else { "" }
                            on:click=move |_| tab.set("prd".into())
                        >
                            <Icon name="doc"/>{move || strings(lang.get()).prd_tab_prd}
                        </button>
                        <button
                            class=move || if tab.get() == "tree" { "active" } else { "" }
                            on:click=move |_| tab.set("tree".into())
                        >
                            <Icon name="tree"/>{move || strings(lang.get()).prd_tab_tree}
                        </button>
                        <button
                            class=move || if tab.get() == "tasks" { "active" } else { "" }
                            on:click=move |_| tab.set("tasks".into())
                        >
                            <Icon name="tasks"/>
                            {move || fill(&strings(lang.get()).prd_open_tasks_tab, &[("count", &tasks.get().len().to_string())])}
                        </button>
                    </div>

                    <div class="prd-actions">
                        {move || (!versions.get().is_empty()).then(|| {
                            let options = version_options();
                            view! {
                                <div class="version-select">
                                    <span class="muted small">{move || strings(lang.get()).prd_versions}</span>
                                    <select on:change=on_version_change>{options}</select>
                                </div>
                            }
                        })}
                        <button class="btn ghost sm" on:click=move |_| {
                            copy_to_clipboard(&content.get_untracked());
                            ctx.notify(strings(store.lang.get_untracked()).prd_copied);
                        }>
                            <Icon name="copy"/>{move || strings(lang.get()).prd_copy}
                        </button>
                        <button class="btn ghost sm" on:click=move |_| {
                            download_text("speckraf-prd.md", &content.get_untracked(), "text/markdown");
                        }>
                            <Icon name="download"/>{move || strings(lang.get()).prd_download}
                        </button>
                        <button class="btn ghost sm" on:click=move |_| {
                            if editing.get_untracked() {
                                save_version.run(());
                            } else {
                                draft.set(content.get_untracked());
                                editing.set(true);
                            }
                        }>
                            <Icon name="pencil"/>
                            {move || if editing.get() {
                                strings(lang.get()).prd_save_version.to_string()
                            } else {
                                strings(lang.get()).prd_edit.to_string()
                            }}
                        </button>
                        <button class="btn ghost sm" on:click=move |_| generate_prd.run(()) disabled=move || streaming.get()>
                            <Icon name="refresh"/>{move || strings(lang.get()).prd_regenerate}
                        </button>
                    </div>
                </div>

                {move || error.get().map(|message| view! {
                    <p class="alert error"><Icon name="alert"/>" "{message}</p>
                })}

                {move || if tab.get() == "tasks" {
                    view! { <div class="prd-doc">{tasks_pane()}</div> }.into_any()
                } else if tab.get() == "tree" {
                    view! { <div class="prd-doc">{tree_pane()}</div> }.into_any()
                } else {
                    view! {
                        <div class="prd-canvas">
                            <aside class="outline-rail">
                                <span class="outline-title">{move || strings(lang.get()).prd_outline}</span>
                                <ul>{outline}</ul>
                            </aside>
                            <div class="prd-doc">
                                {move || streaming.get().then(|| view! {
                                    <div class="streaming-banner">
                                        <span class="spinner sm"></span>
                                        {move || strings(lang.get()).prd_generating}
                                    </div>
                                })}
                                {doc_pane()}
                            </div>
                        </div>
                    }.into_any()
                }}

                <div class="prd-footer">
                    <button class="btn ghost" on:click={
                        let plan_id = plan_id.clone();
                        move |_| open_in_new_tab(&format!("/plans/{plan_id}/tasks"))
                    }>
                        <Icon name="external"/>
                        {move || fill(&strings(lang.get()).prd_open_tasks_tab, &[("count", &tasks.get().len().to_string())])}
                    </button>
                    <button class="btn primary" on:click=move |_| generate_tasks.run(()) disabled=move || generating_tasks.get()>
                        <Icon name="tasks"/>
                        {move || if generating_tasks.get() {
                            strings(lang.get()).prd_generating_tasks.to_string()
                        } else {
                            strings(lang.get()).prd_generate_tasks.to_string()
                        }}
                    </button>
                </div>
            </div>

            <aside class="chat-rail">
                <div class="chat-head">
                    <h3>{move || strings(lang.get()).prd_chat_title}</h3>
                    <p class="muted small">{move || strings(lang.get()).prd_chat_subtitle}</p>
                </div>

                <div class="chat-scroll">
                    {chat_views}
                </div>

                <div class="chat-input">
                    <textarea
                        rows="3"
                        placeholder=move || strings(lang.get()).prd_chat_placeholder
                        prop:value=move || chat_input.get()
                        on:input=move |ev| chat_input.set(target_value(&ev))
                    ></textarea>
                    <button class="btn primary" on:click=move |_| send_chat.run(()) disabled=move || chat_busy.get()>
                        <Icon name="send"/>
                    </button>
                </div>
            </aside>
        </div>
    }
}

pub fn toggle_task(tasks: RwSignal<Vec<GeneratedTask>>, task: &GeneratedTask) {
    let next = if task.status == "done" { "todo" } else { "done" };
    let id = task.id.clone();
    leptos::task::spawn_local(async move {
        if let Ok(updated) = crate::api::update_task_status(&id, next).await {
            tasks.update(|list| {
                if let Some(item) = list.iter_mut().find(|entry| entry.id == updated.id) {
                    *item = updated;
                }
            });
        }
    });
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
    let generated = &payload.features;

    let mut grouped: Vec<(String, Vec<GeneratedTask>)> = Vec::new();
    for feature in &features {
        let feature_id = generated
            .iter()
            .find(|item| item.name == feature.name && item.parent_id.is_none())
            .map(|item| item.id.clone());
        let items: Vec<GeneratedTask> = tasks
            .iter()
            .filter(|task| {
                feature_id
                    .as_ref()
                    .map(|id| task.feature_id.as_ref() == Some(id))
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if !items.is_empty() {
            grouped.push((feature.name.clone(), items));
        }
    }

    let assigned: std::collections::HashSet<String> = grouped
        .iter()
        .flat_map(|(_, items)| items.iter().map(|task| task.id.clone()))
        .collect();
    let leftovers: Vec<GeneratedTask> = tasks
        .iter()
        .filter(|task| !assigned.contains(&task.id))
        .cloned()
        .collect();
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
