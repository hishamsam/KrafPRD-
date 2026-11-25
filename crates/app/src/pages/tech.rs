use leptos::prelude::*;
use serde_json::json;

use crate::components::*;
use crate::i18n::{fill, strings};
use crate::icons::Icon;
use crate::pages::wizard::{save_and_goto, use_plan, StepperFooter};
use crate::store::use_store;
use crate::types::*;
use crate::utils::*;

// (key, ms label, en label)
const LAYERS: [(&str, &str, &str); 4] = [
    ("frontend", "Frontend", "Frontend"),
    ("backend", "Backend", "Backend"),
    ("database", "Pangkalan Data", "Database"),
    ("deployment", "Deployment", "Deployment"),
];

fn options_for(key: &str) -> &'static [&'static str] {
    match key {
        "frontend" => &[
            "Next.js",
            "React (Vite)",
            "Vue 3 (Vite)",
            "Nuxt",
            "SvelteKit",
            "Angular",
            "Flutter",
            "React Native (Expo)",
            "Astro",
            "HTMX + Alpine.js",
            "Leptos (Rust WASM)",
            "Yew (Rust WASM)",
        ],
        "backend" => &[
            "Node.js (Express)",
            "Node.js (Fastify)",
            "NestJS",
            "Python (FastAPI)",
            "Python (Django)",
            "Go (Chi / Fiber)",
            "Rust (Axum)",
            "Rust (Actix Web)",
            "Java (Spring Boot)",
            "PHP (Laravel)",
            "Ruby on Rails",
            ".NET (ASP.NET Core)",
            "Supabase (BaaS)",
            "Firebase",
        ],
        "database" => &[
            "PostgreSQL",
            "MySQL / MariaDB",
            "SQLite",
            "MongoDB",
            "Redis",
            "Supabase (Postgres)",
            "Firebase Firestore",
            "DynamoDB",
            "CockroachDB",
            "ClickHouse",
        ],
        _ => &[
            "Vercel",
            "Netlify",
            "Railway",
            "Fly.io",
            "Render",
            "AWS (EC2 / ECS)",
            "Google Cloud Run",
            "Azure App Service",
            "DigitalOcean",
            "Docker / VPS",
            "Kubernetes",
            "Cloudflare Pages / Workers",
        ],
    }
}

#[component]
pub fn TechStep() -> impl IntoView {
    let store = use_store();
    let ctx = use_plan();
    let payload = ctx.payload;
    let lang = ctx.lang;
    let plan_id = ctx.plan_id.clone();

    let stack = RwSignal::new(payload.get_untracked().plan.tech_stack);
    let recommending = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let rationale = RwSignal::new(Option::<String>::None);
    let error = RwSignal::new(Option::<String>::None);
    let mode_ai = RwSignal::new(true);

    let recommend = {
        let plan_id = plan_id.clone();
        move |_| {
            let plan_id = plan_id.clone();
            let byom = store.byom.get_untracked();
            recommending.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::recommend_tech(&plan_id, &byom).await {
                    Ok(result) => {
                        stack.set(TechStack {
                            frontend: result.frontend,
                            backend: result.backend,
                            database: result.database,
                            deployment: result.deployment,
                        });
                        rationale.set(Some(result.rationale));
                    }
                    Err(message) => error.set(Some(message)),
                }
                recommending.set(false);
            });
        }
    };

    let selected_count = Memo::new(move |_| {
        let stack = stack.get();
        [
            stack.frontend,
            stack.backend,
            stack.database,
            stack.deployment,
        ]
        .iter()
        .filter(|value| !value.is_empty() && *value != "ai-pilih")
        .count()
    });

    let layer_views = move || {
        LAYERS
            .into_iter()
            .map(|(key, ms, en)| {
                let key_owned = key.to_string();
                let value = Memo::new(move |_| {
                    let stack = stack.get();
                    match key_owned.as_str() {
                        "frontend" => stack.frontend.clone(),
                        "backend" => stack.backend.clone(),
                        "database" => stack.database.clone(),
                        _ => stack.deployment.clone(),
                    }
                });
                let key_for_select = key.to_string();
                let on_select = Callback::new(move |value: String| {
                    let key = key_for_select.clone();
                    stack.update(|stack| match key.as_str() {
                        "frontend" => stack.frontend = value.clone(),
                        "backend" => stack.backend = value.clone(),
                        "database" => stack.database = value.clone(),
                        _ => stack.deployment = value.clone(),
                    });
                });
                let label_text = lang.get_untracked().pick(ms, en).to_string();
                let choices: Vec<String> = options_for(key).iter().map(|s| s.to_string()).collect();
                view! {
                    <TechCombobox
                        label=label_text
                        value=value
                        options=choices
                        on_select=on_select
                    />
                }
            })
            .collect_view()
    };

    let on_next = {
        let ctx = ctx.clone();
        move |_| {
            saving.set(true);
            save_and_goto(&ctx, json!({ "techStack": stack.get_untracked() }), 4);
        }
    };

    let progress = move || {
        fill(
            &strings(lang.get()).tech_chosen,
            &[("count", &selected_count.get().to_string())],
        )
    };

    view! {
        <div class="step-page">
            <SectionHeader
                title=Signal::derive(move || strings(lang.get()).tech_title.to_string())
                subtitle=Signal::derive(move || strings(lang.get()).tech_subtitle.to_string())
            />

            <div class="mode-grid">
                <button
                    class=move || if mode_ai.get() { "mode-card active" } else { "mode-card" }
                    on:click=move |_| mode_ai.set(true)
                >
                    <Icon name="sparkles"/>
                    <strong>{move || strings(lang.get()).tech_ai_title}</strong>
                    <span class="muted small">{move || strings(lang.get()).tech_ai_desc}</span>
                </button>
                <button
                    class=move || if mode_ai.get() { "mode-card" } else { "mode-card active" }
                    on:click=move |_| mode_ai.set(false)
                >
                    <Icon name="settings"/>
                    <strong>{move || strings(lang.get()).tech_manual_title}</strong>
                    <span class="muted small">{move || strings(lang.get()).tech_manual_desc}</span>
                </button>
            </div>

            <Show when=move || mode_ai.get()>
                <button class="btn primary" on:click={
                    let recommend = recommend.clone();
                    move |ev| recommend(ev)
                } disabled=move || recommending.get()>
                    <Icon name="sparkles"/>
                    {move || if recommending.get() {
                        strings(lang.get()).tech_recommending.to_string()
                    } else {
                        strings(lang.get()).tech_recommend.to_string()
                    }}
                </button>
                {move || rationale.get().map(|text| view! {
                    <p class="rationale"><Icon name="sparkles" size=16/>" "{text}</p>
                })}
            </Show>

            {move || error.get().map(|message| view! {
                <p class="alert error"><Icon name="alert"/>" "{message}</p>
            })}

            <div class="layer-grid">{layer_views}</div>

            <p class="muted small">{progress}</p>

            <StepperFooter
                next_label=Signal::derive(move || strings(lang.get()).tech_next.to_string())
                on_next=Callback::new(on_next)
                busy=Signal::derive(move || recommending.get())
            />
        </div>
    }
}

#[component]
fn TechCombobox(
    #[prop(into)] label: String,
    #[prop(into)] value: Memo<String>,
    #[prop(into)] options: Vec<String>,
    #[prop(into)] on_select: Callback<String>,
) -> impl IntoView {
    let store = use_store();
    let lang = store.lang;
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());

    let choose = move |option: String| {
        on_select.run(option);
        query.set(String::new());
        open.set(false);
    };

    let menu = move || {
        if !open.get() {
            return ().into_any();
        }
        let needle = query.get().to_lowercase();
        let matches: Vec<String> = options
            .iter()
            .filter(|option| needle.is_empty() || option.to_lowercase().contains(&needle))
            .cloned()
            .collect();
        let current = value.get();
        let custom = query.get().trim().to_string();
        let has_custom = !custom.is_empty()
            && !matches
                .iter()
                .any(|option| option.eq_ignore_ascii_case(&custom));

        let items: Vec<AnyView> = matches
            .into_iter()
            .map(|option| {
                let option_for_click = option.clone();
                let class = if option == current {
                    "combobox-option active"
                } else {
                    "combobox-option"
                };
                view! {
                    <li>
                        <button class=class on:click=move |_| choose(option_for_click.clone())>
                            {option}
                        </button>
                    </li>
                }
                .into_any()
            })
            .collect();

        let custom_item: AnyView = if has_custom {
            let custom_for_click = custom.clone();
            view! {
                <li>
                    <button class="combobox-option custom" on:click=move |_| choose(custom_for_click.clone())>
                        {format!("+ {custom}")}
                    </button>
                </li>
            }
            .into_any()
        } else {
            ().into_any()
        };

        view! {
            <ul class="combobox-menu">
                {items}
                {custom_item}
            </ul>
        }
        .into_any()
    };

    view! {
        <div class="combobox">
            <label class="field">
                <span>{label}</span>
                <div class="combobox-control">
                    <input
                        class="combobox-input"
                        placeholder=move || strings(lang.get()).tech_search
                        prop:value=move || if open.get() { query.get() } else { value.get() }
                        on:focus=move |_| open.set(true)
                        on:input=move |ev| {
                            query.set(target_value(&ev));
                            open.set(true);
                        }
                    />
                    <button class="icon-btn sm" on:click=move |_| open.update(|flag| *flag = !*flag)>
                        <Icon name="chevron-down" size=14/>
                    </button>
                </div>
            </label>
            {menu}
        </div>
    }
}
