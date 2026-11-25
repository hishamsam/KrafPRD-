use leptos::prelude::*;
use leptos_router::hooks::use_navigate;

use crate::components::*;
use crate::i18n::{fill, strings};
use crate::icons::Icon;
use crate::store::use_store;
use crate::types::*;
use crate::utils::*;

struct Starter {
    ms_label: &'static str,
    en_label: &'static str,
    ms_idea: &'static str,
    en_idea: &'static str,
}

const STARTERS: [Starter; 3] = [
    Starter {
        ms_label: "Sistem Invois PKS",
        en_label: "SME Invoicing System",
        ms_idea: "Aplikasi web pengurusan invois dan sebut harga untuk perniagaan PKS Malaysia, sokong PDF, peringatan WhatsApp/emel, pengiraan cukai SST, dan laporan aliran tunai bulanan.",
        en_idea: "A web invoicing and quotation system for Malaysian SMEs with PDF export, WhatsApp/email reminders, SST tax calculation, and monthly cashflow reports.",
    },
    Starter {
        ms_label: "Portal Tempahan Klinik",
        en_label: "Clinic Booking Portal",
        ms_idea: "Portal tempahan janji temu klinik pergigian dengan kalendar doktor masa nyata, notifikasi SMS, rekod pesakit ringkas dan integrasi pembayaran deposit.",
        en_idea: "A dental clinic appointment booking portal with real-time doctor calendars, SMS notifications, concise patient records, and deposit payment integration.",
    },
    Starter {
        ms_label: "Penjejak Inventori Kedai",
        en_label: "Store Inventory Tracker",
        ms_idea: "Sistem inventori berbilang cawangan untuk kedai runcit dengan imbasan kod bar mudah alih, amaran stok rendah dan eksport laporan jualan harian.",
        en_idea: "A multi-branch retail inventory system with mobile barcode scanning, low-stock alerts, and daily sales report exports.",
    },
];

const MIN_CHARS: usize = 24;

#[component]
pub fn HomePage() -> impl IntoView {
    let store = use_store();
    let navigate = use_navigate();
    let lang = store.lang;

    let idea = RwSignal::new(String::new());
    let submitting = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);
    let recent = RwSignal::new(Vec::<PlanSummary>::new());
    let attachment_name = RwSignal::new(Option::<String>::None);

    leptos::task::spawn_local(async move {
        if let Ok(plans) = crate::api::list_plans().await {
            recent.set(plans.into_iter().take(4).collect());
        }
    });

    let submit = {
        let navigate = navigate.clone();
        move || {
            if submitting.get_untracked() {
                return;
            }
            let text = idea.get_untracked().trim().to_string();
            if text.chars().count() < MIN_CHARS {
                return;
            }
            if !store.byom.get_untracked().is_configured() {
                store.drawer_open.set(true);
                return;
            }
            submitting.set(true);
            error.set(None);
            let byom = store.byom.get_untracked();
            let language = store.lang.get_untracked().as_str().to_string();
            let navigate = navigate.clone();
            leptos::task::spawn_local(async move {
                match crate::api::create_plan(&text, &language, None, &byom).await {
                    Ok(plan_id) => {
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
        let Some(file) = file_input_element(&ev) else {
            return;
        };
        if file.size() > 204_800.0 {
            store.notify(strings(store.lang.get_untracked()).home_attach_too_large);
            return;
        }
        attachment_name.set(Some(file.name()));
        leptos::task::spawn_local(async move {
            if let Some(text) = read_file_as_text(file).await {
                idea.update(|current| {
                    if !current.trim().is_empty() {
                        current.push_str("\n\n");
                    }
                    current.push_str(&text);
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
                <h1 class="hero-title">{move || strings(lang.get()).home_heading}</h1>
                <p class="hero-subtitle">{move || strings(lang.get()).home_subtitle}</p>

                <div class="idea-card">
                    <textarea
                        class="idea-input"
                        rows="5"
                        placeholder=move || strings(lang.get()).home_placeholder
                        prop:value=move || idea.get()
                        on:input=move |ev| idea.set(target_value(&ev))
                        on:keydown=on_keydown
                    ></textarea>

                    <div class="idea-footer">
                        <div class="idea-meta">
                            <span class="muted small">
                                {move || fill(&strings(lang.get()).home_min_chars, &[("min", &MIN_CHARS.to_string())])}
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
                                disabled=move || idea.get().trim().chars().count() < MIN_CHARS || submitting.get()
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
                    class=move || if store.byom.get().is_configured() { "byom-banner ok" } else { "byom-banner" }
                    on:click=move |_| store.drawer_open.set(true)
                >
                    <span class="byom-key-tile"><Icon name="key"/></span>
                    <span class="byom-banner-text">
                        <strong>
                            <span class=move || if store.byom.get().is_configured() { "byom-status-dot ok" } else { "byom-status-dot" }></span>
                            {move || strings(lang.get()).home_byom_ready}
                        </strong>
                        <span class="byom-model-val">{move || store.active_display_name()}</span>
                    </span>
                    <span class="byom-banner-cta">{move || strings(lang.get()).home_configure_btn}</span>
                </button>

                <Show when=move || !store.byom.get().is_configured()>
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
                                on:click=move |_| idea.set(lang.get_untracked().pick(starter.ms_idea, starter.en_idea).to_string())
                            >
                                <Icon name="sparkles"/>
                                <strong>{move || lang.get().pick(starter.ms_label, starter.en_label)}</strong>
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
