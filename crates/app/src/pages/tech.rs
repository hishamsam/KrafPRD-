use leptos::prelude::*;
use serde_json::json;

use crate::components::*;
use crate::i18n::{fill, strings, TECH_LAYERS};
use crate::icons::Icon;
use crate::pages::wizard::{save_and_goto, use_plan, StepperFooter};
use crate::store::use_store;
use crate::types::*;
use crate::utils::*;

fn options_for(key: &str) -> &'static [&'static str] {
    match key {
        "frontend" => &[
            "Next.js",
            "TanStack Start",
            "React (Vite)",
            "Remix / React Router v7",
            "Vue 3 (Vite)",
            "Nuxt",
            "SvelteKit",
            "Angular",
            "SolidStart",
            "Qwik",
            "Astro",
            "HTMX + Alpine.js",
            "Flutter",
            "React Native (Expo)",
            "Tauri (Desktop / Mobile)",
            "Leptos (Rust WASM)",
            "Dioxus (Rust)",
            "Yew (Rust WASM)",
        ],
        "backend" => &[
            "Laravel Rust (laravel-rust)",
            "Rust (Axum)",
            "Rust (Actix Web)",
            "Rust (Rocket / Loco)",
            "PHP (Laravel)",
            "Node.js (Fastify)",
            "Node.js (Express)",
            "Hono (TypeScript / Edge)",
            "ElysiaJS (Bun)",
            "NestJS",
            "Python (FastAPI)",
            "Python (Django)",
            "Go (Chi / Fiber)",
            "Go (Gin / Echo)",
            "Elixir (Phoenix)",
            "Java (Spring Boot)",
            "Ruby on Rails",
            ".NET (ASP.NET Core)",
            "Supabase (BaaS)",
            "Convex (Realtime BaaS)",
            "Appwrite (BaaS)",
            "Firebase",
        ],
        "database" => &[
            "PostgreSQL",
            "Neon (Serverless Postgres)",
            "Supabase (Postgres)",
            "MySQL / MariaDB",
            "PlanetScale (Vitess)",
            "SQLite",
            "Turso (libSQL / Edge SQLite)",
            "Cloudflare D1",
            "MongoDB",
            "Redis",
            "Upstash Redis",
            "SurrealDB",
            "Firebase Firestore",
            "DynamoDB",
            "CockroachDB",
            "ClickHouse",
            "DuckDB",
        ],
        "auth" => &[
            "Better Auth",
            "Clerk",
            "Auth.js (NextAuth)",
            "Supabase Auth",
            "Firebase Auth",
            "Lucia / Arctic (OAuth)",
            "WorkOS / AuthKit",
            "Keycloak (Self-hosted OIDC)",
            "Auth0",
            "Kinde",
            "Passkeys / WebAuthn + JWT",
            "Custom Session / Argon2 + HttpOnly Cookie",
        ],
        _ => &[
            "Vercel",
            "Laravel Cloud",
            "Railway",
            "Fly.io",
            "Cloudflare Pages / Workers",
            "Coolify (Self-hosted PaaS)",
            "Dokploy (Self-hosted PaaS)",
            "Docker / VPS",
            "Hetzner + Docker",
            "Netlify",
            "Render",
            "AWS (EC2 / ECS)",
            "Google Cloud Run",
            "Azure App Service",
            "DigitalOcean",
            "Deno Deploy",
            "Kubernetes",
        ],
    }
}

fn clean_tech_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("ai-pilih")
        || trimmed.eq_ignore_ascii_case("null")
        || trimmed.eq_ignore_ascii_case("undefined")
        || trimmed.eq_ignore_ascii_case("n/a")
    {
        String::new()
    } else {
        trimmed.to_string()
    }
}

#[component]
pub fn TechStep() -> impl IntoView {
    let store = use_store();
    let ctx = use_plan();
    let payload = ctx.payload;
    let lang = ctx.lang;
    let plan_id = ctx.plan_id.clone();

    let mut initial_stack = payload.get_untracked().plan.tech_stack;
    initial_stack.frontend = clean_tech_value(&initial_stack.frontend);
    initial_stack.backend = clean_tech_value(&initial_stack.backend);
    initial_stack.database = clean_tech_value(&initial_stack.database);
    initial_stack.auth = clean_tech_value(&initial_stack.auth);
    initial_stack.deployment = clean_tech_value(&initial_stack.deployment);

    let stack = RwSignal::new(initial_stack);
    let recommending = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let rationale = RwSignal::new(Option::<String>::None);
    let error = RwSignal::new(Option::<String>::None);
    let mode_ai = RwSignal::new(true);

    let recommend = {
        let plan_id = plan_id.clone();
        move |_| {
            if recommending.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            recommending.set(true);
            error.set(None);
            leptos::task::spawn_local(async move {
                match crate::api::recommend_tech(&plan_id, &byom).await {
                    Ok(result) => {
                        stack.set(TechStack {
                            frontend: clean_tech_value(&result.frontend),
                            backend: clean_tech_value(&result.backend),
                            database: clean_tech_value(&result.database),
                            auth: clean_tech_value(&result.auth),
                            deployment: clean_tech_value(&result.deployment),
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
            stack.auth,
            stack.deployment,
        ]
        .iter()
        .filter(|value| !clean_tech_value(value).is_empty())
        .count()
    });

    let layer_views = move || {
        TECH_LAYERS
            .into_iter()
            .map(|layer| {
                let key = layer.key;
                let icon_name = layer.icon;
                let ms = layer.ms_label;
                let en = layer.en_label;
                let ms_desc = layer.ms_desc;
                let en_desc = layer.en_desc;
                let key_owned = key.to_string();
                let value = Memo::new(move |_| {
                    let stack = stack.get();
                    match key_owned.as_str() {
                        "frontend" => stack.frontend.clone(),
                        "backend" => stack.backend.clone(),
                        "database" => stack.database.clone(),
                        "auth" => stack.auth.clone(),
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
                        "auth" => stack.auth = value.clone(),
                        _ => stack.deployment = value.clone(),
                    });
                });
                let label_text = Signal::derive(move || lang.get().pick(ms, en).to_string());
                let desc_text = Signal::derive(move || lang.get().pick(ms_desc, en_desc).to_string());
                let choices: Vec<String> = options_for(key).iter().map(|s| s.to_string()).collect();
                view! {
                    <TechLayerCard
                        icon=icon_name
                        label=label_text
                        description=desc_text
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
            let next_step = payload.get_untracked().plan.step.max(4);
            save_and_goto(
                &ctx,
                json!({ "techStack": stack.get_untracked(), "step": next_step }),
                4,
            );
        }
    };

    let progress = move || {
        fill(
            &strings(lang.get()).tech_chosen,
            &[("count", &selected_count.get().to_string())],
        )
    };

    let summary_pills = move || {
        let current = stack.get();
        TECH_LAYERS
            .into_iter()
            .map(|layer| {
                let key = layer.key;
                let icon_name = layer.icon;
                let ms = layer.ms_label;
                let en = layer.en_label;
                let val = clean_tech_value(match key {
                    "frontend" => current.frontend.as_str(),
                    "backend" => current.backend.as_str(),
                    "database" => current.database.as_str(),
                    "auth" => current.auth.as_str(),
                    _ => current.deployment.as_str(),
                });
                let unset = val.is_empty();
                view! {
                    <div class=if unset { "stack-chip unset" } else { "stack-chip" }>
                        <Icon name=icon_name size=14/>
                        <span class="stack-chip-layer">{move || lang.get().pick(ms, en)}</span>
                        <strong>{if unset { strings(lang.get()).tech_ai_auto.to_string() } else { val }}</strong>
                    </div>
                }
            })
            .collect_view()
    };

    view! {
        <div class="step-page">
            <div class="step-header-row">
                <SectionHeader
                    title=Signal::derive(move || strings(lang.get()).tech_title.to_string())
                    subtitle=Signal::derive(move || strings(lang.get()).tech_subtitle.to_string())
                />
                <span class="badge">{progress}</span>
            </div>

            <div class="mode-grid">
                <button
                    class=move || if mode_ai.get() { "mode-card active" } else { "mode-card" }
                    on:click=move |_| mode_ai.set(true)
                >
                    <span class="mode-icon"><Icon name="layers" size=16/></span>
                    <div class="mode-copy">
                        <strong>{move || strings(lang.get()).tech_ai_title}</strong>
                        <span class="muted small">{move || strings(lang.get()).tech_ai_desc}</span>
                    </div>
                </button>
                <button
                    class=move || if mode_ai.get() { "mode-card" } else { "mode-card active" }
                    on:click=move |_| mode_ai.set(false)
                >
                    <span class="mode-icon"><Icon name="settings" size=16/></span>
                    <div class="mode-copy">
                        <strong>{move || strings(lang.get()).tech_manual_title}</strong>
                        <span class="muted small">{move || strings(lang.get()).tech_manual_desc}</span>
                    </div>
                </button>
            </div>

            <Show when=move || mode_ai.get()>
                <div class="tech-ai-panel">
                    <div class="tech-ai-head">
                        <div class="tech-ai-copy">
                            <strong>{move || strings(lang.get()).tech_rationale_title}</strong>
                            <p class="muted small">{move || strings(lang.get()).tech_ai_hint}</p>
                        </div>
                        <button
                            class="btn primary"
                            on:click={
                                let recommend = recommend.clone();
                                move |ev| recommend(ev)
                            }
                            disabled=move || recommending.get()
                        >
                            {move || if recommending.get() {
                                view! { <span class="spinner sm"></span> }.into_any()
                            } else {
                                view! { <Icon name="layers" size=16/> }.into_any()
                            }}
                            {move || if recommending.get() {
                                strings(lang.get()).tech_recommending.to_string()
                            } else {
                                strings(lang.get()).tech_recommend.to_string()
                            }}
                        </button>
                    </div>
                    {move || rationale.get().map(|text| view! {
                        <div class="rationale">
                            <Icon name="check" size=16/>
                            <div>
                                <strong>{move || strings(lang.get()).tech_rationale_title}</strong>
                                <p>{text}</p>
                            </div>
                        </div>
                    })}
                </div>
            </Show>

            {move || error.get().map(|message| view! { <ErrorAlert message=message/> })}

            <div class="stack-summary">{summary_pills}</div>

            <div class="layer-grid">{layer_views}</div>

            <StepperFooter
                next_label=Signal::derive(move || strings(lang.get()).tech_next.to_string())
                on_next=Callback::new(on_next)
                busy=Signal::derive(move || recommending.get() || saving.get())
            />
        </div>
    }
}

#[component]
fn TechLayerCard(
    icon: &'static str,
    #[prop(into)] label: Signal<String>,
    #[prop(into)] description: Signal<String>,
    #[prop(into)] value: Memo<String>,
    #[prop(into)] options: Vec<String>,
    #[prop(into)] on_select: Callback<String>,
) -> impl IntoView {
    let store = use_store();
    let lang = store.lang;
    let open = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    let quick_picks: Vec<String> = options.iter().take(3).cloned().collect();

    let choose = move |option: String| {
        on_select.run(option);
        query.set(String::new());
        open.set(false);
    };

    let display_value = move || clean_tech_value(&value.get());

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
                        <button
                            class=class
                            on:mousedown=|ev: web_sys::MouseEvent| ev.prevent_default()
                            on:click=move |_| choose(option_for_click.clone())
                        >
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
                    <button
                        class="combobox-option custom"
                        on:mousedown=|ev: web_sys::MouseEvent| ev.prevent_default()
                        on:click=move |_| choose(custom_for_click.clone())
                    >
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
        <div class="layer-card">
            <div class="layer-card-head">
                <span class="layer-icon"><Icon name=icon size=18/></span>
                <div class="layer-meta">
                    <strong>{move || label.get()}</strong>
                    <span class="muted small">{move || description.get()}</span>
                </div>
                {move || (!display_value().is_empty()).then(|| view! {
                    <button
                        class="icon-btn sm"
                        title=move || strings(lang.get()).tech_clear
                        on:click=move |_| on_select.run("ai-pilih".to_string())
                    >
                        <Icon name="x" size=13/>
                    </button>
                })}
            </div>

            <div class="combobox">
                <div class="combobox-control">
                    <input
                        class="combobox-input"
                        type="text"
                        autocomplete="off"
                        placeholder=move || strings(lang.get()).tech_search
                        prop:value=move || if open.get() { query.get() } else { display_value() }
                        on:focus=move |_| open.set(true)
                        on:blur=move |_| open.set(false)
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            if ev.key() == "Escape" {
                                open.set(false);
                            }
                        }
                        on:input=move |ev| {
                            query.set(target_value(&ev));
                            open.set(true);
                        }
                    />
                    <button
                        class="icon-btn sm"
                        on:mousedown=|ev: web_sys::MouseEvent| ev.prevent_default()
                        on:click=move |_| open.update(|flag| *flag = !*flag)
                    >
                        <Icon name="chevron-down" size=14/>
                    </button>
                </div>
                {menu}
            </div>

            <div class="quick-picks">
                {quick_picks.into_iter().map(|pick| {
                    let pick_click = pick.clone();
                    let pick_active = pick.clone();
                    view! {
                        <button
                            class=move || if value.get() == pick_active { "quick-chip active" } else { "quick-chip" }
                            on:click=move |_| on_select.run(pick_click.clone())
                        >
                            {pick}
                        </button>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}
