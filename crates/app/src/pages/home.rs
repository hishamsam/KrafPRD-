use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use wasm_bindgen::{prelude::Closure, JsCast};

use crate::components::*;
use crate::i18n::{fill, strings, STARTERS};
use crate::icons::Icon;
use crate::store::use_store;
use crate::types::*;
use crate::utils::*;

const MIN_CHARS: usize = 24;

const TYPEWRITER_MS: [&str; 3] = [
    "Contoh: \"Aplikasi penjejak perbelanjaan harian dengan resit WhatsApp, pengkategorian automatik dan papan pemuka aliran tunai...\"",
    "Contoh: \"Portal tempahan klinik pergigian dengan giliran masa nyata, peringatan WhatsApp dan rekod pesakit...\"",
    "Contoh: \"Sistem inventori kedai berbilang cawangan dengan imbasan kod bar mudah alih dan amaran stok rendah...\"",
];

const TYPEWRITER_EN: [&str; 3] = [
    "Example: \"A daily expense tracker with WhatsApp receipt capture, automatic categorization, and a monthly cashflow dashboard...\"",
    "Example: \"A dental clinic appointment booking portal with real-time queue status, patient records, and SMS reminders...\"",
    "Example: \"A multi-branch retail inventory system with mobile barcode scanning, stock alerts, and supplier purchase orders...\"",
];

#[component]
pub fn HomePage() -> impl IntoView {
    let store = use_store();
    let navigate = use_navigate();
    let lang = store.lang;

    let idea = RwSignal::new(String::new());
    let focused = RwSignal::new(false);
    let typed_preview = RwSignal::new(String::new());
    let submitting = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let recent = RwSignal::new(Vec::<PlanSummary>::new());
    let attachment_name = RwSignal::new(Option::<String>::None);
    let pending_attachment = RwSignal::new(Option::<(String, String, String)>::None);

    Effect::new(move |_| {
        if store.user.get().is_some() {
            leptos::task::spawn_local(async move {
                if let Ok(plans) = crate::api::list_plans().await {
                    recent.set(plans.into_iter().take(4).collect());
                }
            });
        } else {
            recent.set(Vec::new());
        }
    });

    // Typewriter motion for the example prompt overlay when the box is empty & unfocused.
    {
        let sample_idx = StoredValue::new_local(0usize);
        let char_idx = StoredValue::new_local(0usize);
        let deleting = StoredValue::new_local(false);
        let pause_ticks = StoredValue::new_local(0u8);
        let last_lang = StoredValue::new_local(lang.get_untracked());

        let cb = Closure::<dyn FnMut()>::new(move || {
            let current_lang = lang.get_untracked();
            if current_lang != last_lang.get_value() {
                last_lang.set_value(current_lang);
                char_idx.set_value(0);
                deleting.set_value(false);
                pause_ticks.set_value(0);
                typed_preview.set(String::new());
            }

            if !idea.get_untracked().is_empty() || focused.get_untracked() {
                return;
            }

            let samples = if current_lang == Lang::Ms {
                &TYPEWRITER_MS
            } else {
                &TYPEWRITER_EN
            };
            let idx = sample_idx.get_value() % samples.len();
            let target = samples[idx];
            let total_chars = target.chars().count();

            let p = pause_ticks.get_value();
            if p > 0 {
                pause_ticks.set_value(p - 1);
                return;
            }

            if !deleting.get_value() {
                let next = char_idx.get_value() + 1;
                if next >= total_chars {
                    typed_preview.set(target.to_string());
                    char_idx.set_value(total_chars);
                    deleting.set_value(true);
                    pause_ticks.set_value(36);
                } else {
                    let slice: String = target.chars().take(next).collect();
                    typed_preview.set(slice);
                    char_idx.set_value(next);
                }
            } else {
                let cur = char_idx.get_value();
                if cur <= 2 {
                    typed_preview.set(String::new());
                    char_idx.set_value(0);
                    deleting.set_value(false);
                    sample_idx.set_value((idx + 1) % samples.len());
                    pause_ticks.set_value(8);
                } else {
                    let next = cur.saturating_sub(2);
                    let slice: String = target.chars().take(next).collect();
                    typed_preview.set(slice);
                    char_idx.set_value(next);
                }
            }
        });

        let interval_id = web_sys::window().and_then(|w| {
            w.set_interval_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                42,
            )
            .ok()
        });
        let cb_holder = StoredValue::new_local(Some(cb));
        on_cleanup(move || {
            if let (Some(id), Some(w)) = (interval_id, web_sys::window()) {
                w.clear_interval_with_handle(id);
            }
            cb_holder.set_value(None);
        });
    }

    let require_login = move || -> bool {
        if store.user.get_untracked().is_some() {
            return true;
        }
        store.auth_open.set(true);
        store.notify(strings(store.lang.get_untracked()).home_login_required_toast);
        false
    };

    let submit = {
        let navigate = navigate.clone();
        move || {
            if !require_login() {
                return;
            }
            if submitting.get_untracked() {
                return;
            }
            let text = idea.get_untracked().trim().to_string();
            if text.chars().count() < MIN_CHARS {
                return;
            }
            if !store.ensure_llm_ready() {
                return;
            }
            submitting.set(true);
            error.set(None);
            let byom = store.effective_byom();
            let language = store.lang.get_untracked().as_str().to_string();
            let attached = pending_attachment.get_untracked();
            let navigate = navigate.clone();
            leptos::task::spawn_local(async move {
                match crate::api::create_plan(&text, &language, None, &byom).await {
                    Ok(plan_id) => {
                        if let Some((file_name, mime, file_text)) = attached {
                            let _ = crate::api::upload_attachment(
                                &plan_id,
                                &file_name,
                                &mime,
                                &file_text,
                            )
                            .await;
                        }
                        submitting.set(false);
                        navigate(&format!("/plans/{plan_id}?step=2"), Default::default());
                    }
                    Err(message) => {
                        error.set(Some(message));
                        submitting.set(false);
                    }
                }
            });
        }
    };

    let submit_key = submit.clone();
    let on_keydown = move |ev: web_sys::KeyboardEvent| {
        if ev.key() == "Enter" && (ev.meta_key() || ev.ctrl_key()) {
            submit_key();
        }
    };

    let open_plan = {
        let navigate = navigate.clone();
        move |id: String| navigate(&format!("/plans/{id}?step=2"), Default::default())
    };

    let on_file = move |ev: web_sys::Event| {
        if !require_login() {
            return;
        }
        let Some(file) = file_input_element(&ev) else {
            return;
        };
        if file.size() > 512_000.0 {
            store.notify(strings(store.lang.get_untracked()).home_attach_too_large);
            return;
        };
        let fname = file.name();
        let mime = file.type_();
        let mime = if mime.is_empty() {
            "text/markdown".to_string()
        } else {
            mime
        };
        attachment_name.set(Some(fname.clone()));
        leptos::task::spawn_local(async move {
            if let Some(text) = read_file_as_text(file).await {
                pending_attachment.set(Some((fname.clone(), mime, text.clone())));
                // Only seed a concise summary into the idea box if the user hasn't typed an idea yet,
                // keeping full document contents indexed cleanly via RAG attachments!
                idea.update(|current| {
                    if current.trim().chars().count() < MIN_CHARS {
                        let preview: String = text.trim().chars().take(600).collect();
                        if !current.trim().is_empty() {
                            current.push_str("\n\n");
                        }
                        current.push_str(&preview);
                    }
                });
            }
        });
    };

    let recent_views = move || {
        let list = recent.get();
        if list.is_empty() {
            return view! {
                <p class="empty-note">{move || strings(lang.get()).home_no_plans}</p>
            }.into_any();
        }
        view! {
            <ul class="recent-list">
                {list.into_iter().map(|plan| {
                    let id = plan.id.clone();
                    let title = if plan.title.trim().is_empty() {
                        plan.idea.clone()
                    } else {
                        plan.title.clone()
                    };
                    let preview: String = plan.idea.chars().take(110).collect();
                    let status_raw = plan.status.clone();
                    let updated = format_date(&plan.updated_at);
                    view! {
                        <li>
                            <button class="recent-card" on:click={
                                let open_plan = open_plan.clone();
                                move |_| open_plan(id.clone())
                            }>
                                <strong>{title}</strong>
                                <small class="muted">{preview}</small>
                                <span class="recent-meta">
                                    <span class="badge">{move || status_label(lang.get(), &status_raw)}</span>
                                    <span class="muted small">{updated}</span>
                                </span>
                            </button>
                        </li>
                    }
                }).collect_view()}
            </ul>
        }.into_any()
    };

    let submit_button = submit.clone();

    view! {
        <TopBar/>
        <main class="home">
            <section class="hero">
                <div class="hero-copy">
                    <h1 class="hero-title">{move || strings(lang.get()).home_heading}</h1>
                    <p class="hero-subtitle">{move || strings(lang.get()).home_subtitle}</p>
                    <ol class="workflow-strip" aria-label=move || strings(lang.get()).aria_workflow>
                        <li class="wf-node active" aria-current="step">
                            <span class="wf-num">"1"</span>
                            <span>{move || strings(lang.get()).nav_step_idea}</span>
                        </li>
                        <li class="wf-sep" aria-hidden="true"><Icon name="chevron-right" size=12/></li>
                        <li class="wf-node">
                            <span class="wf-num">"2"</span>
                            <span>{move || strings(lang.get()).nav_step_discovery}</span>
                        </li>
                        <li class="wf-sep" aria-hidden="true"><Icon name="chevron-right" size=12/></li>
                        <li class="wf-node">
                            <span class="wf-num">"3"</span>
                            <span>{move || strings(lang.get()).nav_step_tech}</span>
                        </li>
                        <li class="wf-sep" aria-hidden="true"><Icon name="chevron-right" size=12/></li>
                        <li class="wf-node">
                            <span class="wf-num">"4"</span>
                            <span>{move || strings(lang.get()).nav_step_blueprint}</span>
                        </li>
                        <li class="wf-sep" aria-hidden="true"><Icon name="chevron-right" size=12/></li>
                        <li class="wf-node">
                            <span class="wf-num">"5"</span>
                            <span>{move || strings(lang.get()).nav_step_prd}</span>
                        </li>
                        <li class="wf-sep" aria-hidden="true"><Icon name="chevron-right" size=12/></li>
                        <li class="wf-node">
                            <span class="wf-num">"6"</span>
                            <span>{move || strings(lang.get()).nav_step_tasks}</span>
                        </li>
                    </ol>
                </div>

                <div class=move || {
                    if store.user.get().is_none() {
                        "idea-card locked"
                    } else {
                        "idea-card"
                    }
                }>
                    <div class="idea-input-wrap">
                        <textarea
                            class="idea-input"
                            rows="5"
                            disabled=move || store.user.get().is_none()
                            prop:value=move || idea.get()
                            on:focus=move |_| focused.set(true)
                            on:blur=move |_| focused.set(false)
                            on:input=move |ev| idea.set(target_value(&ev))
                            on:keydown=on_keydown
                        ></textarea>
                        <Show when=move || idea.get().is_empty() && !focused.get()>
                            <div class="idea-ghost-typing" aria-hidden="true">
                                <span>{move || typed_preview.get()}</span>
                                <span class="typing-caret"></span>
                            </div>
                        </Show>
                    </div>

                    <Show when=move || store.user.get().is_none()>
                        <div class="home-login-gate">
                            <div class="home-login-gate-copy">
                                <Icon name="key" size=16/>
                                <div>
                                    <strong>{move || strings(lang.get()).home_login_gate_title}</strong>
                                    <p class="muted small">{move || strings(lang.get()).home_login_gate_desc}</p>
                                </div>
                            </div>
                            <button
                                type="button"
                                class="btn primary"
                                on:click=move |_| store.auth_open.set(true)
                            >
                                {move || strings(lang.get()).home_login_gate_btn}
                            </button>
                        </div>
                    </Show>

                    <div class="idea-footer">
                        <div class="idea-meta">
                            <span class=move || {
                                let count = idea.get().trim().chars().count();
                                if count >= MIN_CHARS { "char-counter ready" } else { "char-counter" }
                            }>
                                {move || fill(&strings(lang.get()).home_min_chars, &[("min", &MIN_CHARS.to_string())])}
                                <span class="char-count-num">
                                    {move || format!(" ({}/{MIN_CHARS})", idea.get().trim().chars().count().min(MIN_CHARS))}
                                </span>
                            </span>
                            <div class="lang-seg" role="group">
                                <button
                                    class=move || if lang.get() == Lang::Ms { "active" } else { "" }
                                    on:click=move |_| store.set_lang(Lang::Ms)
                                >"Bahasa Melayu"</button>
                                <button
                                    class=move || if lang.get() == Lang::En { "active" } else { "" }
                                    on:click=move |_| store.set_lang(Lang::En)
                                >"English"</button>
                            </div>
                        </div>

                        <div class="idea-actions">
                            <label class="attach-btn">
                                <Icon name="paperclip"/>
                                <span>{move || strings(lang.get()).home_attach_btn}</span>
                                <input
                                    type="file"
                                    accept=".md,.txt,.markdown,text/plain"
                                    class="hidden-file"
                                    on:change=on_file
                                />
                            </label>

                            <button
                                class="btn primary lg"
                                disabled=move || store.user.get().is_none() || idea.get().trim().chars().count() < MIN_CHARS || submitting.get()
                                on:click=move |_| submit_button()
                            >
                                {move || if submitting.get() {
                                    strings(lang.get()).common_loading.to_string()
                                } else {
                                    strings(lang.get()).home_start.to_string()
                                }}
                                <Icon name="arrow-right"/>
                            </button>
                        </div>
                    </div>

                    {move || attachment_name.get().map(|name| view! {
                        <p class="attach-note"><Icon name="paperclip" size=14/>" "{name}</p>
                    })}
                </div>

                {move || error.get().map(|message| view! {
                    <p class="alert error"><Icon name="alert"/>" "{message}</p>
                })}

                <button
                    class=move || if store.is_llm_ready() { "byom-banner ok" } else { "byom-banner" }
                    on:click=move |_| {
                        if require_login() {
                            store.drawer_open.set(true);
                        }
                    }
                >
                    <span class="byom-key-tile"><Icon name="key"/></span>
                    <span class="byom-banner-text">
                        <strong>
                            <span class=move || if store.is_llm_ready() { "byom-status-dot ok" } else { "byom-status-dot" }></span>
                            {move || strings(lang.get()).home_byom_ready}
                        </strong>
                        <span class="byom-model-val">{move || store.active_display_name()}</span>
                    </span>
                    <span class="byom-banner-cta">{move || strings(lang.get()).home_configure_btn}</span>
                </button>

                <Show when=move || !store.is_llm_ready()>
                    <p class="muted small center">{move || strings(lang.get()).home_byom_missing}</p>
                </Show>
            </section>

            <section class="starters">
                <h2 class="section-title">{move || strings(lang.get()).home_starters_title}</h2>
                <div class="starter-grid">
                    {STARTERS.into_iter().map(|starter| {
                        view! {
                            <button
                                class="starter-card"
                                on:click=move |_| {
                                    if require_login() {
                                        idea.set(lang.get_untracked().pick(starter.ms_idea, starter.en_idea).to_string());
                                    }
                                }
                            >
                                <span class="starter-icon" aria-hidden="true"><Icon name="sparkles"/></span>
                                <span class="starter-copy">
                                    <strong>{move || lang.get().pick(starter.ms_label, starter.en_label)}</strong>
                                    <span class="starter-preview">{move || {
                                        let text = lang.get().pick(starter.ms_idea, starter.en_idea);
                                        let preview: String = text.chars().take(72).collect();
                                        format!("{preview}...")
                                    }}</span>
                                </span>
                                <span class="starter-arrow" aria-hidden="true"><Icon name="arrow-right" size=15/></span>
                            </button>
                        }
                    }).collect_view()}
                </div>
            </section>

            <section class="recent">
                <div class="recent-head">
                    <h2 class="section-title">{move || strings(lang.get()).home_recent_title}</h2>
                    <button class="link" on:click=move |_| store.history_open.set(true)>
                        {move || strings(lang.get()).home_view_all}
                    </button>
                </div>
                {recent_views}
            </section>
        </main>
    }
}
