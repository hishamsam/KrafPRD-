use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use wasm_bindgen::JsCast;

use crate::i18n::{fill, strings, RAIL_STEPS};
use crate::icons::Icon;
use krafprd_markdown::render_markdown;
use crate::store::use_store;
use crate::types::*;
use crate::utils::*;

/* --------------------------------- toast --------------------------------- */

#[component]
pub fn ToastHost() -> impl IntoView {
    let store = use_store();
    view! {
        <Show when=move || store.toast.get().is_some()>
            <div class="toast" role="status" aria-live="polite">
                <Icon name="check"/>
                <span>{move || store.toast.get().unwrap_or_default()}</span>
            </div>
        </Show>
    }
}

/* -------------------------------- spinner -------------------------------- */

#[component]
pub fn Spinner(#[prop(optional, into)] label: Option<String>) -> impl IntoView {
    view! {
        <div class="spinner-row">
            <span class="spinner" aria-hidden="true"></span>
            {label.map(|label| view! { <span class="muted">{label}</span> })}
        </div>
    }
}

/* -------------------------------- top bar -------------------------------- */

#[component]
pub fn TopBar(
    #[prop(optional, into)] plan_id: Option<Signal<Option<String>>>,
    #[prop(optional, into)] step: Option<Signal<usize>>,
    #[prop(optional, into)] max_step: Option<Signal<usize>>,
) -> impl IntoView {
    let store = use_store();
    let navigate = use_navigate();
    let lang = store.lang;
    let theme = store.theme;
    let plan_signal = plan_id.unwrap_or_else(|| Signal::derive(|| None));
    let step_signal = step.unwrap_or_else(|| Signal::derive(|| 0usize));
    let max_signal = max_step.unwrap_or_else(|| Signal::derive(|| 0usize));

    view! {
        <header class="topbar">
            <div class="topbar-inner">
                <a class="brand" href="/">
                    <span class="brand-mark"><Icon name="logo"/></span>
                    <span class="brand-text">
                        <strong>"Kraf"<span class="brand-accent">"PRD"</span></strong>
                    </span>
                </a>

                {move || plan_signal.get().map(|rail_plan| {
                    let navigate = navigate.clone();
                    let active = step_signal.get();
                    let max = max_signal.get();
                    view! {
                        <nav class="step-rail" aria-label=move || strings(lang.get()).aria_workflow_stages>
                            {RAIL_STEPS.into_iter().map(|step_item| {
                                let index = step_item.index;
                                let ms = step_item.ms;
                                let en = step_item.en;
                                let navigate = navigate.clone();
                                let rail_plan = rail_plan.clone();
                                let class = format!(
                                    "step-pill{}{}",
                                    if active == index { " active" } else { "" },
                                    if active > index { " done" } else { "" },
                                );
                                let enabled = index <= max;
                                view! {
                                    <button
                                        class=class
                                        disabled=!enabled
                                        on:click=move |_| {
                                            let target = if index == 6 {
                                                format!("/plans/{rail_plan}/tasks")
                                            } else {
                                                format!("/plans/{rail_plan}?step={index}")
                                            };
                                            navigate(&target, Default::default());
                                        }
                                    >
                                        <span class="step-dot">{format!("{:02}", index - 1)}</span>
                                        <span class="step-label">{move || lang.get().pick(ms, en)}</span>
                                    </button>
                                }
                            }).collect_view()}
                        </nav>
                    }
                })}

                <div class="topbar-actions">
                    <button class="byom-pill" on:click=move |_| store.drawer_open.set(true)>
                        <span class=move || if store.is_llm_ready() { "dot ok" } else { "dot" }></span>
                        <span class="byom-name">{move || store.active_display_name()}</span>
                        <Icon name="chevron-down" size=14/>
                    </button>

                    <a
                        class="btn ghost sm dashboard-link docs-link"
                        href=move || if lang.get() == Lang::Ms {
                            strings(lang.get()).docs_url_ms
                        } else {
                            strings(lang.get()).docs_url_en
                        }
                        target="_blank"
                        rel="noopener noreferrer"
                        title=move || strings(lang.get()).nav_docs
                    >
                        <Icon name="doc" size=15/>
                        <span>{move || strings(lang.get()).nav_docs}</span>
                    </a>

                    {move || store.user.get().is_some().then(|| view! {
                        <a class="btn ghost sm dashboard-link" href="/dashboard">
                            <Icon name="board" size=15/>
                            <span>{move || strings(lang.get()).nav_dashboard}</span>
                        </a>
                    })}

                    {move || store.user.get().is_some_and(|u| u.role == "admin").then(|| view! {
                        <a class="btn ghost sm dashboard-link admin-link" href="/admin">
                            <Icon name="settings" size=15/>
                            <span>{move || strings(lang.get()).admin_title}</span>
                        </a>
                    })}

                    {move || match store.user.get() {
                        Some(u) => {
                            let email = u.email.clone();
                            let role = u.role.clone();
                            let role_cls = if role == "admin" {
                                "auth-role-badge admin"
                            } else {
                                "auth-role-badge"
                            };
                            view! {
                                <button
                                    type="button"
                                    class="btn ghost sm auth-account-btn"
                                    title=email.clone()
                                    on:click=move |_| store.auth_open.set(true)
                                >
                                    <Icon name="user" size=15/>
                                    <span class="auth-account-email">{email.clone()}</span>
                                    <span class=role_cls>
                                        {move || if role == "admin" {
                                            strings(lang.get()).role_admin
                                        } else {
                                            strings(lang.get()).role_user
                                        }}
                                    </span>
                                </button>
                                <button
                                    type="button"
                                    class="btn ghost sm auth-logout-btn"
                                    on:click=move |_| {
                                        leptos::task::spawn_local(async move {
                                            let _ = crate::api::auth_logout().await;
                                            store.user.set(None);
                                            store.notify(strings(store.lang.get_untracked()).auth_signed_out);
                                        });
                                    }
                                >
                                    <span>{move || strings(lang.get()).auth_sign_out}</span>
                                </button>
                            }.into_any()
                        }
                        None => view! {
                            <button
                                type="button"
                                class="btn primary sm auth-login-btn"
                                on:click=move |_| store.auth_open.set(true)
                            >
                                <Icon name="user" size=15/>
                                <span>{move || strings(lang.get()).auth_sign_in}</span>
                            </button>
                        }.into_any(),
                    }}

                    <span class="topbar-divider" aria-hidden="true"></span>

                    <div class="topbar-util-group">
                        <button
                            class="icon-btn"
                            title=move || strings(lang.get()).nav_saved_plans
                            aria-label=move || strings(lang.get()).nav_saved_plans
                            on:click=move |_| store.history_open.set(true)
                        >
                            <Icon name="history"/>
                        </button>

                        <div class="lang-switch" role="group" aria-label=move || strings(lang.get()).aria_language>
                            <button
                                class=move || if lang.get() == Lang::Ms { "active" } else { "" }
                                on:click=move |_| store.set_lang(Lang::Ms)
                            >"BM"</button>
                            <button
                                class=move || if lang.get() == Lang::En { "active" } else { "" }
                                on:click=move |_| store.set_lang(Lang::En)
                            >"EN"</button>
                        </div>

                        <button
                            class="icon-btn"
                            title=move || if theme.get() == Theme::Light {
                                strings(lang.get()).nav_theme_dark.to_string()
                            } else {
                                strings(lang.get()).nav_theme_light.to_string()
                            }
                            aria-label=move || if theme.get() == Theme::Light {
                                strings(lang.get()).nav_theme_dark.to_string()
                            } else {
                                strings(lang.get()).nav_theme_light.to_string()
                            }
                            on:click=move |_| store.toggle_theme()
                        >
                            {move || if theme.get() == Theme::Light {
                                view! { <Icon name="moon"/> }.into_any()
                            } else {
                                view! { <Icon name="sun"/> }.into_any()
                            }}
                        </button>
                    </div>
                </div>
            </div>
        </header>
    }
}

/* -------------------------------- markdown ------------------------------- */

#[component]
pub fn MarkdownView(#[prop(into)] content: Signal<String>) -> impl IntoView {
    let store = use_store();
    Effect::new(move |_| {
        let _ = content.get();
        let _ = store.theme.get();
        render_mermaid();
    });
    view! {
        <div class="markdown" inner_html=move || render_markdown(&content.get())></div>
    }
}

/* --------------------------------- modal --------------------------------- */

/// A modal shell that is always mounted and toggled via CSS so its children can
/// be rendered once (avoiding `FnOnce` children inside reactive closures).
#[component]
pub fn ModalShell(
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] on_close: Callback<()>,
    #[prop(into)] title: Signal<String>,
    children: Children,
) -> impl IntoView {
    let lang = use_store().lang;
    let body = children();
    let display = move || if open.get() { "grid" } else { "none" };
    let esc_handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && open.try_get_untracked() == Some(true) {
            on_close.run(());
        }
    });
    on_cleanup(move || esc_handle.remove());
    view! {
        <div
            class="modal-backdrop"
            style=move || format!("display:{}", display())
            on:click=move |_| on_close.run(())
        >
            <div class="modal" role="dialog" aria-modal="true" on:click=|ev: web_sys::MouseEvent| ev.stop_propagation()>
                <div class="modal-head">
                    <h2>{move || title.get()}</h2>
                    <button class="icon-btn" on:click=move |_| on_close.run(()) aria-label=move || strings(lang.get()).common_close>
                        <Icon name="x"/>
                    </button>
                </div>
                <div class="modal-body">{body}</div>
            </div>
        </div>
    }
}

/* ------------------------------- BYOM drawer ------------------------------ */

fn apply_preset(config: &mut ByomConfig, preset: &ProviderPreset) {
    config.provider = preset.id.clone();
    config.protocol = preset.protocol.clone();
    config.base_url = preset.base_url.clone();
    config.requires_key = preset.requires_key;
    config.model = preset
        .models
        .first()
        .map(|model| model.id.clone())
        .unwrap_or_default();
    config.prd_model.clear();
}

#[component]
pub fn ByomDrawer() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;

    let draft = RwSignal::new(store.byom.get_untracked());
    let testing = RwSignal::new(false);
    let test_result = RwSignal::new(Option::<Result<String, String>>::None);

    Effect::new(move |_| {
        if store.drawer_open.get() {
            draft.set(store.byom.get_untracked());
            test_result.set(None);
        }
    });

    let providers = store.providers;
    let current_preset = Memo::new(move |_| {
        let config = draft.get();
        providers
            .get()
            .into_iter()
            .find(|preset| preset.id == config.provider)
    });

    let on_provider = move |ev: web_sys::Event| {
        let id = target_value(&ev);
        let list = providers.get_untracked();
        if let Some(preset) = list.iter().find(|preset| preset.id == id) {
            draft.update(|config| apply_preset(config, preset));
            test_result.set(None);
        }
    };

    let on_protocol = move |ev: web_sys::Event| {
        let value = target_value(&ev);
        draft.update(|config| config.protocol = value);
        test_result.set(None);
    };
    let on_model = move |ev: web_sys::Event| {
        let value = target_value(&ev);
        draft.update(|config| config.model = value);
        test_result.set(None);
    };
    let on_prd_model = move |ev: web_sys::Event| {
        let value = target_value(&ev);
        draft.update(|config| config.prd_model = value);
        test_result.set(None);
    };
    let on_base_url = move |ev: web_sys::Event| {
        let value = target_value(&ev);
        draft.update(|config| config.base_url = value);
        test_result.set(None);
    };
    let on_api_key = move |ev: web_sys::Event| {
        let value = target_value(&ev);
        draft.update(|config| config.api_key = value);
        test_result.set(None);
    };

    let test = move |_| {
        testing.set(true);
        test_result.set(None);
        let candidate = draft.get_untracked().normalized();
        draft.set(candidate.clone());
        leptos::task::spawn_local(async move {
            match crate::api::test_llm(&candidate).await {
                Ok(result) => test_result.set(Some(Ok(fill(
                    &strings(store.lang.get_untracked()).byom_test_ok,
                    &[("ms", &result.latency_ms.to_string())],
                )))),
                Err(error) => test_result.set(Some(Err(error))),
            }
            testing.set(false);
        });
    };

    let save = move |_| {
        let normalized = draft.get_untracked().normalized();
        draft.set(normalized.clone());
        if !normalized.is_configured() {
            let l = store.lang.get_untracked();
            let reason = if normalized.base_url.is_empty() {
                l.pick("Sila masukkan Base URL API.", "Please enter the API Base URL.")
            } else if normalized.model.is_empty() {
                l.pick("Sila masukkan nama model.", "Please enter a model name.")
            } else {
                l.pick(
                    "Sila masukkan Kunci API untuk penyedia ini.",
                    "Please enter an API key for this provider.",
                )
            };
            test_result.set(Some(Err(reason.to_string())));
            return;
        }
        store.save_byom(normalized);
        store.notify(strings(store.lang.get_untracked()).byom_saved);
        store.drawer_open.set(false);
    };

    let model_select = move || {
        let config = draft.get();
        let models = current_preset
            .get()
            .map(|preset| preset.models)
            .unwrap_or_default();
        if models.is_empty() {
            return ().into_any();
        }
        let has_current = models.iter().any(|m| m.id == config.model);
        let custom_opt = (!has_current && !config.model.trim().is_empty()).then(|| {
            let id = config.model.clone();
            let label = id.clone();
            view! { <option value=id selected=true>{label}</option> }
        });
        let options = models
            .into_iter()
            .map(|model| {
                let selected = config.model == model.id;
                view! {
                    <option value=model.id.clone() selected=selected>
                        {format!("{} · {}", model.label, model.tier)}
                    </option>
                }
            })
            .collect_view();
        view! {
            <select prop:value=move || draft.get().model on:change=on_model>
                {options}
                {custom_opt}
            </select>
        }
        .into_any()
    };

    view! {
        <ModalShell
            open=Signal::derive(move || store.drawer_open.get())
            on_close=Callback::new(move |_| store.drawer_open.set(false))
            title=Signal::derive(move || strings(lang.get()).byom_title.to_string())
        >
            <p class="muted small">{move || strings(lang.get()).byom_subtitle}</p>

            <Show when=move || store.byom_expired.get()>
                <p class="test-fail byom-expired-banner" role="alert">
                    {move || strings(lang.get()).byom_key_expired}
                </p>
            </Show>

            <label class="field">
                <span>{move || strings(lang.get()).byom_provider}</span>
                <select prop:value=move || draft.get().provider on:change=on_provider>
                    {move || providers.get().into_iter().map(|preset| {
                        let selected = draft.get().provider == preset.id;
                        view! {
                            <option value=preset.id.clone() selected=selected>{preset.name.clone()}</option>
                        }
                    }).collect_view()}
                </select>
            </label>

            <label class="field">
                <span>{move || strings(lang.get()).byom_model}</span>
                {model_select}
                <input
                    class="mono-input"
                    placeholder=move || strings(lang.get()).byom_custom_model
                    prop:value=move || draft.get().model
                    on:input=on_model
                />
            </label>

            <label class="field">
                <span>{move || strings(lang.get()).byom_prd_model}</span>
                <input
                    class="mono-input"
                    placeholder=move || strings(lang.get()).byom_same_as_main
                    prop:value=move || draft.get().prd_model
                    on:input=on_prd_model
                />
            </label>

            <label class="field">
                <span>{move || strings(lang.get()).byom_base_url}</span>
                <input class="mono-input" prop:value=move || draft.get().base_url on:input=on_base_url/>
            </label>

            <label class="field">
                <span>
                    {move || strings(lang.get()).byom_api_key}
                    <em class="muted">" "{move || strings(lang.get()).byom_optional}</em>
                </span>
                <input
                    class="mono-input"
                    type="password"
                    autocomplete="new-password"
                    placeholder=move || current_preset.get().map(|p| p.key_placeholder).unwrap_or_default()
                    prop:value=move || draft.get().api_key
                    on:input=on_api_key
                />
            </label>

            {move || (draft.get().provider == "custom").then(|| view! {
                <label class="field">
                    <span>{move || strings(lang.get()).byom_protocol}</span>
                    <select prop:value=move || draft.get().protocol on:change=on_protocol>
                        <option value="openai">{move || strings(lang.get()).byom_proto_openai}</option>
                        <option value="anthropic">{move || strings(lang.get()).byom_proto_anthropic}</option>
                        <option value="gemini">{move || strings(lang.get()).byom_proto_gemini}</option>
                    </select>
                </label>
            })}

            {move || current_preset.get().and_then(|preset| {
                (!preset.docs_url.is_empty()).then(|| view! {
                    <div class="inline-row">
                        <a
                            class="link"
                            href=preset.docs_url
                            target="_blank"
                            rel="noopener noreferrer"
                        >
                            {move || strings(lang.get()).byom_get_key}
                        </a>
                    </div>
                })
            })}

            <p class="privacy-note">{move || strings(lang.get()).byom_privacy}</p>

            {move || test_result.get().map(|result| match result {
                Ok(message) => view! { <p class="test-ok">{message}</p> }.into_any(),
                Err(error) => view! {
                    <p class="test-fail">{format!("{}: {error}", strings(lang.get()).byom_test_fail)}</p>
                }.into_any(),
            })}

            <div class="modal-actions">
                <button class="btn ghost" on:click=test disabled=move || testing.get()>
                    {move || if testing.get() {
                        strings(lang.get()).byom_testing.to_string()
                    } else {
                        strings(lang.get()).byom_test.to_string()
                    }}
                </button>
                <button class="btn primary" on:click=save>
                    {move || strings(lang.get()).byom_save}
                </button>
            </div>
        </ModalShell>
    }
}

/* ------------------------------- auth modal ------------------------------ */

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum AuthMode {
    Login,
    Register,
    Forgot,
    Reset,
}

#[allow(dead_code)]
#[component]
pub fn AuthModal() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;
    let mode = RwSignal::new(AuthMode::Login);
    let email = RwSignal::new(String::new());
    let password = RwSignal::new(String::new());
    let reset_token_input = RwSignal::new(String::new());
    let new_password = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let error_msg = RwSignal::new(Option::<String>::None);
    let info_msg = RwSignal::new(Option::<String>::None);

    Effect::new(move |_| {
        if store.auth_open.get() {
            error_msg.set(None);
            info_msg.set(None);
            if let Some(tok) = store.reset_token.get_untracked() {
                if !tok.is_empty() {
                    reset_token_input.set(tok);
                    mode.set(AuthMode::Reset);
                }
            }
        }
    });

    let submit_credentials = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        let email_val = email.get_untracked().trim().to_string();
        let pass_val = password.get_untracked();
        let current_mode = mode.get_untracked();
        busy.set(true);
        error_msg.set(None);
        info_msg.set(None);

        leptos::task::spawn_local(async move {
            let res = if current_mode == AuthMode::Register {
                crate::api::auth_register(&email_val, &pass_val).await
            } else {
                crate::api::auth_login(&email_val, &pass_val).await
            };
            match res {
                Ok(auth) => {
                    store.user.set(Some(auth.user));
                    password.set(String::new());
                    store.auth_open.set(false);
                    store.notify(strings(store.lang.get_untracked()).auth_welcome);
                    if let Some(win) = web_sys::window() {
                        let _ = win.location().set_href("/dashboard");
                    }
                }
                Err(err) => {
                    error_msg.set(Some(err));
                }
            }
            busy.set(false);
        });
    };

    let submit_forgot = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        let email_val = email.get_untracked().trim().to_string();
        busy.set(true);
        error_msg.set(None);
        info_msg.set(None);

        leptos::task::spawn_local(async move {
            match crate::api::auth_forgot_password(&email_val).await {
                Ok(resp) => {
                    info_msg.set(Some(resp.message));
                }
                Err(err) => {
                    error_msg.set(Some(err));
                }
            }
            busy.set(false);
        });
    };

    let submit_reset = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        let tok_val = reset_token_input.get_untracked().trim().to_string();
        let new_pass_val = new_password.get_untracked();
        busy.set(true);
        error_msg.set(None);
        info_msg.set(None);

        leptos::task::spawn_local(async move {
            match crate::api::auth_reset_password(&tok_val, &new_pass_val).await {
                Ok(()) => {
                    reset_token_input.set(String::new());
                    new_password.set(String::new());
                    store.reset_token.set(None);
                    mode.set(AuthMode::Login);
                    info_msg.set(Some(
                        strings(store.lang.get_untracked())
                            .auth_reset_success
                            .to_string(),
                    ));
                }
                Err(err) => {
                    error_msg.set(Some(err));
                }
            }
            busy.set(false);
        });
    };

    let sign_out = move |_| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        leptos::task::spawn_local(async move {
            let _ = crate::api::auth_logout().await;
            store.user.set(None);
            store.auth_open.set(false);
            store.notify(strings(store.lang.get_untracked()).auth_signed_out);
            busy.set(false);
        });
    };

    view! {
        <ModalShell
            open=Signal::derive(move || store.auth_open.get())
            on_close=Callback::new(move |_| store.auth_open.set(false))
            title=Signal::derive(move || strings(lang.get()).auth_modal_title.to_string())
        >
            {move || match store.user.get() {
                Some(u) => view! {
                    <div class="auth-account-box">
                        <p class="muted small">{move || strings(lang.get()).auth_signed_in_as}</p>
                        <p class="auth-account-email"><strong>{u.email}</strong></p>
                        <div class="modal-actions">
                            <a
                                class="btn primary"
                                href="/dashboard"
                                on:click=move |_| store.auth_open.set(false)
                            >
                                {move || strings(lang.get()).nav_dashboard}
                            </a>
                            <button class="btn ghost" on:click=sign_out disabled=move || busy.get()>
                                {move || strings(lang.get()).auth_sign_out}
                            </button>
                        </div>
                    </div>
                }.into_any(),
                None => view! {
                    <p class="muted small">{move || strings(lang.get()).auth_modal_subtitle}</p>

                    {move || (store.google_oauth_enabled.get() && matches!(mode.get(), AuthMode::Login | AuthMode::Register)).then(|| view! {
                        <div class="auth-google-box" style="margin-top: 0.75rem;">
                            <a
                                class="btn primary auth-google-btn"
                                href="/api/auth/google"
                                style="display: inline-flex; align-items: center; justify-content: center; gap: 0.6rem; width: 100%;"
                            >
                                <svg width="18" height="18" viewBox="0 0 24 24" aria-hidden="true">
                                    <path fill="#fff" d="M21.35 11.1h-9.17v2.92h5.27c-.45 2.38-2.54 4.1-5.27 4.1a5.88 5.88 0 0 1 0-11.76c1.5 0 2.86.56 3.91 1.48l2.19-2.19A8.96 8.96 0 0 0 12.18 3C7.2 3 3.16 7.04 3.16 12s4.04 9 9.02 9c5.2 0 8.66-3.65 8.66-8.8 0-.59-.06-1.05-.15-1.1h.66z"/>
                                </svg>
                                <span>{move || strings(lang.get()).auth_google_continue}</span>
                            </a>
                            <div style="display: flex; align-items: center; gap: 10px; margin: 14px 0 8px;">
                                <span style="flex: 1; height: 1px; background: var(--line);"></span>
                                <span class="muted small">{move || strings(lang.get()).auth_or_email}</span>
                                <span style="flex: 1; height: 1px; background: var(--line);"></span>
                            </div>
                        </div>
                    })}

                    {move || match mode.get() {
                        AuthMode::Login | AuthMode::Register => view! {
                            <div class="auth-tabs" role="tablist">
                                <button
                                    type="button"
                                    class=move || if mode.get() == AuthMode::Login { "btn small primary" } else { "btn small ghost" }
                                    on:click=move |_| {
                                        mode.set(AuthMode::Login);
                                        error_msg.set(None);
                                        info_msg.set(None);
                                    }
                                >
                                    {move || strings(lang.get()).auth_sign_in}
                                </button>
                                <button
                                    type="button"
                                    class=move || if mode.get() == AuthMode::Register { "btn small primary" } else { "btn small ghost" }
                                    on:click=move |_| {
                                        mode.set(AuthMode::Register);
                                        error_msg.set(None);
                                        info_msg.set(None);
                                    }
                                >
                                    {move || strings(lang.get()).auth_register}
                                </button>
                            </div>

                            <form class="auth-form" on:submit=submit_credentials>
                                <label class="field">
                                    <span>{move || strings(lang.get()).auth_email}</span>
                                    <input
                                        type="email"
                                        required=true
                                        autocomplete="email"
                                        prop:value=move || email.get()
                                        on:input=move |ev| email.set(target_value(&ev))
                                    />
                                </label>
                                <label class="field">
                                    <span>{move || strings(lang.get()).auth_password}</span>
                                    <input
                                        type="password"
                                        required=true
                                        autocomplete=move || if mode.get() == AuthMode::Register { "new-password" } else { "current-password" }
                                        placeholder=move || if mode.get() == AuthMode::Register {
                                            strings(lang.get()).auth_password_hint
                                        } else {
                                            ""
                                        }
                                        prop:value=move || password.get()
                                        on:input=move |ev| password.set(target_value(&ev))
                                    />
                                </label>

                                {move || info_msg.get().map(|msg| view! {
                                    <p class="small" style="color: var(--ok);">{msg}</p>
                                })}
                                {move || error_msg.get().map(|err| view! {
                                    <p class="test-fail" role="alert">{err}</p>
                                })}

                                <div class="modal-actions" style="justify-content: space-between; align-items: center;">
                                    <button
                                        type="button"
                                        class="btn ghost small"
                                        on:click=move |_| {
                                            mode.set(AuthMode::Forgot);
                                            error_msg.set(None);
                                            info_msg.set(None);
                                        }
                                    >
                                        {move || strings(lang.get()).auth_forgot_link}
                                    </button>
                                    <button class="btn primary" type="submit" disabled=move || busy.get()>
                                        {move || if busy.get() {
                                            strings(lang.get()).auth_submitting.to_string()
                                        } else if mode.get() == AuthMode::Register {
                                            strings(lang.get()).auth_register.to_string()
                                        } else {
                                            strings(lang.get()).auth_sign_in.to_string()
                                        }}
                                    </button>
                                </div>
                                <p class="muted small auth-terms-note">
                                    {move || strings(lang.get()).terms_auth_notice}" "
                                    <a href="/terms" on:click=move |_| store.auth_open.set(false)>
                                        {move || strings(lang.get()).terms_link}
                                    </a>"."
                                </p>
                            </form>
                        }.into_any(),
                        AuthMode::Forgot => view! {
                            <h3 style="margin: 10px 0 8px; font-size: 1rem;">{move || strings(lang.get()).auth_forgot_title}</h3>
                            <form class="auth-form" on:submit=submit_forgot>
                                <label class="field">
                                    <span>{move || strings(lang.get()).auth_email}</span>
                                    <input
                                        type="email"
                                        required=true
                                        autocomplete="email"
                                        prop:value=move || email.get()
                                        on:input=move |ev| email.set(target_value(&ev))
                                    />
                                </label>

                                {move || info_msg.get().map(|msg| view! {
                                    <p class="small" style="color: var(--ok);">{msg}</p>
                                })}
                                {move || error_msg.get().map(|err| view! {
                                    <p class="test-fail" role="alert">{err}</p>
                                })}

                                <div class="modal-actions" style="justify-content: space-between; align-items: center; flex-wrap: wrap;">
                                    <div style="display: flex; gap: 6px;">
                                        <button
                                            type="button"
                                            class="btn ghost small"
                                            on:click=move |_| {
                                                mode.set(AuthMode::Login);
                                                error_msg.set(None);
                                                info_msg.set(None);
                                            }
                                        >
                                            {move || strings(lang.get()).auth_back_to_login}
                                        </button>
                                        <button
                                            type="button"
                                            class="btn ghost small"
                                            on:click=move |_| {
                                                mode.set(AuthMode::Reset);
                                                error_msg.set(None);
                                                info_msg.set(None);
                                            }
                                        >
                                            {move || strings(lang.get()).auth_have_token}
                                        </button>
                                    </div>
                                    <button class="btn primary" type="submit" disabled=move || busy.get()>
                                        {move || if busy.get() {
                                            strings(lang.get()).auth_submitting.to_string()
                                        } else {
                                            strings(lang.get()).auth_forgot_send.to_string()
                                        }}
                                    </button>
                                </div>
                            </form>
                        }.into_any(),
                        AuthMode::Reset => view! {
                            <h3 style="margin: 10px 0 8px; font-size: 1rem;">{move || strings(lang.get()).auth_forgot_title}</h3>
                            <form class="auth-form" on:submit=submit_reset>
                                <label class="field">
                                    <span>{move || strings(lang.get()).auth_reset_token_label}</span>
                                    <input
                                        type="text"
                                        required=true
                                        prop:value=move || reset_token_input.get()
                                        on:input=move |ev| reset_token_input.set(target_value(&ev))
                                    />
                                </label>
                                <label class="field">
                                    <span>{move || strings(lang.get()).auth_new_password}</span>
                                    <input
                                        type="password"
                                        required=true
                                        autocomplete="new-password"
                                        placeholder=move || strings(lang.get()).auth_password_hint
                                        prop:value=move || new_password.get()
                                        on:input=move |ev| new_password.set(target_value(&ev))
                                    />
                                </label>

                                {move || error_msg.get().map(|err| view! {
                                    <p class="test-fail" role="alert">{err}</p>
                                })}

                                <div class="modal-actions" style="justify-content: space-between; align-items: center;">
                                    <button
                                        type="button"
                                        class="btn ghost small"
                                        on:click=move |_| {
                                            mode.set(AuthMode::Login);
                                            error_msg.set(None);
                                            info_msg.set(None);
                                        }
                                    >
                                        {move || strings(lang.get()).auth_back_to_login}
                                    </button>
                                    <button class="btn primary" type="submit" disabled=move || busy.get()>
                                        {move || if busy.get() {
                                            strings(lang.get()).auth_submitting.to_string()
                                        } else {
                                            strings(lang.get()).auth_reset_submit.to_string()
                                        }}
                                    </button>
                                </div>
                            </form>
                        }.into_any(),
                    }}
                }.into_any(),
            }}
        </ModalShell>
    }
}

/* ----------------------------- history drawer ---------------------------- */

#[component]
pub fn HistoryDrawer() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;
    let plans = RwSignal::new(Vec::<PlanSummary>::new());
    let loading = RwSignal::new(false);

    Effect::new(move |_| {
        if store.history_open.get() {
            loading.set(true);
            leptos::task::spawn_local(async move {
                if let Ok(list) = crate::api::list_plans().await {
                    plans.set(list);
                }
                loading.set(false);
            });
        }
    });

    // Full page load so the wizard always mounts with a fresh plan id.
    let open_plan = move |id: String| {
        store.history_open.set(false);
        crate::utils::navigate(&format!("/plans/{id}?step=2"));
    };

    view! {
        <ModalShell
            open=Signal::derive(move || store.history_open.get())
            on_close=Callback::new(move |_| store.history_open.set(false))
            title=Signal::derive(move || strings(lang.get()).hist_title.to_string())
        >
            <p class="muted small">{move || strings(lang.get()).hist_subtitle}</p>

            <Show when=move || loading.get()>
                <Spinner label=strings(store.lang.get()).common_loading.to_string()/>
            </Show>

            <Show when=move || !loading.get() && plans.get().is_empty()>
                <p class="empty-note">{move || strings(store.lang.get()).hist_empty}</p>
            </Show>

            <ul class="plan-list">
                {move || plans.get().into_iter().map(|plan| {
                    let id_open = plan.id.clone();
                    let id_delete = plan.id.clone();
                    let title = if plan.title.trim().is_empty() {
                        plan.idea.clone()
                    } else {
                        plan.title.clone()
                    };
                    let status_raw = plan.status.clone();
                    let updated = plan.updated_at.clone();
                    view! {
                        <li class="plan-item">
                            <button class="plan-open" on:click={
                                let open_plan = open_plan.clone();
                                move |_| open_plan(id_open.clone())
                            }>
                                <strong>{title}</strong>
                                <small class="muted">
                                    {move || format!(
                                        "{} · {}",
                                        status_label(lang.get(), &status_raw),
                                        format_date(&updated)
                                    )}
                                </small>
                            </button>
                            <button
                                class="icon-btn danger"
                                title=move || strings(lang.get()).hist_delete
                                on:click=move |_| {
                                    let id = id_delete.clone();
                                    leptos::task::spawn_local(async move {
                                        let _ = crate::api::delete_plan(&id).await;
                                        if let Ok(list) = crate::api::list_plans().await {
                                            plans.set(list);
                                        }
                                    });
                                }
                            >
                                <Icon name="trash"/>
                            </button>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </ModalShell>
    }
}

pub fn status_label(lang: Lang, status: &str) -> String {
    let t = strings(lang);
    match status {
        "completed" => t.common_completed.to_string(),
        "generating" => t.common_generating.to_string(),
        "ready" => t.common_ready.to_string(),
        "error" => t.common_error.to_string(),
        _ => t.common_draft.to_string(),
    }
}

/* ------------------------------ misc widgets ----------------------------- */

#[component]
pub fn ErrorAlert(#[prop(into)] message: String) -> impl IntoView {
    let store = use_store();
    view! {
        <div class="alert error">
            <Icon name="alert"/>
            <div class="alert-body">
                <p>{message}</p>
                <button type="button" class="link" on:click=move |_| store.drawer_open.set(true)>
                    {move || strings(store.lang.get()).q_error_byom}
                </button>
            </div>
        </div>
    }
}

#[component]
pub fn SectionHeader(
    #[prop(into)] title: Signal<String>,
    #[prop(optional, into)] subtitle: Option<Signal<String>>,
) -> impl IntoView {
    view! {
        <div class="section-head">
            <h1>{move || title.get()}</h1>
            {subtitle.map(|subtitle| view! { <p class="muted">{move || subtitle.get()}</p> })}
        </div>
    }
}

pub fn file_input_element(ev: &web_sys::Event) -> Option<web_sys::File> {
    let input = ev
        .target()?
        .dyn_into::<web_sys::HtmlInputElement>()
        .ok()?;
    input.files()?.get(0)
}

/// Reads a `File` as text (used for `.md` / `.txt` attachments).
pub async fn read_file_as_text(file: web_sys::File) -> Option<String> {
    let promise = file.text();
    let value = wasm_bindgen_futures::JsFuture::from(promise).await.ok()?;
    value.as_string()
}

/// Compact global footer with open-source license and privacy link.
#[component]
pub fn AppFooter() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;
    view! {
        <footer class="app-footer">
            <div class="app-footer-inner">
                <span class="muted small">{move || strings(lang.get()).terms_footer_note}</span>
                <div class="app-footer-links">
                    <a
                        class="app-footer-link"
                        href="https://github.com/hishamsam/KrafPRD-"
                        target="_blank"
                        rel="noopener noreferrer"
                    >
                        "GitHub (MIT)"
                    </a>
                    <a class="app-footer-link" href="/terms">
                        {move || strings(lang.get()).terms_link}
                    </a>
                </div>
            </div>
        </footer>
    }
}
