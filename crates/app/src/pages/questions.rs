use leptos::prelude::*;
use serde_json::{json, Value};

use crate::components::*;
use crate::i18n::{category_label, strings};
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

    let initial_qa = payload.get_untracked().plan.question_answers;
    let answers = RwSignal::new(initial_qa.answers.clone());
    let questions = RwSignal::new(initial_qa.questions.clone());
    let generating = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);

    // Load or generate discovery questions on first visit.
    Effect::new({
        let plan_id = plan_id.clone();
        move |_| {
            if !questions.get_untracked().is_empty() || generating.get_untracked() {
                return;
            }
            if !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.byom.get_untracked();
            generating.set(true);
            leptos::task::spawn_local(async move {
                match crate::api::generate_questions(&plan_id, &byom).await {
                    Ok(list) => questions.set(list),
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
            if generating.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.byom.get_untracked();
            generating.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::generate_questions(&plan_id, &byom).await {
                    Ok(list) => {
                        questions.set(list);
                        answers.set(Default::default());
                    }
                    Err(message) => error.set(Some(message)),
                }
                generating.set(false);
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
                                    on:click={
                                        let qid = qid.clone();
                                        let click_option = click_option.clone();
                                        move |_| toggle(qid.clone(), click_option.clone(), multi)
                                    }
                                >
                                    {move || active.get().then(|| view! { <Icon name="check" size=13/> })}
                                    <span>{option}</span>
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
                            <div class="choice-row">
                                {multi.then(|| view! {
                                    <span class="muted small">{move || strings(lang.get()).q_multi_hint}</span>
                                })}
                                {buttons}
                                <button
                                    class=move || if custom_active.get() { "choice dashed active" } else { "choice dashed" }
                                    on:click=toggle_custom
                                >
                                    {move || strings(lang.get()).q_other}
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
                                    <p class="question-rationale">{rationale}</p>
                                })}
                            </div>
                        </div>
                        <div style:display=move || if is_skipped.get() { "none" } else { "" }>
                            {body}
                        </div>
                        <div class="step-utility">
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

            {move || generating.get().then(|| view! {
                <div class="card center-pad">
                    <Spinner label=strings(store.lang.get()).q_loading.to_string()/>
                </div>
            })}

            {move || error.get().map(|message| view! {
                <p class="alert error"><Icon name="alert"/>" "{message}</p>
            })}

            <Show when=move || !generating.get() && !questions.get().is_empty()>
                <div class="question-list">{question_list()}</div>
            </Show>

            <div class="step-utility">
                <button class="btn ghost sm" on:click=regenerate disabled=move || generating.get()>
                    <Icon name="refresh"/>
                    {move || if generating.get() {
                        strings(store.lang.get()).q_regenerating.to_string()
                    } else {
                        strings(store.lang.get()).q_regenerate.to_string()
                    }}
                </button>
                <span class="muted small">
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
                busy=Signal::derive(move || generating.get())
                disabled=Signal::derive(move || questions.get().is_empty() || generating.get())
            />
        </div>
    }
}

fn answered(answers: &std::collections::HashMap<String, Value>, id: &str) -> bool {
    match answers.get(id) {
        Some(Value::String(text)) => !text.trim().is_empty() && text != "__skipped",
        Some(Value::Array(items)) => items
            .iter()
            .any(|item| item.as_str().map(|s| s != "__skipped").unwrap_or(true)),
        Some(Value::Null) | None => false,
        _ => true,
    }
}
