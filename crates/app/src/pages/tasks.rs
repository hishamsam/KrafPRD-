use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use crate::components::*;
use crate::i18n::{fill, strings};
use crate::icons::Icon;
use crate::pages::prd::{group_tasks, tasks_to_markdown, toggle_task};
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

    Effect::new(move |_| {
        let Some(id) = params.read().get("id").filter(|value| !value.is_empty()) else {
            return;
        };
        if plan_id.get_untracked() == id {
            return;
        }
        plan_id.set(id.clone());
        loading.set(true);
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
    });

    let move_task = Callback::new(move |(task_id, status): (String, &'static str)| {
        leptos::task::spawn_local(async move {
            if let Ok(updated) = crate::api::update_task_status(&task_id, status).await {
                tasks.update(|list| {
                    if let Some(item) = list.iter_mut().find(|entry| entry.id == updated.id) {
                        *item = updated;
                    }
                });
            }
        });
    });

    let generate = Callback::new({
        move |_: ()| {
            let id = plan_id.get_untracked();
            let byom = store.byom.get_untracked();
            generating.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::start_generation(&id, &byom).await {
                    Ok(()) => {
                        let tasks_signal = tasks;
                        let finished = generating;
                        if let Ok(source) = crate::api::subscribe_generation(
                            &id,
                            move |job| {
                                if job.status == "done" || job.status == "error" {
                                    finished.set(false);
                                }
                            },
                            move |incoming| tasks_signal.set(incoming),
                        ) {
                            std::mem::forget(source);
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

    let board = move || {
            let all = tasks.get();
            COLUMNS
                .into_iter()
                .map(|(status, ms, en)| {
                    let items: Vec<GeneratedTask> = all
                        .iter()
                        .filter(|task| task.status == status)
                        .cloned()
                        .collect();
                    let count = items.len();
                    view! {
                        <div class="board-column">
                            <div class="board-column-head">
                                <span>{lang.get_untracked().pick(ms, en)}</span>
                                <span class="badge subtle">{count}</span>
                            </div>
                            <div class="board-column-body">
                                {items.into_iter().map(|task| {
                                    let id_prev = task.id.clone();
                                    let id_next = task.id.clone();
                                    let id_done = task.id.clone();
                                    view! {
                                        <div class="task-card">
                                            <strong>{task.title.clone()}</strong>
                                            {task.description.clone().map(|description| view! {
                                                <p class="muted small">{description}</p>
                                            })}
                                            <div class="task-card-actions">
                                                <button class="btn ghost xs" on:click=move |_| move_task.run((id_prev.clone(), "todo"))>
                                                    {move || strings(lang.get()).tasks_move_todo}
                                                </button>
                                                <button class="btn ghost xs" on:click=move |_| move_task.run((id_next.clone(), "in_progress"))>
                                                    {move || strings(lang.get()).tasks_move_progress}
                                                </button>
                                                <button class="btn ghost xs" on:click=move |_| move_task.run((id_done.clone(), "done"))>
                                                    <Icon name="check" size=12/>
                                                    {move || strings(lang.get()).tasks_move_done}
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
            let grouped = group_tasks(&payload.get(), &tasks.get(), lang.get_untracked());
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
                                                toggle_task(tasks, &task_for_click);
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
            <TopBar/>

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
                    <button class="btn ghost sm" on:click=move |_| generate.run(()) disabled=move || generating.get()>
                        <Icon name="refresh"/>{move || strings(lang.get()).tasks_regenerate}
                    </button>
                </div>
            </div>

            {move || error.get().map(|message| view! {
                <p class="alert error"><Icon name="alert"/>" "{message}</p>
            })}

            <Show when=move || loading.get()>
                <div class="center-pad"><Spinner label=strings(lang.get()).common_loading.to_string()/></div>
            </Show>

            <Show when=move || generating.get()>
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

            <Show when=move || !loading.get() && !tasks.get().is_empty()>
                {move || if view.get() == "board" {
                    view! { <div class="board">{board()}</div> }.into_any()
                } else {
                    view! { <div class="tasks-tab">{list()}</div> }.into_any()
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
