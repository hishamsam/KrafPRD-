use leptos::prelude::*;
use leptos_router::hooks::use_query_map;
use wasm_bindgen::JsCast;

use crate::components::{start_subscription_checkout, status_label, ErrorAlert, Spinner, TopBar};
use crate::i18n::{fill, strings, sub_status_label, tier_label};
use crate::icons::Icon;
use crate::pages::admin::{AdminSection, AdminWorkspace};
use crate::store::use_store;
use crate::types::DashboardData;

#[derive(Clone, Copy, PartialEq, Eq)]
enum DashTab {
    Overview,
    AdminAnalyticsUsers,
    AdminPaymentsSettings,
}

fn format_date_short(iso: &str) -> String {
    iso.split('T').next().unwrap_or(iso).to_string()
}

#[component]
pub fn DashboardPage() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;
    let query = use_query_map();

    let start_admin = web_sys::window()
        .and_then(|w| w.location().pathname().ok())
        .as_deref()
        == Some("/admin");

    let active_tab = RwSignal::new(if start_admin {
        DashTab::AdminAnalyticsUsers
    } else {
        DashTab::Overview
    });
    let data: RwSignal<Option<DashboardData>> = RwSignal::new(None);
    let loading = RwSignal::new(false);
    let error: RwSignal<Option<String>> = RwSignal::new(None);
    let billing_busy = RwSignal::new(false);
    let payment_ref = RwSignal::new(String::new());
    let payment_busy = RwSignal::new(false);
    let show_manual_renew = RwSignal::new(false);
    let refresh_tick = RwSignal::new(0u64);

    Effect::new(move |_| {
        if store.user.get().is_some_and(|u| u.role != "admin") {
            active_tab.set(DashTab::Overview);
        }
    });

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
        let _tick = refresh_tick.get();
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

    let submit_manual_qr = move |ev: web_sys::SubmitEvent| {
        ev.prevent_default();
        if payment_busy.get_untracked() {
            return;
        }
        let ref_val = payment_ref.get_untracked().trim().to_string();
        if ref_val.is_empty() {
            return;
        }
        payment_busy.set(true);
        leptos::task::spawn_local(async move {
            match crate::api::submit_manual_payment(&ref_val).await {
                Ok(_) => {
                    payment_ref.set(String::new());
                    store.notify(strings(lang.get_untracked()).qr_submitted_ok);
                    if let Ok(fresh) = crate::api::get_dashboard().await {
                        data.set(Some(fresh));
                    }
                }
                Err(e) => store.notify(e),
            }
            payment_busy.set(false);
        });
    };

    view! {
        <div class="page-shell dash-page-shell">
            <TopBar/>
            {move || if store.user.get().is_none() {
                view! {
                    <main class="dash-gate-wrap">
                        <section class="dashboard-card auth-gate-card">
                            <h1>{move || strings(lang.get()).dash_title}</h1>
                            <p class="muted">{move || strings(lang.get()).dash_sign_in_prompt}</p>
                            <button
                                type="button"
                                class="btn primary"
                                on:click=move |_| store.auth_open.set(true)
                            >
                                {move || strings(lang.get()).auth_sign_in}
                            </button>
                        </section>
                    </main>
                }.into_any()
            } else if loading.get() && data.get().is_none() {
                view! {
                    <main class="dash-gate-wrap">
                        <div class="center-pad">
                            <Spinner label=strings(lang.get()).common_loading.to_string()/>
                        </div>
                    </main>
                }.into_any()
            } else if let Some(err) = error.get() {
                view! {
                    <main class="dash-gate-wrap">
                        <ErrorAlert message=err/>
                    </main>
                }.into_any()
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
                let manual_cfg = d.manual_payment_config.clone().unwrap_or_default();
                let payment_requests = d.payment_requests.clone();
                let has_pending_manual = payment_requests.iter().any(|r| r.status == "pending");
                let is_manual_subscriber = is_premium && tier_str == "subscription" && !has_customer;
                let plans = d.plans.clone();
                let plan_count = plans.len();
                let is_admin = d.user.role == "admin";
                let email_sidebar = email.clone();
                let initial = email
                    .chars()
                    .next()
                    .unwrap_or('U')
                    .to_uppercase()
                    .to_string();
                let tier_sidebar = tier_str.clone();
                let tier_kpi = tier_str.clone();
                let is_free_premium_tier = tier_str == "free_premium";
                let sub_status_kpi = sub_status.clone();
                let sub_status_for_sub = sub_status.clone();
                let period_end_kpi = period_end.clone();

                view! {
                    <main class="dash-shell">
                        <aside class="dash-rail">
                            <div class="dash-rail-brand">
                                <span class="dash-rail-brand-name">{move || lang.get().pick("Akaun", "Account")}</span>
                                <span class="dash-rail-tier">{move || tier_label(lang.get(), &tier_sidebar)}</span>
                            </div>

                            <nav class="dash-rail-nav" aria-label="Dashboard">
                                <div class="admin-sidebar-group">
                                    <span class="admin-sidebar-heading">{move || lang.get().pick("Menu utama", "Main menu")}</span>
                                    <button
                                        type="button"
                                        class=move || if active_tab.get() == DashTab::Overview { "admin-nav-item active" } else { "admin-nav-item" }
                                        on:click=move |_| active_tab.set(DashTab::Overview)
                                    >
                                        <Icon name="board" size=16/>
                                        <span>{move || lang.get().pick("Ringkasan Akaun", "Account Overview")}</span>
                                    </button>
                                    {(!is_premium).then(|| view! {
                                        <a
                                            class="admin-nav-item"
                                            href="#dash-billing"
                                            on:click=move |_| active_tab.set(DashTab::Overview)
                                        >
                                            <Icon name="receipt" size=16/>
                                            <span>{move || strings(lang.get()).qr_pay_title}</span>
                                        </a>
                                    })}
                                    <a
                                        class="admin-nav-item"
                                        href="#dash-plans"
                                        on:click=move |_| active_tab.set(DashTab::Overview)
                                    >
                                        <Icon name="doc" size=16/>
                                        <span>{move || strings(lang.get()).dash_plans_title}</span>
                                        <span class="dash-rail-count tabular">{plan_count}</span>
                                    </a>
                                </div>

                                {is_admin.then(|| view! {
                                    <div class="admin-sidebar-group">
                                        <span class="admin-sidebar-heading">{move || lang.get().pick("Pentadbir", "Admin")}</span>
                                        <button
                                            type="button"
                                            class=move || if active_tab.get() == DashTab::AdminAnalyticsUsers { "admin-nav-item active" } else { "admin-nav-item" }
                                            on:click=move |_| active_tab.set(DashTab::AdminAnalyticsUsers)
                                        >
                                            <Icon name="graph" size=16/>
                                            <span>{move || lang.get().pick("Analitik & Pengguna", "Analytics & Users")}</span>
                                        </button>
                                        <button
                                            type="button"
                                            class=move || if active_tab.get() == DashTab::AdminPaymentsSettings { "admin-nav-item active" } else { "admin-nav-item" }
                                            on:click=move |_| active_tab.set(DashTab::AdminPaymentsSettings)
                                        >
                                            <Icon name="settings" size=16/>
                                            <span>{move || lang.get().pick("Pembayaran & Tetapan", "Payments & Settings")}</span>
                                        </button>
                                    </div>
                                })}

                                <div class="admin-sidebar-group">
                                    <span class="admin-sidebar-heading">{move || lang.get().pick("Ruang kerja", "Workspace")}</span>
                                    <a class="admin-nav-item" href="/">
                                        <Icon name="plus" size=16/>
                                        <span>{move || strings(lang.get()).dash_plans_create}</span>
                                    </a>
                                </div>
                            </nav>

                            <div class="dash-rail-foot">
                                <div class="dash-rail-user">
                                    <span class="dash-rail-avatar" aria-hidden="true">{initial}</span>
                                    <div class="dash-rail-user-meta">
                                        <span class="dash-rail-email" title=email_sidebar.clone()>{email_sidebar.clone()}</span>
                                        <span class="dash-rail-quota tabular">
                                            {move || if is_premium {
                                                format!("∞ · {}", strings(lang.get()).dash_quota_unlimited)
                                            } else {
                                                format!("{remaining} / {limit} PRD")
                                            }}
                                        </span>
                                    </div>
                                </div>
                            </div>
                        </aside>

                        <div class="dash-main" id="dash-overview">
                            <header class="dash-main-head">
                                <div>
                                    <h1>
                                        {move || match active_tab.get() {
                                            DashTab::Overview => strings(lang.get()).dash_title,
                                            DashTab::AdminAnalyticsUsers | DashTab::AdminPaymentsSettings => strings(lang.get()).admin_title,
                                        }}
                                    </h1>
                                    <p class="muted">
                                        {move || match active_tab.get() {
                                            DashTab::Overview => strings(lang.get()).dash_subtitle,
                                            DashTab::AdminAnalyticsUsers | DashTab::AdminPaymentsSettings => strings(lang.get()).admin_subtitle,
                                        }}
                                    </p>
                                </div>
                                <div class="dashboard-header-actions">
                                    <a class="btn primary sm" href="/">
                                        <Icon name="plus" size=16/>
                                        {move || strings(lang.get()).dash_plans_create}
                                    </a>
                                </div>
                            </header>

                            {is_admin.then(|| {
                                let admin_section = Signal::derive(move || match active_tab.get() {
                                    DashTab::AdminPaymentsSettings => AdminSection::PaymentsSettings,
                                    _ => AdminSection::AnalyticsUsers,
                                });
                                let on_admin_change = Callback::new(move |()| {
                                    refresh_tick.update(|n| *n += 1);
                                });
                                view! {
                                    <div style:display=move || if active_tab.get() != DashTab::Overview { "block" } else { "none" }>
                                        <AdminWorkspace section=admin_section on_change=on_admin_change/>
                                    </div>
                                }
                            })}

                            <div
                                class="dash-overview-pane"
                                style:display=move || if active_tab.get() == DashTab::Overview || !is_admin { "flex" } else { "none" }
                            >

                            <section class="dash-summary-grid" aria-label="Account Summary">
                                <div class="dash-summary-cell">
                                    <div class="dash-summary-top">
                                        <span class="dash-summary-label">{move || strings(lang.get()).auth_email}</span>
                                        <span class=move || if is_premium { "tier-badge premium" } else { "tier-badge free" }>
                                            {move || tier_label(lang.get(), &tier_kpi)}
                                        </span>
                                    </div>
                                    <div class="dash-summary-val dash-email" title=email.clone()>{email.clone()}</div>
                                    <div class="dash-summary-sub muted small">
                                        {move || if is_admin {
                                            lang.get().pick("Akses Pentadbir & Pengguna", "Admin & User Access")
                                        } else {
                                            lang.get().pick("Akaun Google disahkan", "Verified Google account")
                                        }}
                                    </div>
                                </div>

                                <div class="dash-summary-cell">
                                    <div class="dash-summary-top">
                                        <span class="dash-summary-label">{move || strings(lang.get()).dash_sub_status}</span>
                                    </div>
                                    <div class="dash-summary-val">
                                        {move || {
                                            let l = lang.get();
                                            let t = strings(l);
                                            if matches!(sub_status_kpi.as_str(), "active" | "trialing") {
                                                sub_status_label(l, &sub_status_kpi)
                                            } else if is_free_premium_tier {
                                                t.dash_status_free_premium
                                            } else if sub_status_kpi == "expired" {
                                                t.dash_status_expired
                                            } else if has_pending_manual {
                                                t.dash_status_pending_manual
                                            } else {
                                                sub_status_label(l, &sub_status_kpi)
                                            }
                                        }}
                                    </div>
                                    <div class="dash-summary-sub muted small">
                                        {move || {
                                            let l = lang.get();
                                            let t = strings(l);
                                            let date_opt = period_end_kpi
                                                .as_deref()
                                                .filter(|s| !s.trim().is_empty())
                                                .map(format_date_short);
                                            if matches!(sub_status_for_sub.as_str(), "active" | "trialing") {
                                                match date_opt {
                                                    Some(d) => fill(t.dash_valid_until, &[("date", &d)]),
                                                    None => t.dash_active_no_expiry.to_string(),
                                                }
                                            } else if is_free_premium_tier {
                                                t.dash_free_premium_note.to_string()
                                            } else if sub_status_for_sub == "expired" {
                                                match date_opt {
                                                    Some(d) => fill(t.dash_ended_on, &[("date", &d)]),
                                                    None => t.dash_no_due_date.to_string(),
                                                }
                                            } else if has_pending_manual {
                                                t.dash_pending_manual_note.to_string()
                                            } else {
                                                match date_opt {
                                                    Some(d) => fill(t.dash_ended_on, &[("date", &d)]),
                                                    None => t.dash_no_due_date.to_string(),
                                                }
                                            }
                                        }}
                                    </div>
                                </div>

                                <div class="dash-summary-cell">
                                    <div class="dash-summary-top">
                                        <span class="dash-summary-label">{move || strings(lang.get()).dash_quota_label}</span>
                                        <span class="dash-count-pill tabular">{plan_count} " " {move || lang.get().pick("pelan", "plans")}</span>
                                    </div>
                                    <div class="dash-summary-val tabular">
                                        {move || if is_premium {
                                            "∞".to_string()
                                        } else {
                                            format!("{remaining} / {limit}")
                                        }}
                                    </div>
                                    <div class="dash-summary-sub muted small">
                                        {if is_premium {
                                            view! {
                                                <span>{move || strings(lang.get()).dash_quota_unlimited}</span>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <div class="dash-quota-bar" aria-hidden="true">
                                                    <div
                                                        class=if quota_full { "dash-quota-fill full" } else { "dash-quota-fill" }
                                                        style=format!("width: {quota_pct}%")
                                                    ></div>
                                                </div>
                                                <span class="muted small">
                                                    {move || fill(strings(lang.get()).dash_quota_remaining, &[
                                                        ("remaining", &remaining.to_string()),
                                                        ("limit", &limit.to_string()),
                                                        ("used", &used.to_string()),
                                                    ])}
                                                </span>
                                            }.into_any()
                                        }}
                                    </div>
                                </div>
                            </section>

                            {((!is_premium) || is_manual_subscriber || !payment_requests.is_empty() || has_customer).then(|| view! {
                                <section class="dashboard-card" id="dash-billing">
                                    <div class="dash-billing-actions">
                                    {is_manual_subscriber.then(|| view! {
                                        <div class="dash-renew-bar">
                                            <button
                                                type="button"
                                                class="btn ghost sm"
                                                on:click=move |_| show_manual_renew.update(|v| *v = !*v)
                                            >
                                                {move || if show_manual_renew.get() {
                                                    strings(lang.get()).dash_renew_hide_btn
                                                } else {
                                                    strings(lang.get()).dash_renew_manual_btn
                                                }}
                                            </button>
                                        </div>
                                    })}
                                    {move || ((!is_premium) || (is_manual_subscriber && show_manual_renew.get())).then(|| {
                                        let price = if manual_cfg.price_rm.trim().is_empty() {
                                            "12".to_string()
                                        } else {
                                            manual_cfg.price_rm.clone()
                                        };
                                        let qr_url = manual_cfg.qr_image_url.clone();
                                        let acct_name = manual_cfg.account_name.clone();
                                        let instr = manual_cfg.instructions.clone();
                                        let wa = manual_cfg.whatsapp.clone();
                                        view! {
                                            <div class="dash-upgrade-box">
                                                <div class="qr-box-head">
                                                    <strong>{move || strings(lang.get()).qr_pay_title}</strong>
                                                    <span class="tier-badge premium tabular">
                                                        "RM " {price} " / " {move || lang.get().pick("bulan", "mo")}
                                                    </span>
                                                </div>
                                                <p class="muted small">{move || strings(lang.get()).dash_upgrade_note}</p>

                                                {if !qr_url.trim().is_empty() {
                                                    view! {
                                                        <div class="qr-preview-wrap">
                                                            <img class="qr-preview-img" src=qr_url alt="QR Payment"/>
                                                            {(!acct_name.trim().is_empty()).then(|| view! {
                                                                <span class="small muted"><strong>{acct_name}</strong></span>
                                                            })}
                                                        </div>
                                                    }.into_any()
                                                } else {
                                                    view! {
                                                        <p class="muted small">{move || strings(lang.get()).qr_not_configured}</p>
                                                    }.into_any()
                                                }}

                                                {(!instr.trim().is_empty()).then(|| view! {
                                                    <p class="small">{instr}</p>
                                                })}

                                                {(!wa.trim().is_empty()).then(|| view! {
                                                    <p class="small muted">"WhatsApp: " <strong>{wa}</strong></p>
                                                })}

                                                <form class="qr-submit-form" on:submit=submit_manual_qr>
                                                    <label class="field">
                                                        <span>{move || strings(lang.get()).qr_ref_label}</span>
                                                        <input
                                                            type="text"
                                                            required=true
                                                            placeholder=move || strings(lang.get()).qr_ref_placeholder
                                                            prop:value=move || payment_ref.get()
                                                            on:input=move |ev| {
                                                                if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                    payment_ref.set(el.value());
                                                                }
                                                            }
                                                        />
                                                    </label>
                                                    <button
                                                        type="submit"
                                                        class="btn primary"
                                                        disabled=move || payment_busy.get()
                                                    >
                                                        {move || if payment_busy.get() {
                                                            strings(lang.get()).common_loading
                                                        } else {
                                                            strings(lang.get()).qr_submit_btn
                                                        }}
                                                    </button>
                                                </form>

                                                {payments_enabled.then(|| view! {
                                                    <button
                                                        type="button"
                                                        class="btn ghost sm"
                                                        disabled=move || billing_busy.get()
                                                        on:click=start_subscribe
                                                    >
                                                        {move || if billing_busy.get() {
                                                            strings(lang.get()).common_loading
                                                        } else {
                                                            strings(lang.get()).dash_upgrade_cta
                                                        }}
                                                    </button>
                                                })}
                                            </div>
                                        }
                                    })}

                                    {(!payment_requests.is_empty()).then(|| view! {
                                        <div class="qr-history-box">
                                            <span class="muted small"><strong>{move || strings(lang.get()).qr_history_title}</strong></span>
                                            <ul class="qr-history-list">
                                                {payment_requests.into_iter().map(|req| {
                                                    let st = req.status.clone();
                                                    let st_class = match st.as_str() {
                                                        "approved" => "qr-status-pill approved",
                                                        "rejected" => "qr-status-pill rejected",
                                                        _ => "qr-status-pill pending",
                                                    };
                                                    let date_short = format_date_short(&req.created_at);
                                                    view! {
                                                        <li class="qr-history-item">
                                                            <div>
                                                                <strong class="tabular">"RM " {req.amount_rm}</strong>
                                                                <span class="muted small">" · " {req.reference} " · " {date_short}</span>
                                                            </div>
                                                            <span class=st_class>
                                                                {move || match st.as_str() {
                                                                    "approved" => strings(lang.get()).qr_status_approved,
                                                                    "rejected" => strings(lang.get()).qr_status_rejected,
                                                                    _ => strings(lang.get()).qr_status_pending,
                                                                }}
                                                            </span>
                                                        </li>
                                                    }
                                                }).collect_view()}
                                            </ul>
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
                            })}

                            <section class="dashboard-card dash-plans-card" id="dash-plans">
                                <div class="dash-plans-head">
                                    <h2>{move || strings(lang.get()).dash_plans_title}</h2>
                                    <span class="dash-count-pill tabular">{plan_count}</span>
                                </div>
                                {if plans.is_empty() {
                                    view! {
                                        <div class="dash-empty">
                                            <p class="muted">{move || strings(lang.get()).dash_plans_empty}</p>
                                            <a class="btn primary sm" href="/">
                                                <Icon name="plus" size=16/>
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
                        </div>
                    </main>
                }.into_any()
            } else {
                view! { <></> }.into_any()
            }}
        </div>
    }
}
