use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use crate::components::{start_subscription_checkout, status_label, ErrorAlert, Spinner, TopBar};
use crate::i18n::{fill, strings, sub_status_label, tier_label};
use crate::icons::Icon;
use crate::store::use_store;
use crate::types::DashboardData;

fn format_date_short(iso: &str) -> String {
    iso.split('T').next().unwrap_or(iso).to_string()
}

#[component]
pub fn DashboardPage() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;
    let query = use_query_map();

    let data: RwSignal<Option<DashboardData>> = RwSignal::new(None);
    let loading = RwSignal::new(false);
    let error: RwSignal<Option<String>> = RwSignal::new(None);
    let billing_busy = RwSignal::new(false);

    Effect::new(move |_| {
        let checkout = query.get().get("checkout");
        if let Some(status) = checkout {
            let t = strings(lang.get_untracked());
            if status == "success" {
                store.notify(t.dash_checkout_success);
            } else if status == "canceled" {
                store.notify(t.dash_checkout_canceled);
            }
        }
    });

    Effect::new(move |_| {
        let current_user = store.user.get();
        if current_user.is_none() {
            data.set(None);
            error.set(None);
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

    let start_subscribe = move |_| {
        start_subscription_checkout(store, billing_busy);
    };

    let open_portal = move |_| {
        if billing_busy.get_untracked() {
            return;
        }
        billing_busy.set(true);
        leptos::task::spawn_local(async move {
            match crate::api::create_portal_session().await {
                Ok(url) => {
                    if let Some(w) = web_sys::window() {
                        let _ = w.location().set_href(&url);
                    }
                }
                Err(e) => store.notify(e),
            }
            billing_busy.set(false);
        });
    };

    view! {
        <div class="page-shell">
            <TopBar/>
            <main class="dashboard-page">
                <header class="dashboard-header">
                    <div>
                        <h1>{move || strings(lang.get()).dash_title}</h1>
                        <p class="muted">{move || strings(lang.get()).dash_subtitle}</p>
                    </div>
                    <div class="dashboard-header-actions">
                        {move || store.user.get().filter(|u| u.role == "admin").map(|_| view! {
                            <a class="btn ghost sm admin-link" href="/admin">
                                {move || strings(lang.get()).nav_admin}
                            </a>
                        })}
                        <a class="btn ghost sm" href="/">
                            <Icon name="plus" size=15/>
                            {move || strings(lang.get()).dash_plans_create}
                        </a>
                    </div>
                </header>

                {move || if store.user.get().is_none() {
                    view! {
                        <section class="dashboard-card auth-gate-card">
                            <p>{move || strings(lang.get()).dash_sign_in_prompt}</p>
                            <button
                                type="button"
                                class="btn primary"
                                on:click=move |_| store.auth_open.set(true)
                            >
                                {move || strings(lang.get()).auth_sign_in}
                            </button>
                        </section>
                    }.into_any()
                } else if loading.get() && data.get().is_none() {
                    view! {
                        <div class="center-pad">
                            <Spinner label=strings(lang.get()).common_loading.to_string()/>
                        </div>
                    }.into_any()
                } else if let Some(err) = error.get() {
                    view! { <ErrorAlert message=err/> }.into_any()
                } else if let Some(d) = data.get() {
                    let email = d.user.email.clone();
                    let tier_str = d.effective_tier.clone();
                    let sub_status = d.user.subscription_status.clone();
                    let period_end = d.user.current_period_end.clone();
                    let is_premium = d.is_premium;
                    let remaining = d.remaining_free_prds.unwrap_or(0);
                    let limit = d.free_prd_limit;
                    let used = d.prd_generations_used;
                    let quota_pct = if limit > 0 {
                        ((used as f64 / limit as f64) * 100.0).clamp(0.0, 100.0) as u32
                    } else {
                        100
                    };
                    let quota_full = !is_premium && remaining == 0;
                    let payments_enabled = d.payments_enabled;
                    let has_customer = d.has_stripe_customer;
                    let plans = d.plans.clone();
                    let plan_count = plans.len();

                    view! {
                        <div class="dashboard-grid">
                            <section class="dashboard-card dash-account-card">
                                <div class="dash-card-head">
                                    <div class="dash-identity">
                                        <span class="muted small">{move || strings(lang.get()).auth_email}</span>
                                        <h2 class="dash-email">{email}</h2>
                                    </div>
                                    <span class=move || if is_premium { "tier-badge premium" } else { "tier-badge free" }>
                                        {move || tier_label(lang.get(), &tier_str)}
                                    </span>
                                </div>

                                <div class="dash-stats">
                                    <div class="dash-stat">
                                        <span class="muted small">{move || strings(lang.get()).dash_sub_status}</span>
                                        <strong>{move || sub_status_label(lang.get(), &sub_status)}</strong>
                                    </div>
                                    <div class="dash-stat">
                                        <span class="muted small">{move || strings(lang.get()).dash_next_due}</span>
                                        <strong class="tabular">
                                            {move || match period_end.as_deref() {
                                                Some(dt) if !dt.is_empty() => format_date_short(dt),
                                                _ => strings(lang.get()).dash_no_due_date.to_string(),
                                            }}
                                        </strong>
                                    </div>
                                    <div class="dash-stat dash-stat-wide">
                                        <div class="dash-quota-row">
                                            <span class="muted small">{move || strings(lang.get()).dash_quota_label}</span>
                                            <strong class="tabular">
                                                {move || if is_premium {
                                                    strings(lang.get()).dash_quota_unlimited.to_string()
                                                } else {
                                                    fill(
                                                        strings(lang.get()).dash_quota_remaining,
                                                        &[
                                                            ("remaining", &remaining.to_string()),
                                                            ("limit", &limit.to_string()),
                                                            ("used", &used.to_string()),
                                                        ],
                                                    )
                                                }}
                                            </strong>
                                        </div>
                                        {(!is_premium).then(|| view! {
                                            <div class="dash-quota-bar" aria-hidden="true">
                                                <div
                                                    class=if quota_full { "dash-quota-fill full" } else { "dash-quota-fill" }
                                                    style=format!("width: {quota_pct}%")
                                                ></div>
                                            </div>
                                        })}
                                    </div>
                                </div>

                                <div class="dash-billing-actions">
                                    {(!is_premium).then(|| view! {
                                        <div class="dash-upgrade-box">
                                            <p class="muted small">{move || strings(lang.get()).dash_upgrade_note}</p>
                                            {if payments_enabled {
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="btn primary"
                                                        disabled=move || billing_busy.get()
                                                        on:click=start_subscribe
                                                    >
                                                        <Icon name="sparkles" size=15/>
                                                        {move || if billing_busy.get() {
                                                            strings(lang.get()).common_loading
                                                        } else {
                                                            strings(lang.get()).dash_upgrade_cta
                                                        }}
                                                    </button>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <span class="muted small">{move || strings(lang.get()).dash_billing_disabled}</span>
                                                }.into_any()
                                            }}
                                        </div>
                                    })}

                                    {has_customer.then(|| view! {
                                        <button
                                            type="button"
                                            class="btn ghost"
                                            disabled=move || billing_busy.get()
                                            on:click=open_portal
                                        >
                                            {move || strings(lang.get()).dash_portal_cta}
                                        </button>
                                    })}
                                </div>
                            </section>

                            <section class="dashboard-card dash-plans-card">
                                <div class="dash-plans-head">
                                    <h2>{move || strings(lang.get()).dash_plans_title}</h2>
                                    <span class="dash-count-pill tabular">{plan_count}</span>
                                </div>
                                {if plans.is_empty() {
                                    view! {
                                        <div class="dash-empty">
                                            <p class="muted">{move || strings(lang.get()).dash_plans_empty}</p>
                                            <a class="btn primary sm" href="/">
                                                {move || strings(lang.get()).dash_plans_create}
                                            </a>
                                        </div>
                                    }.into_any()
                                } else {
                                    view! {
                                        <ul class="dashboard-plans">
                                            {plans.into_iter().map(|p| {
                                                let title = p
                                                    .title
                                                    .clone()
                                                    .filter(|s| !s.trim().is_empty())
                                                    .unwrap_or_else(|| p.idea.chars().take(72).collect());
                                                let plan_href = format!("/plans/{}", p.id);
                                                let doc_count = p.document_count;
                                                let status = p.status.clone();
                                                let updated = format_date_short(&p.updated_at);
                                                let plan_lang = p.language.to_uppercase();
                                                view! {
                                                    <li class="dash-plan-item">
                                                        <div class="dash-plan-meta">
                                                            <a class="dash-plan-title" href=plan_href.clone()>{title}</a>
                                                            <div class="dash-plan-sub muted small">
                                                                <span>{move || status_label(lang.get(), &status)}</span>
                                                                <span>" · "</span>
                                                                <span>{plan_lang}</span>
                                                                <span>" · "</span>
                                                                <span>{move || fill(strings(lang.get()).dash_prd_versions, &[("count", &doc_count.to_string())])}</span>
                                                                <span>" · "</span>
                                                                <span>{updated}</span>
                                                            </div>
                                                        </div>
                                                        <a class="btn ghost sm" href=plan_href>
                                                            {move || strings(lang.get()).dash_open_plan}
                                                        </a>
                                                    </li>
                                                }
                                            }).collect_view()}
                                        </ul>
                                    }.into_any()
                                }}
                            </section>
                        </div>
                    }.into_any()
                } else {
                    view! { <></> }.into_any()
                }}
            </main>
        </div>
    }
}
