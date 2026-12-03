use leptos::prelude::*;
use wasm_bindgen::{prelude::Closure, JsCast};

use crate::components::*;
use crate::i18n::{fill, strings};
use crate::icons::Icon;
use krafprd_markdown::{extract_outline, render_inline};
use crate::pages::wizard::use_plan;
use crate::store::use_store;
use crate::task_helpers::{
    group_tasks, resolve_task_feature, set_task_status_optimistic, split_task_scope, toggle_task,
};
use crate::types::*;
use crate::utils::*;

fn looks_truncated_prd(raw: &str) -> bool {
    let text = raw.trim();
    if text.is_empty() {
        return false;
    }
    let fence_lines = text
        .lines()
        .filter(|line| line.trim_start().starts_with("```"))
        .count();
    if fence_lines % 2 == 1 {
        return true;
    }
    let last_line = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim();
    if last_line.starts_with('|') && !last_line.ends_with('|') {
        return true;
    }
    if last_line.matches("**").count() % 2 == 1
        || last_line.bytes().filter(|&b| b == b'`').count() % 2 == 1
        || last_line.starts_with('#')
    {
        return true;
    }
    if text.ends_with([',', ':', '(', '[', '\\', '/'])
        || text.ends_with("-->")
        || (text.ends_with('-') && !text.ends_with("---"))
        || text.chars().last().is_some_and(|c| c.is_alphanumeric())
    {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    let has_sec_13 = lower.contains("## 13.")
        || lower.contains("## 13 ")
        || lower.contains("## 13:")
        || lower.contains("## bab 13")
        || lower.contains("## section 13")
        || (lower.contains("## 12.")
            && (lower.contains("## glosarium") || lower.contains("## glossary")));
    let is_prd = (1..=12).any(|n| {
        let dot = format!("## {n}.");
        let colon = format!("## {n}:");
        lower.starts_with(&dot)
            || lower.contains(&format!("\n{dot}"))
            || lower.starts_with(&colon)
            || lower.contains(&format!("\n{colon}"))
    });
    is_prd && !has_sec_13
}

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
    // "Struktur Ciri" tab opens on the visual graph; the card list stays one
    // click away. Zoom/fullscreen mirror the blueprint step's graph view.
    let tree_mode = RwSignal::new("graph".to_string());
    let tree_zoom = RwSignal::new(Option::<f64>::None);
    let tree_fs = RwSignal::new(false);
    let tree_esc = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && tree_fs.try_get_untracked() == Some(true) {
            tree_fs.set(false);
        }
    });
    on_cleanup(move || tree_esc.remove());
    let streaming = RwSignal::new(false);
    let editing = RwSignal::new(false);
    let draft = RwSignal::new(String::new());
    let selected_version = RwSignal::new(0usize);
    let error = RwSignal::new(Option::<String>::None);
    let chat_input = RwSignal::new(String::new());
    let chat_busy = RwSignal::new(false);
    let chat_error = RwSignal::new(Option::<String>::None);
    let chat_open = RwSignal::new(true);
    // Streamed progress as a percentage. A PRD is 13 fixed sections, so the
    // highest `## <n>.` seen gives a cheap, honest estimate with no server
    // changes.
    let progress = RwSignal::new(0u32);
    let quota_locked = RwSignal::new(false);
    let pdf_upgrade_open = RwSignal::new(false);
    let upgrade_busy = RwSignal::new(false);
    let generating_tasks = RwSignal::new(false);
    let job = RwSignal::new(Option::<GenerateJob>::None);
    // Feature stages of task generation, surfaced as a percentage. The server
    // only reports how many features are done, so the total is the roadmap's
    // feature count.
    let tasks_progress = Signal::derive(move || {
        let total = job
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
        if !generating_tasks.get() || total <= 0 {
            return 0;
        }
        let done = job.get().map(|j| j.done_features).unwrap_or(0);
        (((done * 100) / total).clamp(0, 95)) as u32
    });

    // Mirror refreshed server state into local signals.
    Effect::new(move |_| {
        let fresh = payload.get();
        if fresh.plan.id.is_empty() {
            return;
        }
        if !streaming.get_untracked() && !chat_busy.get_untracked() {
            if let Some(prd) = fresh.plan.generated_prd.clone().filter(|s| !s.trim().is_empty()) {
                content.set(prd);
            } else if content.get_untracked().trim().is_empty() {
                content.set(String::new());
            }
            versions.set(fresh.plan.versions.clone().unwrap_or_default());
            selected_version.set(0);
        }
        // A reload triggered by chat revision can resolve *after* SSE-delivered
        // tasks arrive. Never clobber a non-empty local list with an empty one.
        if !fresh.chat_messages.is_empty() && !chat_busy.get_untracked() {
            chat_messages.set(fresh.chat_messages.clone());
            scroll_to_bottom("prd-chat-scroll");
        }
        if !fresh.tasks.is_empty() {
            tasks.set(fresh.tasks.clone());
        }
    });

    fn flush_interval_ms(len: usize) -> f64 {
        if len < 4_000 {
            180.0
        } else if len < 16_000 {
            350.0
        } else if len < 40_000 {
            600.0
        } else {
            900.0
        }
    }

    // Rendering Mermaid in the middle of a stream blocks the browser for
    // hundreds of ms on big diagrams, so the streamer flips this flag while
    // text is arriving and flips it back once, at the end.
    fn set_streaming(streaming: RwSignal<bool>, active: bool) {
        streaming.set(active);
        if let Some(root) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = if active {
                root.set_attribute("data-kraf-streaming", "1")
            } else {
                root.remove_attribute("data-kraf-streaming")
            };
        }
        // Clearing the marker must flush the deferred pass. A final `content`
        // set sometimes produces no signal change (same string, error path, or
        // a revision that returned the PRD unchanged), so relying on the
        // MarkdownView effect alone can leave diagrams unrendered forever.
        if !active {
            render_mermaid();
        }
    }

    let generate_prd = Callback::new({
        let plan_id = plan_id.clone();
        let ctx = ctx.clone();
        move |_: ()| {
            if streaming.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            editing.set(false);
            set_streaming(streaming, true);
            progress.set(0);
            error.set(None);
            content.set(String::new());
            selected_version.set(0);
            // Watchdog: if the stream stalls for two minutes (dead connection,
            // provider timeout) stop the spinner instead of hanging forever.
            let watchdog = StoredValue::new_local(js_sys::Date::now());
            let reset_watchdog = move || watchdog.set_value(js_sys::Date::now());
            reset_watchdog();
            let watchdog_tick = Closure::<dyn FnMut()>::new(move || {
                if !streaming.get_untracked() {
                    return;
                }
                if js_sys::Date::now() - watchdog.get_value() > 120_000.0 {
                    set_streaming(streaming, false);
                    error.set(Some(
                        strings(store.lang.get_untracked())
                            .prd_stream_stalled
                            .to_string(),
                    ));
                }
            });
            let interval_id = web_sys::window().and_then(|window| {
                window
                    .set_interval_with_callback_and_timeout_and_arguments_0(
                        watchdog_tick.as_ref().unchecked_ref(),
                        5_000,
                    )
                    .ok()
            });
            let ctx = ctx.clone();
            let notify_delta = move |buffer: &mut String, delta: &str| {
                if !delta.is_empty() {
                    buffer.push_str(delta);
                }
                reset_watchdog();
            };
            leptos::task::spawn_local(async move {
                let mut buffer = String::new();
                let mut last_flush = 0.0_f64;
                let result = crate::api::generate_prd(&plan_id, &byom, |delta| {
                    notify_delta(&mut buffer, delta);
                    if delta.is_empty() {
                        return;
                    }
                    let now = js_sys::Date::now();
                    if now - last_flush >= flush_interval_ms(buffer.len()) {
                        last_flush = now;
                        progress.set(prd_progress(&buffer));
                        content.set(buffer.clone());
                    }
                })
                .await;
                match result {
                    Ok(full) => {
                        quota_locked.set(false);
                        content.set(full);
                    }
                    Err(message) => {
                        if !buffer.trim().is_empty() {
                            content.set(buffer.clone());
                        }
                        if crate::api::is_quota_exceeded_error(&message) {
                            quota_locked.set(true);
                            error.set(Some(
                                crate::api::strip_quota_prefix(&message).to_string(),
                            ));
                        } else if buffer.trim().len() >= 120 && looks_truncated_prd(&buffer) {
                            // Auto-recover once when a long stream drops mid-PRD.
                            let existing_partial = buffer.clone();
                            match crate::api::continue_prd(&plan_id, &existing_partial, &byom, |delta| {
                                if !delta.is_empty() {
                                    buffer.push_str(delta);
                                    let now = js_sys::Date::now();
                                    if now - last_flush >= flush_interval_ms(buffer.len()) {
                                        last_flush = now;
                                        progress.set(prd_progress(&buffer));
                                        content.set(buffer.clone());
                                    }
                                }
                            })
                            .await
                            {
                                Ok(full) => content.set(full),
                                Err(cont_err) => {
                                    content.set(buffer);
                                    error.set(Some(cont_err));
                                }
                            }
                        } else {
                            error.set(Some(message));
                        }
                    }
                }
                if let (Some(id), Some(window)) = (interval_id, web_sys::window()) {
                    window.clear_interval_with_handle(id);
                }
                drop(watchdog_tick);
                ctx.reload();
                set_streaming(streaming, false);
            });
        }
    });

    let continue_prd = Callback::new({
        let plan_id = plan_id.clone();
        let ctx = ctx.clone();
        move |_: ()| {
            if streaming.get_untracked() || chat_busy.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let existing = content.get_untracked();
            if existing.trim().is_empty() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            editing.set(false);
            set_streaming(streaming, true);
            progress.set(prd_progress(&existing));
            error.set(None);
            let ctx = ctx.clone();
            leptos::task::spawn_local(async move {
                let mut buffer = existing.clone();
                let mut last_flush = 0.0_f64;
                let result = crate::api::continue_prd(&plan_id, &existing, &byom, |delta| {
                    if delta.is_empty() {
                        return;
                    }
                    buffer.push_str(delta);
                    let now = js_sys::Date::now();
                    if now - last_flush >= flush_interval_ms(buffer.len()) {
                        last_flush = now;
                        progress.set(prd_progress(&buffer));
                        content.set(buffer.clone());
                    }
                })
                .await;
                match result {
                    Ok(full) => {
                        content.set(full);
                        selected_version.set(0);
                    }
                    Err(message) => {
                        content.set(buffer);
                        error.set(Some(message));
                    }
                }
                ctx.reload();
                set_streaming(streaming, false);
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

    let active_stream = StoredValue::new_local(Option::<web_sys::EventSource>::None);
    on_cleanup(move || {
        active_stream.update_value(|slot| {
            if let Some(source) = slot.take() {
                source.close();
            }
        });
    });

    let generate_tasks = Callback::new({
        let plan_id = plan_id.clone();
        move |_: ()| {
            if generating_tasks.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            generating_tasks.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::start_generation(&plan_id, &byom).await {
                    Ok(()) => {
                        let tasks_signal = tasks;
                        let job_signal = job;
                        let finished = generating_tasks;
                        let plan_id_done = plan_id.clone();
                        match crate::api::subscribe_generation(
                            &plan_id,
                            move |update| {
                                let done = update.status == "done"
                                    || update.status == "error"
                                    || update.status == "idle";
                                if done {
                                    finished.set(false);
                                    if let Some(message) = update.error.clone() {
                                        error.set(Some(message));
                                    }
                                    if update.status == "done" {
                                        let plan_id = plan_id_done.clone();
                                        leptos::task::spawn_local(async move {
                                            if let Ok(fresh) = crate::api::list_tasks(&plan_id).await {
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
                                job_signal.set(Some(update));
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
                                generating_tasks.set(false);
                            }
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
            if text.is_empty() || chat_busy.get_untracked() || streaming.get_untracked() {
                return;
            }
            if !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            let previous_prd = content.get_untracked();
            let original_text = text.clone();
            editing.set(false);
            chat_input.set(String::new());
            chat_busy.set(true);
            set_streaming(streaming, true);
            progress.set(0);
            error.set(None);
            chat_error.set(None);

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
            scroll_to_bottom("prd-chat-scroll");

            let ctx = ctx.clone();
            leptos::task::spawn_local(async move {
                let mut buffer = String::new();
                let mut last_flush = 0.0_f64;
                let result =
                    crate::api::send_chat(&plan_id, &history, &byom, |event| match event {
                        crate::api::ChatStreamEvent::Text(delta) => {
                            buffer.push_str(&delta);
                            let now = js_sys::Date::now();
                            if now - last_flush >= flush_interval_ms(buffer.len()) {
                                last_flush = now;
                                progress.set(prd_progress(&buffer));
                                content.set(buffer.clone());
                            }
                        }
                        crate::api::ChatStreamEvent::Finish(prd) => {
                            content.set(prd);
                            selected_version.set(0);
                        }
                        crate::api::ChatStreamEvent::Error(message) => {
                            chat_error.set(Some(message.clone()));
                            error.set(Some(message));
                        }
                    })
                    .await;
                if let Err(message) = result {
                    content.set(previous_prd);
                    chat_messages.update(|list| {
                        list.pop();
                    });
                    if chat_input.get_untracked().trim().is_empty() {
                        chat_input.set(original_text);
                    }
                    chat_error.set(Some(message.clone()));
                    error.set(Some(message));
                    chat_busy.set(false);
                    set_streaming(streaming, false);
                } else {
                    chat_busy.set(false);
                    // Clearing the streaming marker also re-renders Mermaid once,
                    // now that the document is no longer changing.
                    set_streaming(streaming, false);
                    scroll_to_bottom("prd-chat-scroll");
                    ctx.reload();
                }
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
                        selected_version.set(0);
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

    let has_content = Memo::new(move |_| content.with(|c| !c.trim().is_empty()));

    let outline = move || {
        if streaming.get() {
            return Vec::new();
        }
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
                let selected = selected_version.get() == index;
                view! {
                    <option value=index.to_string() selected=selected>
                        {format!("v{} · {}", version.version, format_date(&version.created_at))}
                    </option>
                }
            })
            .collect_view()
    };

    let on_version_change = move |ev: web_sys::Event| {
        let index = target_value(&ev).parse::<usize>().unwrap_or(0);
        if let Some(version) = versions.get_untracked().get(index) {
            selected_version.set(index);
            editing.set(false);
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
        let not_empty = has_content.get();
        // While streaming the content can still be empty (the model is thinking),
        // so the loading state — not the "no PRD yet" empty state — must win.
        if !not_empty && !streaming.get() {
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
        if !not_empty {
            return view! {
                <div class="center-pad">
                    <Spinner label=strings(lang.get()).prd_generating.to_string()/>
                </div>
            }
            .into_any();
        }
        view! { <MarkdownView content=Signal::derive(move || content.get())/> }.into_any()
    };

    let tasks_pane = {
        let plan_id = plan_id.clone();
        move || {
        let plan_id_board = plan_id.clone();
        let is_generating = generating_tasks.get();
        let current_tasks = tasks.get();
        let current_payload = payload.get();
        let groups = group_tasks(&current_payload, &current_tasks, lang.get());
        if current_tasks.is_empty() && !is_generating {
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
        let total = current_tasks.len();
        let done_total = current_tasks.iter().filter(|t| t.status == "done").count();
        let in_prog_total = current_tasks.iter().filter(|t| t.status == "in_progress").count();
        let pct = if total == 0 { 0 } else { (done_total * 100) / total };
        view! {
            <div class="tasks-tab">
                {is_generating.then(|| view! {
                    <div class="streaming-banner prd-progress">
                        <span class="spinner sm"></span>
                        <span class="prd-progress-pct">{move || format!("{}%", tasks_progress.get())}</span>
                        <span>{move || {
                            let base = strings(lang.get()).tasks_generating;
                            match job.get() {
                                Some(j) if j.total_features > 0 => format!("{base} ({}/{})", j.done_features, j.total_features),
                                _ => base.to_string(),
                            }
                        }}</span>
                        <span class="prd-progress-track">
                            <span style=move || format!("width:{}%", tasks_progress.get())></span>
                        </span>
                    </div>
                })}
                {(!current_tasks.is_empty()).then(move || view! {
                    <div class="tasks-tab-head">
                        <div class="task-progress-strip" style="flex:1 1 260px;margin:0">
                            <div class="task-progress-meta">
                                <strong>{move || fill(&strings(lang.get()).prd_tasks_progress, &[("done", &done_total.to_string()), ("total", &total.to_string())])}</strong>
                                <span class="muted small">
                                    {move || format!("{} · {} {}", format!("{pct}%"), in_prog_total, strings(lang.get()).tasks_status_progress)}
                                </span>
                            </div>
                            <div class="progress-track">
                                <div class="progress-fill" style=format!("width:{pct}%")></div>
                            </div>
                        </div>
                        <button
                            type="button"
                            class="btn ghost sm"
                            on:click=move |_| open_in_new_tab(&format!("/plans/{plan_id_board}/tasks"))
                        >
                            <Icon name="board" size=14/>
                            {move || fill(&strings(lang.get()).prd_open_tasks_tab, &[("count", &total.to_string())])}
                        </button>
                    </div>
                })}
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
                {(is_generating && current_tasks.is_empty()).then(|| view! {
                    <div class="center-pad">
                        <Spinner label=strings(lang.get()).tasks_generating.to_string()/>
                    </div>
                })}
                {groups.into_iter().map(|(heading, items)| {
                    let group_count = items.len();
                    let payload_snapshot = current_payload.clone();
                    view! {
                        <div class="task-group">
                            <div class="task-group-head">
                                <h4>{heading}</h4>
                                <span class="badge subtle">{group_count}</span>
                            </div>
                            <ul class="task-list">
                                {items.into_iter().map(|task| {
                                    let task_for_click = task.clone();
                                    let task_for_todo = task.clone();
                                    let task_for_prog = task.clone();
                                    let task_for_done = task.clone();
                                    let task_for_prompt = task.clone();
                                    let feat_name = resolve_task_feature(&payload_snapshot, &task).map(|(_, n)| n);
                                    let payload_for_prompt = payload_snapshot.clone();
                                    let status = task.status.clone();
                                    let done = status == "done";
                                    let class = if done { "task-item done" } else { "task-item" };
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
                                                            on:click=move |_| set_task_status_optimistic(tasks, &task_for_todo, "todo", error)
                                                        >
                                                            {move || strings(lang.get()).tasks_status_todo}
                                                        </button>
                                                        <button
                                                            type="button"
                                                            class=if status == "in_progress" { "task-status-btn active" } else { "task-status-btn" }
                                                            on:click=move |_| set_task_status_optimistic(tasks, &task_for_prog, "in_progress", error)
                                                        >
                                                            {move || strings(lang.get()).tasks_status_progress}
                                                        </button>
                                                        <button
                                                            type="button"
                                                            class=if status == "done" { "task-status-btn active" } else { "task-status-btn" }
                                                            on:click=move |_| set_task_status_optimistic(tasks, &task_for_done, "done", error)
                                                        >
                                                            {move || strings(lang.get()).tasks_status_done}
                                                        </button>
                                                    </div>
                                                    <button
                                                        type="button"
                                                        class="btn ghost xs task-copy-btn"
                                                        on:click=move |_| {
                                                            let prompt = crate::task_helpers::build_task_prompt(
                                                                &task_for_prompt,
                                                                feat_name.as_deref(),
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
        }
    };

    let tree_pane = move || {
        let current_payload = payload.get();
        let Some(roadmap) = current_payload.plan.roadmap else {
            return view! {
                <p class="empty-note">{move || strings(lang.get()).rm_empty}</p>
            }
            .into_any();
        };
        let current_tasks = tasks.get();
        let seg = view! {
            <div class="seg tree-view-seg">
                <button
                    class=move || if tree_mode.get() == "tree" { "active" } else { "" }
                    on:click=move |_| tree_mode.set("tree".into())
                >
                    <Icon name="tree"/>{move || strings(lang.get()).rm_view_tree}
                </button>
                <button
                    class=move || if tree_mode.get() == "graph" { "active" } else { "" }
                    on:click=move |_| tree_mode.set("graph".into())
                >
                    <Icon name="graph"/>{move || strings(lang.get()).rm_view_graph}
                </button>
            </div>
        };
        if tree_mode.get() == "graph" {
            // Read-only twin of the blueprint step's graph: root on the left,
            // one column per feature, its sub-features stacked to the right.
            let columns = roadmap.features.iter().enumerate().map(|(index, feature)| {
                let children: Vec<&SubFeature> = roadmap.sub_features.iter()
                    .filter(|sub| sub.parent_name == feature.name)
                    .collect();
                let feature_id = current_payload.features.iter()
                    .find(|f| f.name == feature.name && f.parent_id.is_none())
                    .map(|f| f.id.clone());
                let task_count = feature_id
                    .map(|fid| current_tasks.iter().filter(|t| t.feature_id.as_deref() == Some(fid.as_str())).count())
                    .unwrap_or(0);
                let subs = children.iter().enumerate().map(|(sub_index, sub)| view! {
                    <div class="graph-node sub" title=sub.summary.clone()>
                        <span class="node-code">{format!("{}.{}", index + 1, sub_index + 1)}</span>
                        <span>{sub.name.clone()}</span>
                    </div>
                }).collect_view();
                let has_subs = !children.is_empty();
                view! {
                    <div class="graph-column">
                        <div class="graph-node feature">
                            <span class="node-code">{format!("F{}", index + 1)}</span>
                            <div class="graph-node-text">
                                <strong>{feature.name.clone()}</strong>
                                <span class="muted small">{feature.summary.clone()}</span>
                                {(task_count > 0).then(|| view! {
                                    <span class="badge subtle">
                                        {fill(&strings(lang.get()).rm_tasks_badge, &[("count", &task_count.to_string())])}
                                    </span>
                                })}
                            </div>
                        </div>
                        {has_subs.then(|| view! {
                            <div class="graph-sub-stack">{subs}</div>
                        })}
                    </div>
                }
                .into_any()
            }).collect_view();
            let zoom_label = move || match tree_zoom.get() {
                None => strings(lang.get()).diagram_fit.to_string(),
                Some(z) => format!("{}%", (z * 100.0).round() as i32),
            };
            let graph_style = move || match tree_zoom.get() {
                None => String::new(),
                Some(z) => format!("zoom: {z:.2};"),
            };
            return view! {
                {seg}
                <div class=move || if tree_fs.get() { "mermaid-frame is-fullscreen" } else { "mermaid-frame" }>
                    <div class="mermaid-toolbar">
                        <span class="mermaid-badge">{move || strings(lang.get()).rm_view_graph}</span>
                        <div class="mermaid-controls">
                            <button
                                type="button"
                                class="mermaid-btn"
                                title=move || strings(lang.get()).diagram_zoom_out
                                on:click=move |_| tree_zoom.update(|z| {
                                    let cur = z.unwrap_or(1.0);
                                    *z = Some((cur - 0.2).clamp(0.5, 2.5));
                                })
                            >"−"</button>
                            <span class="mermaid-zoom">{zoom_label}</span>
                            <button
                                type="button"
                                class="mermaid-btn"
                                title=move || strings(lang.get()).diagram_zoom_in
                                on:click=move |_| tree_zoom.update(|z| {
                                    let cur = z.unwrap_or(1.0);
                                    *z = Some((cur + 0.2).clamp(0.5, 2.5));
                                })
                            >"+"</button>
                            <button
                                type="button"
                                class=move || if tree_zoom.get().is_none() { "mermaid-btn active" } else { "mermaid-btn" }
                                on:click=move |_| tree_zoom.set(None)
                            >{move || strings(lang.get()).diagram_fit}</button>
                            <button
                                type="button"
                                class="mermaid-btn"
                                on:click=move |_| tree_fs.update(|v| *v = !*v)
                            >
                                {move || if tree_fs.get() {
                                    strings(lang.get()).diagram_exit_fs
                                } else {
                                    strings(lang.get()).diagram_fullscreen
                                }}
                            </button>
                        </div>
                    </div>
                    <div class="graph-viewport">
                        <div class="graph" style=graph_style>
                            <div class="graph-root">
                                <span class="graph-root-label">{roadmap.title.clone()}</span>
                            </div>
                            <div class="graph-columns">{columns}</div>
                        </div>
                    </div>
                </div>
            }
            .into_any();
        }
        view! {
            {seg}
            <div class="tree">
                <div class="tree-root"><span class="tree-root-title">{roadmap.title.clone()}</span></div>
                {roadmap.features.into_iter().enumerate().map(|(index, feature)| {
                    let children: Vec<SubFeature> = roadmap.sub_features.iter()
                        .filter(|sub| sub.parent_name == feature.name)
                        .cloned()
                        .collect();
                    let feature_id = current_payload.features.iter()
                        .find(|f| f.name == feature.name && f.parent_id.is_none())
                        .map(|f| f.id.clone());
                    let task_count = feature_id
                        .map(|fid| current_tasks.iter().filter(|t| t.feature_id.as_deref() == Some(fid.as_str())).count())
                        .unwrap_or(0);
                    view! {
                        <div class="tree-feature static">
                            <div class="tree-feature-head">
                                <span class="f-code">{format!("F{}", index + 1)}</span>
                                <div class="tree-feature-fields">
                                    <strong>{feature.name.clone()}</strong>
                                    <p class="muted small">{feature.summary.clone()}</p>
                                </div>
                                {(task_count > 0).then(|| view! {
                                    <span class="badge subtle">
                                        {fill(&strings(lang.get()).rm_tasks_badge, &[("count", &task_count.to_string())])}
                                    </span>
                                })}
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

    // Each assistant turn edited the PRD, so it carries the version it
    // produced. Linking the message to that version keeps the revision
    // visibly attached to the document instead of reading as loose chat.
    let chat_views = move || {
        let messages = chat_messages.get();
        if messages.is_empty() {
            return view! {
                <p class="empty-note">{move || strings(lang.get()).prd_chat_empty}</p>
            }
            .into_any();
        }
        let version_numbers: Vec<String> = versions
            .get()
            .into_iter()
            .rev()
            .map(|version| version.version.to_string())
            .collect();
        let mut revised = 0usize;
        view! {
            <div class="chat-thread">
                {messages.into_iter().map(|message| {
                    let is_user = message.role == "user";
                    let class = if is_user { "chat-bubble user" } else { "chat-bubble revision" };
                    // Assistant replies consume versions oldest-first, so the
                    // newest reply maps to the newest version.
                    let version = if is_user {
                        None
                    } else {
                        let label = version_numbers.get(revised).cloned();
                        revised += 1;
                        label
                    };
                    view! {
                        <div class=class>
                            <span class="chat-role">
                                {move || if is_user { lang.get().pick("Anda", "You") } else { "KrafPRD AI" }}
                            </span>
                            <p>{message.text()}</p>
                            {version.map(|version| view! {
                                <span class="chat-version">
                                    <Icon name="doc" size=12/>
                                    {move || fill(
                                        &strings(lang.get()).prd_chat_applied,
                                        &[("version", &version)],
                                    )}
                                </span>
                            })}
                        </div>
                    }
                }).collect_view()}
                {chat_busy.get().then(|| view! {
                    <div class="chat-bubble revision busy">
                        <span class="spinner sm"></span>
                        <span>{move || strings(lang.get()).prd_chat_sending}</span>
                        <span class="prd-progress-track">
                            <span style=move || format!("width:{}%", progress.get())></span>
                        </span>
                    </div>
                })}
            </div>
        }
        .into_any()
    };

    view! {
        <div class=move || if chat_open.get() { "prd-layout" } else { "prd-layout chat-closed" }>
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
                            {move || if generating_tasks.get() {
                                view! { <span class="spinner sm"></span> }.into_any()
                            } else {
                                view! { <Icon name="tasks"/> }.into_any()
                            }}
                            {move || format!("{} ({})", strings(lang.get()).nav_step_tasks, tasks.get().len())}
                        </button>
                    </div>

                    <div class="prd-actions">
                        {move || (!versions.get().is_empty()).then(|| {
                            let options = version_options();
                            view! {
                                <div class="version-select">
                                    <span class="muted small">{move || strings(lang.get()).prd_versions}</span>
                                    <select
                                        prop:value=move || selected_version.get().to_string()
                                        on:change=on_version_change
                                    >{options}</select>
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
                            download_text("krafprd-prd.md", &content.get_untracked(), "text/markdown");
                        }>
                            <Icon name="download"/>{move || strings(lang.get()).prd_download}
                        </button>
                        <button
                            class="btn ghost sm"
                            data-testid="export-pdf-btn"
                            on:click=move |_| {
                                let is_premium = store.user.get_untracked().is_some_and(|u| u.is_premium());
                                if is_premium {
                                    pdf_upgrade_open.set(false);
                                    if let Some(window) = web_sys::window() {
                                        let _ = window.print();
                                    }
                                } else {
                                    pdf_upgrade_open.set(true);
                                }
                            }
                        >
                            <Icon name="printer"/>{move || strings(lang.get()).prd_export_pdf}
                        </button>
                        <button
                            class="btn ghost sm"
                            disabled=move || streaming.get() || chat_busy.get()
                            on:click=move |_| {
                                if editing.get_untracked() {
                                    save_version.run(());
                                } else {
                                    draft.set(content.get_untracked());
                                    editing.set(true);
                                }
                            }
                        >
                            <Icon name="pencil"/>
                            {move || if editing.get() {
                                strings(lang.get()).prd_save_version.to_string()
                            } else {
                                strings(lang.get()).prd_edit.to_string()
                            }}
                        </button>
                        <button
                            class="btn ghost sm"
                            on:click=move |_| generate_prd.run(())
                            disabled=move || streaming.get() || chat_busy.get()
                        >
                            <Icon name="refresh"/>{move || strings(lang.get()).prd_regenerate}
                        </button>
                        <button
                            class=move || if chat_open.get() { "btn ghost sm active" } else { "btn ghost sm" }
                            on:click=move |_| chat_open.update(|open| *open = !*open)
                            aria-expanded=move || if chat_open.get() { "true" } else { "false" }
                        >
                            <Icon name="message"/>
                            {move || if chat_open.get() {
                                strings(lang.get()).prd_chat_hide
                            } else {
                                strings(lang.get()).prd_chat_show
                            }}
                        </button>
                    </div>
                </div>

                {move || {
                    let show_quota = quota_locked.get();
                    let show_pdf_upgrade = pdf_upgrade_open.get() && !store.user.get().is_some_and(|u| u.is_premium());
                    (show_quota || show_pdf_upgrade).then(|| {
                        let is_pdf = !show_quota && show_pdf_upgrade;
                        let title = move || if is_pdf {
                            strings(lang.get()).prd_pdf_upgrade_title
                        } else {
                            strings(lang.get()).prd_quota_lock_title
                        };
                        let body = move || if is_pdf {
                            strings(lang.get()).prd_pdf_upgrade_body
                        } else {
                            strings(lang.get()).prd_quota_lock_body
                        };
                        view! {
                            <div
                                class=if is_pdf { "quota-lock-card pdf-upgrade-card" } else { "quota-lock-card" }
                                role="region"
                                aria-label=title
                            >
                                <div class="quota-lock-copy">
                                    <strong>{title}</strong>
                                    <p class="muted small">{body}</p>
                                </div>
                                <div class="quota-lock-actions">
                                    <button
                                        type="button"
                                        class="btn primary sm"
                                        disabled=move || upgrade_busy.get()
                                        on:click=move |_| {
                                            if store.user.get_untracked().is_none() {
                                                store.auth_open.set(true);
                                                return;
                                            }
                                            crate::components::start_subscription_checkout(store, upgrade_busy);
                                        }
                                    >
                                        <Icon name="sparkles" size=15/>
                                        {move || if upgrade_busy.get() {
                                            strings(lang.get()).common_loading
                                        } else {
                                            strings(lang.get()).dash_upgrade_cta
                                        }}
                                    </button>
                                    <a class="btn ghost sm" href="/dashboard">
                                        {move || strings(lang.get()).nav_dashboard}
                                    </a>
                                    {is_pdf.then(|| view! {
                                        <button
                                            type="button"
                                            class="icon-btn sm"
                                            aria-label=move || strings(lang.get()).common_close
                                            on:click=move |_| pdf_upgrade_open.set(false)
                                        >
                                            <Icon name="x" size=14/>
                                        </button>
                                    })}
                                </div>
                            </div>
                        }
                    })
                }}

                {move || error.get().map(|message| view! { <ErrorAlert message=message/> })}

                {move || {
                    let show = !streaming.get()
                        && !chat_busy.get()
                        && !editing.get()
                        && looks_truncated_prd(&content.get());
                    show.then(|| view! {
                        <div class="truncate-banner">
                            <div class="truncate-copy">
                                <Icon name="alert"/>
                                <span>{move || strings(lang.get()).prd_truncated_banner}</span>
                            </div>
                            <button
                                type="button"
                                class="btn primary sm"
                                on:click=move |_| continue_prd.run(())
                            >
                                {move || strings(lang.get()).prd_continue}
                            </button>
                        </div>
                    })
                }}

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
                                    <div class="streaming-banner prd-progress">
                                        <span class="spinner sm"></span>
                                        <span class="prd-progress-pct">{move || format!("{}%", progress.get())}</span>
                                        <span>{move || if chat_busy.get() {
                                            strings(lang.get()).prd_chat_sending
                                        } else {
                                            strings(lang.get()).prd_generating
                                        }}</span>
                                        <span class="prd-progress-track">
                                            <span style=move || format!("width:{}%", progress.get())></span>
                                        </span>
                                    </div>
                                })}
                                {move || (!streaming.get()).then(|| error.get().map(|message| view! {
                                    <div class="streaming-banner error">
                                        <Icon name="alert"/>
                                        <span>{message}</span>
                                    </div>
                                }))}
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
                    <button
                        class="btn primary"
                        on:click=move |_| generate_tasks.run(())
                        disabled=move || generating_tasks.get() || streaming.get() || chat_busy.get()
                    >
                        {move || if generating_tasks.get() {
                            view! { <span class="spinner sm"></span> }.into_any()
                        } else {
                            view! { <Icon name="tasks"/> }.into_any()
                        }}
                        {move || if generating_tasks.get() {
                            strings(lang.get()).prd_generating_tasks.to_string()
                        } else {
                            strings(lang.get()).prd_generate_tasks.to_string()
                        }}
                    </button>
                </div>
            </div>

            <aside
                class="chat-rail"
                style:display=move || if chat_open.get() { "" } else { "none" }
            >
                <div class="chat-head">
                    <div class="chat-head-top">
                        <h3>{move || strings(lang.get()).prd_chat_title}</h3>
                        <button
                            type="button"
                            class="icon-btn sm"
                            title=move || strings(lang.get()).prd_chat_hide
                            aria-label=move || strings(lang.get()).prd_chat_hide
                            on:click=move |_| chat_open.set(false)
                        >
                            <Icon name="x" size=14/>
                        </button>
                    </div>
                    <p class="muted small">{move || strings(lang.get()).prd_chat_subtitle}</p>
                    <div class="chat-target">
                        <Icon name="doc" size=13/>
                        <span class="chat-target-label">{move || strings(lang.get()).prd_chat_target_label}</span>
                        <strong class="chat-target-title" title=move || payload.get().plan.display_title()>{move || {
                            let title = payload.get().plan.display_title();
                            if title.is_empty() { "PRD".to_string() } else { title }
                        }}</strong>
                    </div>
                    <div class="chat-suggestions">
                        <button
                            type="button"
                            disabled=move || chat_busy.get() || streaming.get()
                            on:click=move |_| chat_input.set(
                                strings(lang.get_untracked()).prd_chat_suggest_security.to_string()
                            )
                        >{move || strings(lang.get()).prd_chat_suggest_security}</button>
                        <button
                            type="button"
                            disabled=move || chat_busy.get() || streaming.get()
                            on:click=move |_| chat_input.set(
                                strings(lang.get_untracked()).prd_chat_suggest_flow.to_string()
                            )
                        >{move || strings(lang.get()).prd_chat_suggest_flow}</button>
                    </div>
                </div>

                <div class="chat-scroll" id="prd-chat-scroll">
                    {chat_views}
                </div>

                {move || chat_error.get().map(|message| view! {
                    <div class="chat-error" role="alert">
                        <Icon name="alert" size=14/>
                        <span>{message}</span>
                    </div>
                })}

                <div class="chat-input">
                    <textarea
                        rows="3"
                        placeholder=move || strings(lang.get()).prd_chat_placeholder
                        disabled=move || chat_busy.get() || streaming.get()
                        prop:value=move || chat_input.get()
                        on:input=move |ev| chat_input.set(target_value(&ev))
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            if ev.key() == "Enter" && !ev.shift_key() && !ev.is_composing() {
                                ev.prevent_default();
                                send_chat.run(());
                            }
                        }
                    ></textarea>
                    <button
                        type="button"
                        class="btn primary"
                        aria-label=move || lang.get().pick("Hantar", "Send")
                        on:click=move |_| send_chat.run(())
                        disabled=move || chat_busy.get() || streaming.get() || chat_input.get().trim().is_empty()
                    >
                        <Icon name="send"/>
                    </button>
                </div>
            </aside>
            {move || (!chat_open.get()).then(|| view! {
                <button
                    type="button"
                    class="chat-fab btn primary sm"
                    on:click=move |_| chat_open.set(true)
                >
                    <Icon name="message" size=15/>
                    {move || strings(lang.get()).prd_chat_show}
                </button>
            })}
        </div>
    }
}

// Section count of the PRD template (`## 1.` … `## 13.`).
const PRD_SECTIONS: usize = 13;

/// Percentage of the PRD template already streamed, from the highest
/// `## <n>.` heading anywhere in a partially-received document. Never
/// reports 100: the closing sections are short and arriving section 13 is
/// not the same as a finished document.
fn prd_progress(text: &str) -> u32 {
    let mut highest = 0usize;
    for line in text.lines() {
        let line = line.trim_start();
        let Some(rest) = line.strip_prefix("## ") else {
            continue;
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if let Ok(n) = digits.parse::<usize>() {
            highest = highest.max(n.min(PRD_SECTIONS));
        }
    }
    ((highest * 100) / PRD_SECTIONS).min(95) as u32
}


#[cfg(test)]
mod tests {
    use super::prd_progress;

    #[test]
    fn progress_follows_highest_section_and_never_finishes_early() {
        assert_eq!(prd_progress(""), 0);
        assert_eq!(prd_progress("# PRD\n\nSome prose."), 0);
        assert_eq!(prd_progress("## 1. Overview\n"), 7);
        // Sub-headings and prose must not be mistaken for a section.
        assert_eq!(prd_progress("## 6. Functional\n### 6.1 Actor\n- 13. not a heading\n"), 46);
        assert_eq!(prd_progress("## 12. Open Questions\n## 13. Glossary\n"), 95);
        // Out-of-order output takes the highest section seen.
        assert_eq!(prd_progress("## 9. NFR\n## 3. Users\n"), 69);
    }
}
