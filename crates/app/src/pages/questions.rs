use leptos::prelude::*;
use krafprd_markdown::render_inline;
use serde_json::{json, Value};

use crate::components::*;
use crate::i18n::{category_label, fill, strings};
use crate::icons::Icon;
use crate::pages::wizard::{save_and_goto, use_plan, StepperFooter};
use crate::store::use_store;
use crate::utils::*;

#[component]
pub fn QuestionsStep() -> impl IntoView {
    let store = use_store();
    let ctx = use_plan();
    let payload = ctx.payload;
    let lang = ctx.lang;
    let plan_id = ctx.plan_id.clone();

    let initial_payload = payload.get_untracked();
    let initial_qa = initial_payload.plan.question_answers;
    let answers = RwSignal::new(initial_qa.answers.clone());
    let questions = RwSignal::new(initial_qa.questions.clone());
    let attachments = RwSignal::new(initial_payload.attachments.clone());
    let rag_meta = RwSignal::new(Option::<crate::types::RagMeta>::None);
    let generating = RwSignal::new(false);
    let following_up = RwSignal::new(false);
    let searching_web = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);

    // Load RAG status if questions already exist, or generate RAG-grounded discovery questions on first visit.
    Effect::new({
        let plan_id = plan_id.clone();
        move |_| {
            if !questions.get_untracked().is_empty() {
                if rag_meta.get_untracked().is_none() {
                    let plan_id_rag = plan_id.clone();
                    leptos::task::spawn_local(async move {
                        if let Ok(meta) = crate::api::get_plan_rag(&plan_id_rag).await {
                            rag_meta.set(Some(meta));
                        }
                    });
                }
                return;
            }
            if generating.get_untracked() {
                return;
            }
            if !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            generating.set(true);
            leptos::task::spawn_local(async move {
                match crate::api::generate_questions_with_mode(&plan_id, &byom, false).await {
                    Ok((list, meta)) => {
                        questions.set(list);
                        if meta.is_some() {
                            rag_meta.set(meta);
                        }
                    }
                    Err(message) => error.set(Some(message)),
                }
                generating.set(false);
            });
        }
    });

    let persist = {
        let plan_id = plan_id.clone();
        move || {
            let plan_id = plan_id.clone();
            let list = questions.get_untracked();
            let map = answers.get_untracked();
            saving.set(true);
            leptos::task::spawn_local(async move {
                let body = json!({ "questionAnswers": { "questions": list, "answers": map } });
                let _ = crate::api::update_plan(&plan_id, &body).await;
                saving.set(false);
            });
        }
    };

    let regenerate = {
        let plan_id = plan_id.clone();
        move |_| {
            if generating.get_untracked() || following_up.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            generating.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::generate_questions_with_mode(&plan_id, &byom, false).await {
                    Ok((list, meta)) => {
                        questions.set(list);
                        answers.set(Default::default());
                        if meta.is_some() {
                            rag_meta.set(meta);
                        }
                    }
                    Err(message) => error.set(Some(message)),
                }
                generating.set(false);
            });
        }
    };

    let generate_followup = {
        let plan_id = plan_id.clone();
        move |_| {
            if generating.get_untracked() || following_up.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            let cur_q = questions.get_untracked();
            let cur_a = answers.get_untracked();
            following_up.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                let body = json!({ "questionAnswers": { "questions": cur_q, "answers": cur_a } });
                let _ = crate::api::update_plan(&plan_id, &body).await;
                match crate::api::generate_questions_with_mode(&plan_id, &byom, true).await {
                    Ok((list, meta)) => {
                        questions.set(list);
                        if meta.is_some() {
                            rag_meta.set(meta);
                        }
                    }
                    Err(message) => error.set(Some(message)),
                }
                following_up.set(false);
            });
        }
    };

    let on_search_web = {
        let plan_id = plan_id.clone();
        move |_| {
            if searching_web.get_untracked() || generating.get_untracked() {
                return;
            }
            let plan_id = plan_id.clone();
            searching_web.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::refresh_plan_web_rag(&plan_id).await {
                    Ok(meta) => {
                        rag_meta.set(Some(meta));
                        store.notify(strings(store.lang.get_untracked()).q_rag_web_done);
                    }
                    Err(msg) => error.set(Some(msg)),
                }
                searching_web.set(false);
            });
        }
    };

    let on_attach_rag = {
        let plan_id = plan_id.clone();
        move |ev: web_sys::Event| {
            let Some(file) = file_input_element(&ev) else {
                return;
            };
            if file.size() > 512_000.0 {
                store.notify(strings(store.lang.get_untracked()).home_attach_too_large);
                return;
            }
            let fname = file.name();
            let mime = file.type_();
            let mime = if mime.is_empty() {
                "text/markdown".to_string()
            } else {
                mime
            };
            let plan_id = plan_id.clone();
            leptos::task::spawn_local(async move {
                if let Some(text) = read_file_as_text(file).await {
                    match crate::api::upload_attachment(&plan_id, &fname, &mime, &text).await {
                        Ok(att) => {
                            attachments.update(|list| list.push(att));
                            if let Ok(meta) = crate::api::get_plan_rag(&plan_id).await {
                                rag_meta.set(Some(meta));
                            }
                            store.notify(strings(store.lang.get_untracked()).q_rag_attached);
                        }
                        Err(msg) => error.set(Some(msg)),
                    }
                }
            });
        }
    };

    let set_text = {
        let persist = persist.clone();
        move |id: String, value: String, should_persist: bool| {
            answers.update(|map| {
                map.insert(id, Value::String(value));
            });
            if should_persist {
                persist();
            }
        }
    };

    let toggle = {
        let persist = persist.clone();
        move |id: String, option: String, multi: bool| {
            answers.update(|map| {
                if multi {
                    let mut current = map
                        .get(&id)
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    if current.iter().any(|item| item.as_str() == Some(option.as_str())) {
                        current.retain(|item| item.as_str() != Some(option.as_str()));
                    } else {
                        current.push(Value::String(option.clone()));
                    }
                    map.insert(id, Value::Array(current));
                } else {
                    map.insert(id, Value::String(option.clone()));
                }
            });
            persist();
        }
    };

    let answered_count = Memo::new(move |_| {
        let map = answers.get();
        map.keys().filter(|id| answered(&map, id)).count()
    });

    let on_next = {
        let ctx = ctx.clone();
        move |_| {
            let next_step = payload.get_untracked().plan.step.max(3);
            save_and_goto(
                &ctx,
                json!({
                    "step": next_step,
                    "questionAnswers": {
                        "questions": questions.get_untracked(),
                        "answers": answers.get_untracked(),
                    }
                }),
                3,
            );
        }
    };

    let question_list = move || {
        let cards: Vec<AnyView> = questions
            .get()
            .into_iter()
            .enumerate()
            .map(|(index, question)| {
                let qid = question.id.clone();
                let multi = question.kind == "multi_choice";
                let is_choice = multi || question.kind == "single_choice";
                let cat_raw = question.category.clone();
                let options = question.options.clone().unwrap_or_default();
                let qid_skip = qid.clone();
                let qid_is_skipped = qid.clone();
                let is_skipped = Signal::derive(move || {
                    answers
                        .get()
                        .get(&qid_is_skipped)
                        .and_then(Value::as_str)
                        == Some("__skipped")
                });

                let body: AnyView = if is_choice {
                    let custom_prefix = "__custom:";
                    let qid_custom = qid.clone();
                    let qid_custom_show = qid.clone();
                    let qid_custom_val = qid.clone();
                    let persist_custom = persist.clone();
                    let persist_custom_input = persist.clone();

                    let custom_active = Signal::derive(move || match answers.get().get(&qid_custom_show) {
                        Some(Value::Array(items)) => items
                            .iter()
                            .any(|item| item.as_str().map(|s| s.starts_with(custom_prefix)).unwrap_or(false)),
                        Some(Value::String(v)) => v.starts_with(custom_prefix),
                        _ => false,
                    });

                    let buttons: Vec<AnyView> = options
                        .into_iter()
                        .map(|option| {
                            let toggle = toggle.clone();
                            let qid = qid.clone();
                            let click_option = option.clone();
                            let flag_option = option.clone();
                            let qid_active = qid.clone();
                            let active = Signal::derive(move || match answers.get().get(&qid_active) {
                                Some(Value::Array(items)) => {
                                    items.iter().any(|item| item.as_str() == Some(flag_option.as_str()))
                                }
                                Some(Value::String(value)) => value == &flag_option,
                                _ => false,
                            });
                            view! {
                                <button
                                    class=move || if active.get() { "choice active" } else { "choice" }
                                    role=if multi { "checkbox" } else { "radio" }
                                    aria-checked=move || active.get().to_string()
                                    on:click={
                                        let qid = qid.clone();
                                        let click_option = click_option.clone();
                                        move |_| toggle(qid.clone(), click_option.clone(), multi)
                                    }
                                >
                                    <span class=if multi { "choice-mark square" } else { "choice-mark" }>
                                        {move || active.get().then(|| view! { <Icon name="check" size=12/> })}
                                    </span>
                                    <span class="choice-label">{option}</span>
                                </button>
                            }
                            .into_any()
                        })
                        .collect();

                    let toggle_custom = move |_| {
                        answers.update(|map| {
                            if multi {
                                let mut current = map
                                    .get(&qid_custom)
                                    .and_then(Value::as_array)
                                    .cloned()
                                    .unwrap_or_default();
                                if current
                                    .iter()
                                    .any(|i| i.as_str().map(|s| s.starts_with(custom_prefix)).unwrap_or(false))
                                {
                                    current.retain(|i| {
                                        !i.as_str().map(|s| s.starts_with(custom_prefix)).unwrap_or(false)
                                    });
                                } else {
                                    current.push(Value::String(custom_prefix.to_string()));
                                }
                                map.insert(qid_custom.clone(), Value::Array(current));
                            } else {
                                let already = map
                                    .get(&qid_custom)
                                    .and_then(Value::as_str)
                                    .map(|s| s.starts_with(custom_prefix))
                                    .unwrap_or(false);
                                if already {
                                    map.remove(&qid_custom);
                                } else {
                                    map.insert(qid_custom.clone(), Value::String(custom_prefix.to_string()));
                                }
                            }
                        });
                        persist_custom();
                    };

                    let qid_custom_edit = qid.clone();
                    let update_custom = move |val: String, do_save: bool| {
                        let encoded = format!("{custom_prefix}{val}");
                        answers.update(|map| {
                            if multi {
                                let mut current = map
                                    .get(&qid_custom_edit)
                                    .and_then(Value::as_array)
                                    .cloned()
                                    .unwrap_or_default();
                                current.retain(|i| {
                                    !i.as_str().map(|s| s.starts_with(custom_prefix)).unwrap_or(false)
                                });
                                current.push(Value::String(encoded));
                                map.insert(qid_custom_edit.clone(), Value::Array(current));
                            } else {
                                map.insert(qid_custom_edit.clone(), Value::String(encoded));
                            }
                        });
                        if do_save {
                            persist_custom_input();
                        }
                    };
                    let update_custom_blur = update_custom.clone();

                    view! {
                        <div class="choice-stack">
                            {multi.then(|| view! {
                                <span class="choice-hint">{move || strings(lang.get()).q_multi_hint}</span>
                            })}
                            <div class="choice-row">
                                {buttons}
                                <button
                                    class=move || if custom_active.get() { "choice dashed active" } else { "choice dashed" }
                                    role=if multi { "checkbox" } else { "radio" }
                                    aria-checked=move || custom_active.get().to_string()
                                    on:click=toggle_custom
                                >
                                    <span class=if multi { "choice-mark square" } else { "choice-mark" }>
                                        {move || custom_active.get().then(|| view! { <Icon name="check" size=12/> })}
                                    </span>
                                    <span class="choice-label">{move || strings(lang.get()).q_other}</span>
                                </button>
                            </div>
                            {move || custom_active.get().then(|| {
                                let qid_val = qid_custom_val.clone();
                                let update_input = update_custom.clone();
                                let update_change = update_custom_blur.clone();
                                view! {
                                    <input
                                        class="qa-input custom-choice-input"
                                        placeholder=move || strings(lang.get()).q_other_placeholder
                                        prop:value=move || {
                                            match answers.get().get(&qid_val) {
                                                Some(Value::Array(items)) => items
                                                    .iter()
                                                    .filter_map(Value::as_str)
                                                    .find_map(|s| s.strip_prefix(custom_prefix))
                                                    .unwrap_or("")
                                                    .to_string(),
                                                Some(Value::String(v)) => v.strip_prefix(custom_prefix).unwrap_or("").to_string(),
                                                _ => String::new(),
                                            }
                                        }
                                        on:input=move |ev| update_input(target_value(&ev), false)
                                        on:change=move |ev| update_change(target_value(&ev), true)
                                    />
                                }
                            })}
                        </div>
                    }
                    .into_any()
                } else {
                    let qid = qid.clone();
                    let qid_value = qid.clone();
                    let qid_input = qid.clone();
                    let set_text_input = set_text.clone();
                    let set_text_change = set_text.clone();
                    view! {
                        <textarea
                            class="qa-input"
                            rows="2"
                            placeholder=move || strings(lang.get()).q_text_placeholder
                            prop:value=move || {
                                answers.get().get(&qid_value)
                                    .and_then(|value| value.as_str())
                                    .filter(|s| *s != "__skipped")
                                    .map(str::to_string)
                                    .unwrap_or_default()
                            }
                            on:input=move |ev| set_text_input(qid_input.clone(), target_value(&ev), false)
                            on:change=move |ev| set_text_change(qid.clone(), target_value(&ev), true)
                        ></textarea>
                    }
                    .into_any()
                };

                let required = question.required;
                view! {
                    <div class=move || if is_skipped.get() { "question-card skipped" } else { "question-card" }>
                        <div class="question-head">
                            <span class="q-index">{index + 1}</span>
                            <div class="question-meta">
                                <div class="question-badges">
                                    <span class="badge subtle">{move || category_label(lang.get(), cat_raw.as_deref())}</span>
                                    {required.then(|| view! {
                                        <span class="badge">{move || strings(lang.get()).q_required}</span>
                                    })}
                                    {move || is_skipped.get().then(|| view! {
                                        <span class="badge subtle">{strings(lang.get()).q_skipped}</span>
                                    })}
                                </div>
                                <p class="question-text">{question.question.clone()}</p>
                                {question.rationale.clone().map(|rationale| view! {
                                    <p class="question-rationale" inner_html=render_inline(&rationale)></p>
                                })}
                            </div>
                        </div>
                        <div style:display=move || if is_skipped.get() { "none" } else { "" }>
                            {body}
                        </div>
                        <div class="step-utility question-foot">
                            <span></span>
                            <button class="link subtle" on:click={
                                let qid = qid_skip.clone();
                                let set_text = set_text.clone();
                                move |_| {
                                    let skipped_now = answers
                                        .get_untracked()
                                        .get(&qid)
                                        .and_then(Value::as_str)
                                        == Some("__skipped");
                                    set_text(
                                        qid.clone(),
                                        if skipped_now { String::new() } else { "__skipped".to_string() },
                                        true,
                                    );
                                }
                            }>
                                {move || if is_skipped.get() {
                                    strings(lang.get()).q_answer
                                } else {
                                    strings(lang.get()).q_skip
                                }}
                            </button>
                        </div>
                    </div>
                }
                .into_any()
            })
            .collect();
        cards.into_view()
    };

    let progress_pct = move || {
        let total = questions.get().len();
        if total == 0 {
            0
        } else {
            ((answered_count.get() * 100) / total).min(100)
        }
    };

    view! {
        <div class="step-page">
            <div class="step-header-row">
                <SectionHeader
                    title=Signal::derive(move || strings(lang.get()).q_title.to_string())
                    subtitle=Signal::derive(move || strings(lang.get()).q_subtitle.to_string())
                />
                <Show when=move || !questions.get().is_empty()>
                    <div class="q-progress-box">
                        <span class="badge">
                            {move || format!("{} / {}", answered_count.get(), questions.get().len())}
                        </span>
                        <div class="progress-track">
                            <div class="progress-fill" style=move || format!("width:{}%", progress_pct())></div>
                        </div>
                    </div>
                </Show>
            </div>

            <div class="rag-context-bar">
                <div class="rag-context-top">
                    <div class="rag-context-meta">
                        <span class="badge">
                            {move || {
                                let has_web = rag_meta
                                    .get()
                                    .map(|m| !m.web_sources.is_empty())
                                    .unwrap_or(false)
                                    && attachments.get().is_empty();
                                if has_web {
                                    view! {
                                        <Icon name="search" size=13/>
                                        <span>{strings(lang.get()).q_rag_web_badge}</span>
                                    }
                                    .into_any()
                                } else {
                                    view! {
                                        <Icon name="database" size=13/>
                                        <span>{strings(lang.get()).q_rag_badge}</span>
                                    }
                                    .into_any()
                                }
                            }}
                        </span>
                        {move || rag_meta.get().and_then(|meta| {
                            meta.detected_domains.first().cloned().map(|dom| view! {
                                <span class="badge subtle">{dom}</span>
                            })
                        })}
                        <span class="muted small">
                            {move || {
                                let no_att = attachments.get().is_empty();
                                let web_cnt = rag_meta
                                    .get()
                                    .map(|m| m.web_sources.len())
                                    .unwrap_or(0);
                                if no_att && (generating.get() || searching_web.get()) && web_cnt == 0 {
                                    strings(lang.get()).q_rag_web_searching.to_string()
                                } else if no_att && web_cnt > 0 {
                                    fill(
                                        strings(lang.get()).q_rag_web_found,
                                        &[("count", &web_cnt.to_string())],
                                    )
                                } else {
                                    strings(lang.get()).q_rag_hint.to_string()
                                }
                            }}
                        </span>
                    </div>
                    <div class="rag-context-actions">
                        <button
                            type="button"
                            class="btn ghost sm"
                            disabled=move || searching_web.get() || generating.get()
                            on:click=on_search_web
                        >
                            {move || if searching_web.get() {
                                view! { <span class="spinner sm"></span> }.into_any()
                            } else {
                                view! { <Icon name="search" size=13/> }.into_any()
                            }}
                            <span>
                                {move || if searching_web.get() {
                                    strings(lang.get()).q_rag_web_busy
                                } else {
                                    strings(lang.get()).q_rag_web_btn
                                }}
                            </span>
                        </button>
                        <label class="btn ghost sm rag-upload-label">
                            <Icon name="paperclip" size=14/>
                            <span>{move || strings(lang.get()).q_rag_attach}</span>
                            <input
                                type="file"
                                accept=".md,.txt,.markdown,.json,.csv,text/plain"
                                class="hidden-file"
                                on:change=on_attach_rag
                            />
                        </label>
                    </div>
                </div>

                {move || {
                    let cur_att = attachments.get();
                    let web_list = rag_meta
                        .get()
                        .map(|m| m.web_sources)
                        .unwrap_or_default();
                    let show_web = cur_att.is_empty() && !web_list.is_empty();
                    if cur_att.is_empty() && !show_web {
                        return ().into_any();
                    }
                    view! {
                        <div class="rag-source-strip">
                            {cur_att.into_iter().map(|att| {
                                let att_id = att.id.clone();
                                let pid = plan_id.clone();
                                view! {
                                    <span class="rag-att-chip">
                                        <Icon name="paperclip" size=12/>
                                        <span>{att.file_name}</span>
                                        <button
                                            type="button"
                                            class="rag-att-remove"
                                            on:click=move |_| {
                                                let pid = pid.clone();
                                                let aid = att_id.clone();
                                                leptos::task::spawn_local(async move {
                                                    if crate::api::remove_attachment(&pid, &aid).await.is_ok() {
                                                        attachments.update(|list| list.retain(|x| x.id != aid));
                                                        if let Ok(meta) = crate::api::get_plan_rag(&pid).await {
                                                            rag_meta.set(Some(meta));
                                                        }
                                                    }
                                                });
                                            }
                                        >
                                            <Icon name="x" size=11/>
                                        </button>
                                    </span>
                                }
                            }).collect_view()}
                            {show_web.then(|| web_list.into_iter().take(5).map(|src| {
                                let safe_href = if src.url.starts_with("https://") || src.url.starts_with("http://") {
                                    src.url
                                } else {
                                    "#".to_string()
                                };
                                view! {
                                    <a
                                        class="rag-web-chip"
                                        href=safe_href
                                        target="_blank"
                                        rel="noopener noreferrer"
                                        title=src.snippet
                                    >
                                        <span class="rag-web-provider">{src.provider}</span>
                                        <span class="rag-web-title">{src.title}</span>
                                        <Icon name="external" size=11/>
                                    </a>
                                }
                            }).collect_view())}
                        </div>
                    }
                    .into_any()
                }}
            </div>

            {move || generating.get().then(|| view! {
                <div class="card center-pad">
                    <Spinner label=strings(store.lang.get()).q_loading.to_string()/>
                </div>
            })}

            {
                let regenerate_empty = regenerate.clone();
                move || (!generating.get() && questions.get().is_empty()).then(|| view! {
                    <div class="card center-pad">
                        <Icon name="sparkles" size=22/>
                        <p>{strings(lang.get()).q_empty}</p>
                        <button class="btn primary sm" on:click=regenerate_empty.clone()>
                            <Icon name="refresh"/>
                            {strings(lang.get()).q_retry}
                        </button>
                    </div>
                })
            }

            {move || error.get().map(|message| view! {
                <div class="alert error">
                    <Icon name="alert"/>
                    <div class="alert-body">
                        <p>{message}</p>
                        <button class="link" on:click=move |_| store.drawer_open.set(true)>
                            {strings(store.lang.get()).q_error_byom}
                        </button>
                    </div>
                </div>
            })}

            <Show when=move || !generating.get() && !questions.get().is_empty()>
                <div class="question-list">{question_list()}</div>
            </Show>

            <div class="step-utility">
                <div class="toolbar-right">
                    <button
                        class="btn ghost sm"
                        on:click=regenerate
                        disabled=move || generating.get() || following_up.get()
                    >
                        <Icon name="refresh"/>
                        {move || if generating.get() {
                            strings(store.lang.get()).q_regenerating.to_string()
                        } else {
                            strings(store.lang.get()).q_regenerate.to_string()
                        }}
                    </button>
                    <Show when=move || !questions.get().is_empty()>
                        <button
                            class="btn ghost sm"
                            on:click=generate_followup.clone()
                            disabled=move || generating.get() || following_up.get()
                        >
                            {move || if following_up.get() {
                                view! { <span class="spinner sm"></span> }.into_any()
                            } else {
                                view! { <Icon name="sparkles" size=14/> }.into_any()
                            }}
                            {move || if following_up.get() {
                                strings(store.lang.get()).q_followup_busy.to_string()
                            } else {
                                strings(store.lang.get()).q_followup.to_string()
                            }}
                        </button>
                    </Show>
                </div>
                <span class="muted small q-count">
                    {move || if saving.get() {
                        strings(store.lang.get()).q_saving.to_string()
                    } else {
                        format!("{} / {}", answered_count.get(), questions.get().len())
                    }}
                </span>
            </div>

            <StepperFooter
                next_label=Signal::derive(move || strings(store.lang.get()).q_next.to_string())
                on_next=Callback::new(on_next)
                busy=Signal::derive(move || generating.get() || following_up.get())
                disabled=Signal::derive(move || questions.get().is_empty() || generating.get() || following_up.get())
            />
        </div>
    }
}

fn answered(answers: &std::collections::HashMap<String, Value>, id: &str) -> bool {
    let valid_str = |s: &str| {
        let t = s.trim();
        if t.is_empty() || t == "__skipped" {
            return false;
        }
        if let Some(custom) = t.strip_prefix("__custom:") {
            return !custom.trim().is_empty();
        }
        true
    };
    match answers.get(id) {
        Some(Value::String(text)) => valid_str(text),
        Some(Value::Array(items)) => items
            .iter()
            .any(|item| item.as_str().map(valid_str).unwrap_or(true)),
        Some(Value::Null) | None => false,
        _ => true,
    }
}
