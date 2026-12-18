use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use wasm_bindgen::JsCast;

use crate::components::{status_label, ErrorAlert, Spinner, TopBar};
use crate::pages::admin::AdminWorkspace;
use crate::i18n::{strings, RAIL_STEPS, STARTERS};
use crate::icons::Icon;
use crate::store::use_store;
use crate::types::{DashboardData, DashboardPlanSummary};
use crate::utils::Lang;

#[derive(Clone, Copy, PartialEq, Eq)]
enum StageFilter {
    All,
    Draft,
    PrdReady,
    TasksActive,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LangFilter {
    All,
    Ms,
    En,
}

fn format_date_short(iso: &str) -> String {
    iso.split('T').next().unwrap_or(iso).to_string()
}

fn step_badge(lang: Lang, step: i64) -> String {
    let idx = step.clamp(1, 6) as usize;
    if let Some(meta) = RAIL_STEPS.iter().find(|r| r.index == idx) {
        format!("{:02} {}", idx - 1, lang.pick(meta.ms, meta.en))
    } else {
        format!("{:02}", idx.saturating_sub(1))
    }
}

fn matches_filters(
    plan: &DashboardPlanSummary,
    query: &str,
    stage: StageFilter,
    lang_filter: LangFilter,
) -> bool {
    match lang_filter {
        LangFilter::All => {}
        LangFilter::Ms if plan.language != "ms" => return false,
        LangFilter::En if plan.language != "en" => return false,
        _ => {}
    }

    match stage {
        StageFilter::All => {}
        StageFilter::Draft if plan.document_count > 0 || plan.task_count > 0 => return false,
        StageFilter::PrdReady if plan.document_count == 0 => return false,
        StageFilter::TasksActive if plan.task_count == 0 => return false,
        _ => {}
    }

    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }

    let title_hit = plan
        .title
        .as_deref()
        .is_some_and(|t| t.to_ascii_lowercase().contains(&q));
    let idea_hit = plan.idea.to_ascii_lowercase().contains(&q);
    let stack_hit = plan
        .stack_tags
        .iter()
        .any(|tag| tag.to_ascii_lowercase().contains(&q));
    let model_hit = plan
        .model_name
        .as_deref()
        .is_some_and(|m| m.to_ascii_lowercase().contains(&q));

    title_hit || idea_hit || stack_hit || model_hit
}

#[component]
pub fn DashboardPage() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;

    let data: RwSignal<Option<DashboardData>> = RwSignal::new(None);
    let loading = RwSignal::new(true);
    let error: RwSignal<Option<String>> = RwSignal::new(None);
    let refresh_tick = RwSignal::new(0u64);

    let search = RwSignal::new(String::new());
    let stage_filter = RwSignal::new(StageFilter::All);
    let lang_filter = RwSignal::new(LangFilter::All);
    let confirm_delete_id: RwSignal<Option<String>> = RwSignal::new(None);
    let deleting_id: RwSignal<Option<String>> = RwSignal::new(None);
    let navigate = use_navigate();

    Effect::new(move |_| {
        if store.session_loaded.get() && store.user.get().is_none() {
            store.auth_open.set(true);
            navigate("/", Default::default());
        }
    });

    Effect::new(move |_| {
        let _tick = refresh_tick.get();
        let _user = store.user.get();
        if store.user.get().is_none() {
            loading.set(false);
            return;
        }
        loading.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            match crate::api::get_dashboard().await {
                Ok(d) => {
                    data.set(Some(d));
                    error.set(None);
                }
                Err(e) => error.set(Some(e)),
            }
            loading.set(false);
        });
    });

    let trigger_delete = move |plan_id: String| {
        if deleting_id.get_untracked().is_some() {
            return;
        }
        if confirm_delete_id.get_untracked().as_deref() != Some(plan_id.as_str()) {
            confirm_delete_id.set(Some(plan_id));
            return;
        }
        deleting_id.set(Some(plan_id.clone()));
        confirm_delete_id.set(None);
        leptos::task::spawn_local(async move {
            match crate::api::delete_plan(&plan_id).await {
                Ok(()) => {
                    data.update(|slot| {
                        if let Some(d) = slot.as_mut() {
                            d.plans.retain(|p| p.id != plan_id);
                        }
                    });
                    store.notify(lang.get_untracked().pick("Pelan dipadamkan", "Plan deleted"));
                    refresh_tick.update(|n| *n += 1);
                }
                Err(err) => store.notify(err),
            }
            deleting_id.set(None);
        });
    };

    view! {
        <Show
            when=move || store.user.get().is_some()
            fallback=move || view! {
                <div class="page-shell dash-page-shell">
                    <TopBar/>
                    <div class="center-pad tall">
                        <Spinner label=strings(lang.get()).common_loading.to_string()/>
                    </div>
                </div>
            }
        >
        <div class="page-shell dash-page-shell">
            <TopBar/>
            <main class="dash-studio dashboard-page">
                <header class="dash-hero">
                    <div class="dash-hero-copy">
                        <div class="dash-eyebrow-row">
                            <span class="dash-eyebrow">{move || strings(lang.get()).dash_oss_badge}</span>
                            <span class="dash-local-pill">
                                <Icon name="database" size=13/>
                                <span>{move || lang.get().pick("Sesi Pengguna Disahkan", "Authenticated User Session")}</span>
                            </span>
                        </div>
                        <h1>{move || strings(lang.get()).dash_title}</h1>
                        <p class="muted dash-hero-sub">{move || strings(lang.get()).dash_subtitle}</p>
                    </div>
                    <div class="dash-hero-actions">
                        <button
                            type="button"
                            class="btn ghost sm dash-model-btn"
                            on:click=move |_| store.drawer_open.set(true)
                        >
                            <span class=move || if store.is_llm_ready() { "dot ok" } else { "dot" }></span>
                            <span class="mono small">{move || store.active_display_name()}</span>
                            <Icon name="settings" size=14/>
                        </button>
                        <button
                            type="button"
                            class="icon-btn"
                            title=move || lang.get().pick("Muat semula ruang kerja", "Refresh workspace")
                            aria-label=move || lang.get().pick("Muat semula ruang kerja", "Refresh workspace")
                            on:click=move |_| refresh_tick.update(|n| *n += 1)
                        >
                            <Icon name="refresh"/>
                        </button>
                        <a class="btn primary" href="/">
                            <Icon name="plus" size=16/>
                            <span>{move || strings(lang.get()).dash_plans_create}</span>
                        </a>
                    </div>
                </header>

                {move || if loading.get() && data.get().is_none() {
                    view! {
                        <div class="dash-state-box">
                            <Spinner label=strings(lang.get()).common_loading.to_string()/>
                        </div>
                    }.into_any()
                } else if let Some(err) = error.get() {
                    view! {
                        <div class="dash-state-box">
                            <ErrorAlert message=err/>
                        </div>
                    }.into_any()
                } else if let Some(d) = data.get() {
                    let stats = d.stats.clone();
                    let all_plans = d.plans.clone();
                    let total_plans = stats.total_plans;
                    let prd_ready_plans = stats.prd_ready_plans;
                    let total_prds = stats.total_prds;
                    let total_features = stats.total_features;
                    let total_tasks = stats.total_tasks;
                    let done_tasks = stats.done_tasks;
                    let task_pct: i64 = if total_tasks > 0 {
                        (done_tasks * 100) / total_tasks
                    } else {
                        0
                    };

                    let draft_count = all_plans
                        .iter()
                        .filter(|p| p.document_count == 0 && p.task_count == 0)
                        .count();
                    let prd_count = all_plans.iter().filter(|p| p.document_count > 0).count();
                    let tasks_count = all_plans.iter().filter(|p| p.task_count > 0).count();

                    let plans_for_grid = all_plans.clone();

                    view! {
                        <div class="dash-content">
                            <section class="dash-kpi-strip" aria-label="Workspace Telemetry">
                                <div class="dash-kpi-cell">
                                    <div class="dash-kpi-top">
                                        <span class="dash-kpi-code mono">"01"</span>
                                        <span class="dash-kpi-label">{move || lang.get().pick("Pelan Aktif", "Active Plans")}</span>
                                        <Icon name="doc" size=15/>
                                    </div>
                                    <div class="dash-kpi-val tabular">{total_plans}</div>
                                    <div class="dash-kpi-foot muted small">
                                        {move || format!(
                                            "{prd_ready_plans} {}",
                                            lang.get().pick("sedia PRD", "PRD ready")
                                        )}
                                    </div>
                                </div>

                                <div class="dash-kpi-cell">
                                    <div class="dash-kpi-top">
                                        <span class="dash-kpi-code mono">"02"</span>
                                        <span class="dash-kpi-label">{move || strings(lang.get()).dash_prds_label}</span>
                                        <Icon name="sparkles" size=15/>
                                    </div>
                                    <div class="dash-kpi-val tabular">{total_prds}</div>
                                    <div class="dash-kpi-foot muted small">
                                        {move || strings(lang.get()).dash_quota_unlimited}
                                    </div>
                                </div>

                                <div class="dash-kpi-cell">
                                    <div class="dash-kpi-top">
                                        <span class="dash-kpi-code mono">"03"</span>
                                        <span class="dash-kpi-label">{move || lang.get().pick("Modul Ciri", "Feature Modules")}</span>
                                        <Icon name="tree" size=15/>
                                    </div>
                                    <div class="dash-kpi-val tabular">{total_features}</div>
                                    <div class="dash-kpi-foot muted small">
                                        {move || lang.get().pick("Dipetakan merentas pelan", "Mapped across plans")}
                                    </div>
                                </div>

                                <div class="dash-kpi-cell">
                                    <div class="dash-kpi-top">
                                        <span class="dash-kpi-code mono">"04"</span>
                                        <span class="dash-kpi-label">{move || lang.get().pick("Kemajuan Tugas", "Task Progress")}</span>
                                        <Icon name="tasks" size=15/>
                                    </div>
                                    <div class="dash-kpi-val-row">
                                        <span class="dash-kpi-val tabular">{format!("{done_tasks}/{total_tasks}")}</span>
                                        <span class="dash-kpi-pct mono">{format!("{task_pct}%")}</span>
                                    </div>
                                    <div class="dash-progress-track" aria-hidden="true">
                                        <div class="dash-progress-fill" style=format!("width:{}%;", task_pct.clamp(0, 100))></div>
                                    </div>
                                </div>
                            </section>

                            <section class="dash-toolbar" aria-label="Filter plans">
                                <div class="dash-search-box">
                                    <Icon name="search" size=15/>
                                    <input
                                        type="search"
                                        class="dash-search-input"
                                        aria-label=move || lang.get().pick("Cari pelan", "Search plans")
                                        placeholder=move || lang.get().pick(
                                            "Cari tajuk, idea, model atau teknologi...",
                                            "Search title, idea, model or stack..."
                                        )
                                        prop:value=move || search.get()
                                        on:input=move |ev| {
                                            if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                search.set(el.value());
                                            }
                                        }
                                    />
                                </div>

                                <div class="dash-filter-groups">
                                    <div class="dash-filter-pills" role="group" aria-label="Stage filter">
                                        <button
                                            type="button"
                                            class=move || if stage_filter.get() == StageFilter::All { "dash-filter-btn active" } else { "dash-filter-btn" }
                                            on:click=move |_| stage_filter.set(StageFilter::All)
                                        >
                                            <span>{move || lang.get().pick("Semua", "All")}</span>
                                            <span class="mono">{all_plans.len()}</span>
                                        </button>
                                        <button
                                            type="button"
                                            class=move || if stage_filter.get() == StageFilter::Draft { "dash-filter-btn active" } else { "dash-filter-btn" }
                                            on:click=move |_| stage_filter.set(StageFilter::Draft)
                                        >
                                            <span>{move || lang.get().pick("Draf", "Draft")}</span>
                                            <span class="mono">{draft_count}</span>
                                        </button>
                                        <button
                                            type="button"
                                            class=move || if stage_filter.get() == StageFilter::PrdReady { "dash-filter-btn active" } else { "dash-filter-btn" }
                                            on:click=move |_| stage_filter.set(StageFilter::PrdReady)
                                        >
                                            <span>{move || lang.get().pick("PRD Sedia", "PRD Ready")}</span>
                                            <span class="mono">{prd_count}</span>
                                        </button>
                                        <button
                                            type="button"
                                            class=move || if stage_filter.get() == StageFilter::TasksActive { "dash-filter-btn active" } else { "dash-filter-btn" }
                                            on:click=move |_| stage_filter.set(StageFilter::TasksActive)
                                        >
                                            <span>{move || lang.get().pick("Tugas Aktif", "Tasks Active")}</span>
                                            <span class="mono">{tasks_count}</span>
                                        </button>
                                    </div>

                                    <div class="dash-lang-pills" role="group" aria-label="Language filter">
                                        <button
                                            type="button"
                                            class=move || if lang_filter.get() == LangFilter::All { "dash-filter-btn active" } else { "dash-filter-btn" }
                                            on:click=move |_| lang_filter.set(LangFilter::All)
                                        >
                                            {move || lang.get().pick("Semua", "All")}
                                        </button>
                                        <button
                                            type="button"
                                            class=move || if lang_filter.get() == LangFilter::Ms { "dash-filter-btn active" } else { "dash-filter-btn" }
                                            on:click=move |_| lang_filter.set(LangFilter::Ms)
                                        >"BM"</button>
                                        <button
                                            type="button"
                                            class=move || if lang_filter.get() == LangFilter::En { "dash-filter-btn active" } else { "dash-filter-btn" }
                                            on:click=move |_| lang_filter.set(LangFilter::En)
                                        >"EN"</button>
                                    </div>
                                </div>
                            </section>

                            <section class="dash-plans-section" id="dash-plans">
                                {move || {
                                    let q = search.get();
                                    let sf = stage_filter.get();
                                    let lf = lang_filter.get();
                                    let filtered: Vec<DashboardPlanSummary> = plans_for_grid
                                        .iter()
                                        .filter(|p| matches_filters(p, &q, sf, lf))
                                        .cloned()
                                        .collect();

                                    if plans_for_grid.is_empty() {
                                        view! {
                                            <div class="dash-empty-panel">
                                                <div class="dash-empty-copy">
                                                    <span class="dash-empty-kicker mono">"00 · READY"</span>
                                                    <h2>{move || strings(lang.get()).dash_plans_empty}</h2>
                                                    <p class="muted">{move || strings(lang.get()).dash_oss_note}</p>
                                                </div>
                                                <a class="btn primary" href="/">
                                                    <Icon name="plus" size=16/>
                                                    <span>{move || strings(lang.get()).dash_plans_create}</span>
                                                </a>
                                            </div>
                                        }.into_any()
                                    } else if filtered.is_empty() {
                                        view! {
                                            <div class="dash-empty-panel">
                                                <div class="dash-empty-copy">
                                                    <h2>{move || lang.get().pick("Tiada pelan sepadan dengan penapis", "No plans match your filter")}</h2>
                                                    <p class="muted">{move || lang.get().pick("Cuba kata kunci lain atau tetapkan semula penapis.", "Try a different keyword or clear active filters.")}</p>
                                                </div>
                                                <button
                                                    type="button"
                                                    class="btn ghost"
                                                    on:click=move |_| {
                                                        search.set(String::new());
                                                        stage_filter.set(StageFilter::All);
                                                        lang_filter.set(LangFilter::All);
                                                    }
                                                >
                                                    {move || lang.get().pick("Set semula penapis", "Reset filters")}
                                                </button>
                                            </div>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <div class="dash-plan-grid">
                                                {filtered.into_iter().map(|p| {
                                                    let plan_id = p.id.clone();
                                                    let delete_id = p.id.clone();
                                                    let confirm_check_id = p.id.clone();
                                                    let busy_check_id = p.id.clone();

                                                    let title = p
                                                        .title
                                                        .clone()
                                                        .filter(|s| !s.trim().is_empty())
                                                        .unwrap_or_else(|| {
                                                            let excerpt: String = p.idea.chars().take(68).collect();
                                                            if p.idea.chars().count() > 68 {
                                                                format!("{excerpt}...")
                                                            } else {
                                                                excerpt
                                                            }
                                                        });
                                                    let idea_excerpt: String = {
                                                        let s: String = p.idea.chars().take(132).collect();
                                                        if p.idea.chars().count() > 132 {
                                                            format!("{s}...")
                                                        } else {
                                                            s
                                                        }
                                                    };
                                                    let plan_href = format!("/plans/{}", plan_id);
                                                    let prd_href = format!("/plans/{}?step=5", plan_id);
                                                    let tasks_href = format!("/plans/{}/tasks", plan_id);

                                                    let step = p.step;
                                                    let status = p.status.clone();
                                                    let status_cls = match status.as_str() {
                                                        "ready" | "completed" => "dash-status-pill ready",
                                                        "generating" => "dash-status-pill generating",
                                                        _ => "dash-status-pill draft",
                                                    };
                                                    let plan_lang = p.language.to_uppercase();
                                                    let updated = format_date_short(&p.updated_at);
                                                    let stack_tags = p.stack_tags.clone();
                                                    let doc_count = p.document_count;
                                                    let latest_ver = p.latest_version;
                                                    let feat_count = p.feature_count;
                                                    let t_count = p.task_count;
                                                    let t_done = p.done_task_count;
                                                    let t_pct = if t_count > 0 { (t_done * 100) / t_count } else { 0 };
                                                    let model_label = p
                                                        .model_name
                                                        .clone()
                                                        .filter(|s| !s.trim().is_empty());
                                                    let show_tasks_btn = step >= 5 || t_count > 0;
                                                    let show_prd_btn = doc_count > 0;

                                                    view! {
                                                        <article class="dash-plan-item dash-plan-card">
                                                            <div class="dash-card-top">
                                                                <div class="dash-card-badges">
                                                                    <span class="dash-step-tag mono">{move || step_badge(lang.get(), step)}</span>
                                                                    <span class=status_cls>{move || status_label(lang.get(), &status)}</span>
                                                                </div>
                                                                <div class="dash-card-meta-right mono small">
                                                                    <span class="dash-lang-tag">{plan_lang}</span>
                                                                    <span class="muted tabular">{updated}</span>
                                                                </div>
                                                            </div>

                                                            <div class="dash-card-body">
                                                                <a class="dash-plan-title" href=plan_href.clone()>{title}</a>
                                                                <p class="dash-card-idea muted small">{idea_excerpt}</p>

                                                                <div class="dash-stack-row">
                                                                    {if stack_tags.is_empty() {
                                                                        view! {
                                                                            <span class="dash-stack-chip muted">{move || lang.get().pick("Timbunan fleksibel", "Flexible stack")}</span>
                                                                        }.into_any()
                                                                    } else {
                                                                        stack_tags.into_iter().map(|tag| view! {
                                                                            <span class="dash-stack-chip mono">{tag}</span>
                                                                        }).collect_view().into_any()
                                                                    }}
                                                                </div>
                                                            </div>

                                                            <div class="dash-card-telemetry">
                                                                <div class="dash-telemetry-items">
                                                                    <span class="dash-tel-item">
                                                                        <Icon name="tree" size=13/>
                                                                        <strong class="tabular">{feat_count}</strong>
                                                                        <span class="muted">{move || lang.get().pick("ciri", "features")}</span>
                                                                    </span>
                                                                    <span class="dash-tel-item">
                                                                        <Icon name="doc" size=13/>
                                                                        <strong class="tabular">{doc_count}</strong>
                                                                        <span class="muted">
                                                                            {match latest_ver {
                                                                                Some(v) => format!("PRD v{v}"),
                                                                                None => "PRD".to_string(),
                                                                            }}
                                                                        </span>
                                                                    </span>
                                                                    <span class="dash-tel-item">
                                                                        <Icon name="tasks" size=13/>
                                                                        <strong class="tabular">{format!("{t_done}/{t_count}")}</strong>
                                                                        <span class="muted">{move || lang.get().pick("tugas", "tasks")}</span>
                                                                    </span>
                                                                    {model_label.map(|m| {
                                                                        let m_title = m.clone();
                                                                        view! {
                                                                            <span class="dash-tel-model mono muted" title=m_title>{m}</span>
                                                                        }
                                                                    })}
                                                                </div>
                                                                {(t_count > 0).then(|| view! {
                                                                    <div class="dash-card-progress" aria-hidden="true">
                                                                        <div class="dash-card-progress-fill" style=format!("width:{}%;", t_pct.clamp(0, 100))></div>
                                                                    </div>
                                                                })}
                                                            </div>

                                                            <div class="dash-card-actions">
                                                                <div class="dash-card-links">
                                                                    <a class="btn ghost sm" href=plan_href>
                                                                        <span>{move || strings(lang.get()).dash_open_plan}</span>
                                                                        <Icon name="arrow-right" size=14/>
                                                                    </a>
                                                                    {show_prd_btn.then(|| view! {
                                                                        <a class="btn ghost sm" href=prd_href>
                                                                            <Icon name="doc" size=14/>
                                                                            <span>"PRD"</span>
                                                                        </a>
                                                                    })}
                                                                    {show_tasks_btn.then(|| view! {
                                                                        <a class="btn ghost sm" href=tasks_href>
                                                                            <Icon name="board" size=14/>
                                                                            <span>{move || lang.get().pick("Handoff", "Handoff")}</span>
                                                                        </a>
                                                                    })}
                                                                </div>

                                                                <button
                                                                    type="button"
                                                                    class=move || if confirm_delete_id.get().as_deref() == Some(confirm_check_id.as_str()) {
                                                                        "btn ghost sm dash-del-btn armed"
                                                                    } else {
                                                                        "btn ghost sm dash-del-btn"
                                                                    }
                                                                    disabled=move || deleting_id.get().as_deref() == Some(busy_check_id.as_str())
                                                                    on:click=move |_| trigger_delete(delete_id.clone())
                                                                    title=move || lang.get().pick("Padam pelan", "Delete plan")
                                                                >
                                                                    <Icon name="trash" size=14/>
                                                                    <span>
                                                                        {move || if confirm_delete_id.get().as_deref() == Some(plan_id.as_str()) {
                                                                            lang.get().pick("Pasti?", "Confirm?")
                                                                        } else {
                                                                            lang.get().pick("Padam", "Delete")
                                                                        }}
                                                                    </span>
                                                                </button>
                                                            </div>
                                                        </article>
                                                    }
                                                }).collect_view()}
                                            </div>
                                        }.into_any()
                                    }
                                }}
                            </section>

                            <section class="dash-bottom-band" aria-label="Open Source Capabilities & Quick Start">
                                <div class="dash-oss-panel">
                                    <div class="dash-oss-panel-head">
                                        <span class="dash-eyebrow">{move || strings(lang.get()).dash_oss_badge}</span>
                                        <a class="muted small" href="/terms">{move || strings(lang.get()).terms_link}</a>
                                    </div>
                                    <p class="dash-oss-panel-copy">{move || strings(lang.get()).dash_oss_note}</p>
                                    <div class="dash-cap-list">
                                        <span class="dash-cap-chip">
                                            <Icon name="key" size=13/>
                                            <span>{move || lang.get().pick("BYOM Tempatan", "Local BYOM")}</span>
                                        </span>
                                        <span class="dash-cap-chip">
                                            <Icon name="printer" size=13/>
                                            <span>{move || lang.get().pick("Eksport PDF & MD", "PDF & MD Export")}</span>
                                        </span>
                                        <span class="dash-cap-chip">
                                            <Icon name="board" size=13/>
                                            <span>{move || lang.get().pick("Handoff Ejen Penuh", "Full Agent Handoff")}</span>
                                        </span>
                                    </div>
                                </div>

                                <div class="dash-quick-panel">
                                    <div class="dash-quick-head">
                                        <strong>{move || lang.get().pick("Mula Pantas dari Templat", "Quick Start from Templates")}</strong>
                                        <a class="small" href="/">{move || lang.get().pick("Buka studio ->", "Open studio ->")}</a>
                                    </div>
                                    <div class="dash-quick-grid">
                                        {STARTERS.into_iter().enumerate().map(|(i, tpl)| {
                                            let ms_idea = tpl.ms_idea;
                                            let en_idea = tpl.en_idea;
                                            view! {
                                                <button
                                                    type="button"
                                                    class="dash-quick-card"
                                                    on:click=move |_| {
                                                        let cur_lang = lang.get_untracked();
                                                        let idea_text = cur_lang.pick(ms_idea, en_idea).to_string();
                                                        let byom = store.effective_byom();
                                                        leptos::task::spawn_local(async move {
                                                            match crate::api::create_plan(
                                                                &idea_text,
                                                                cur_lang.as_str(),
                                                                None,
                                                                &byom,
                                                            ).await {
                                                                Ok(plan_id) => {
                                                                    if let Some(win) = web_sys::window() {
                                                                        let _ = win.location().set_href(&format!("/plans/{plan_id}"));
                                                                    }
                                                                }
                                                                Err(e) => store.notify(e),
                                                            }
                                                        });
                                                    }
                                                >
                                                    <span class="mono small muted">{format!("{:02}", i + 1)}</span>
                                                    <span class="dash-quick-title">{move || lang.get().pick(tpl.ms_label, tpl.en_label)}</span>
                                                    <Icon name="arrow-right" size=13/>
                                                </button>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                            </section>
                        </div>
                    }.into_any()
                } else {
                    view! { <></> }.into_any()
                }}
            </main>
            <Show when=move || store.user.get().is_some_and(|u| u.role == "admin")>
                <main class="dash-studio admin-dashboard-section">
                    <AdminWorkspace/>
                </main>
            </Show>
        </div>
        </Show>
    }
}
