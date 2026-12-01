use leptos::prelude::*;
use leptos_router::hooks::use_navigate;
use wasm_bindgen::{prelude::Closure, JsCast};

use crate::components::{ErrorAlert, Spinner, TopBar};
use crate::i18n::{strings, sub_status_label, tier_label};
use crate::icons::Icon;
use crate::store::use_store;
use crate::types::{AdminAnalytics, AdminUserSummary, ManualPaymentConfig, ManualPaymentRequest};

#[component]
pub fn AdminPage() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;
    let navigate = use_navigate();

    let analytics: RwSignal<Option<AdminAnalytics>> = RwSignal::new(None);
    let users: RwSignal<Vec<AdminUserSummary>> = RwSignal::new(Vec::new());
    let payments: RwSignal<Vec<ManualPaymentRequest>> = RwSignal::new(Vec::new());
    let limit_input = RwSignal::new("2".to_string());
    let price_rm = RwSignal::new("12".to_string());
    let qr_url = RwSignal::new(String::new());
    let account_name = RwSignal::new(String::new());
    let instructions = RwSignal::new(String::new());
    let whatsapp = RwSignal::new(String::new());
    let search_query = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let saving_limit = RwSignal::new(false);
    let busy_user: RwSignal<Option<String>> = RwSignal::new(None);
    let busy_payment: RwSignal<Option<String>> = RwSignal::new(None);
    let error: RwSignal<Option<String>> = RwSignal::new(None);

    let load_all = move |q: String| {
        loading.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            let a_res = crate::api::get_admin_analytics().await;
            let u_res = crate::api::list_admin_users(&q).await;
            let s_res = crate::api::get_admin_settings().await;
            let p_res = crate::api::list_admin_payments().await;

            match (a_res, u_res, s_res) {
                (Ok(a), Ok(u), Ok(settings)) => {
                    analytics.set(Some(a));
                    users.set(u);
                    limit_input.set(settings.free_prd_limit.to_string());
                    if let Some(mp) = settings.manual_payment {
                        price_rm.set(mp.price_rm);
                        qr_url.set(mp.qr_image_url);
                        account_name.set(mp.account_name);
                        instructions.set(mp.instructions);
                        whatsapp.set(mp.whatsapp);
                    }
                    if let Ok(p) = p_res {
                        payments.set(p);
                    }
                    error.set(None);
                }
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
                    error.set(Some(e));
                }
            }
            loading.set(false);
        });
    };

    Effect::new({
        let navigate = navigate.clone();
        move |_| {
            let current = store.user.get();
            let is_admin = current.as_ref().is_some_and(|u| u.role == "admin");
            if current.as_ref().is_some_and(|u| u.role != "admin") {
                analytics.set(None);
                users.set(Vec::new());
                payments.set(Vec::new());
                loading.set(false);
                navigate("/dashboard", Default::default());
                return;
            }
            if !is_admin {
                analytics.set(None);
                users.set(Vec::new());
                payments.set(Vec::new());
                loading.set(false);
                return;
            }
            load_all(search_query.get_untracked());
        }
    });

    let on_search = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let q = search_query.get_untracked();
        leptos::task::spawn_local(async move {
            match crate::api::list_admin_users(&q).await {
                Ok(u) => users.set(u),
                Err(e) => store.notify(e),
            }
        });
    };

    let on_save_limit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if saving_limit.get_untracked() {
            return;
        }
        let parsed = limit_input.get_untracked().trim().parse::<i64>().unwrap_or(-1);
        if parsed < 0 {
            return;
        }
        let mp = ManualPaymentConfig {
            price_rm: price_rm.get_untracked(),
            qr_image_url: qr_url.get_untracked(),
            account_name: account_name.get_untracked(),
            instructions: instructions.get_untracked(),
            whatsapp: whatsapp.get_untracked(),
        };
        saving_limit.set(true);
        leptos::task::spawn_local(async move {
            match crate::api::update_admin_settings(parsed, Some(&mp)).await {
                Ok(saved) => {
                    limit_input.set(saved.free_prd_limit.to_string());
                    if let Some(saved_mp) = saved.manual_payment {
                        price_rm.set(saved_mp.price_rm);
                        qr_url.set(saved_mp.qr_image_url);
                        account_name.set(saved_mp.account_name);
                        instructions.set(saved_mp.instructions);
                        whatsapp.set(saved_mp.whatsapp);
                    }
                    store.notify(strings(lang.get_untracked()).qr_settings_saved);
                }
                Err(e) => store.notify(e),
            }
            saving_limit.set(false);
        });
    };

    let on_qr_file = move |ev: web_sys::Event| {
        let Some(input) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        let Some(files) = input.files() else { return };
        let Some(file) = files.get(0) else { return };
        let Ok(reader) = web_sys::FileReader::new() else {
            return;
        };
        let reader_clone = reader.clone();
        let onload = Closure::<dyn FnMut()>::new(move || {
            if let Ok(result) = reader_clone.result() {
                if let Some(data_url) = result.as_string() {
                    qr_url.set(data_url);
                }
            }
        });
        reader.set_onload(Some(onload.as_ref().unchecked_ref()));
        onload.forget();
        let _ = reader.read_as_data_url(&file);
    };

    let review_payment = move |payment_id: String, approve: bool| {
        if busy_payment.get_untracked().is_some() {
            return;
        }
        busy_payment.set(Some(payment_id.clone()));
        let q = search_query.get_untracked();
        leptos::task::spawn_local(async move {
            let res = if approve {
                crate::api::approve_admin_payment(&payment_id).await
            } else {
                crate::api::reject_admin_payment(&payment_id).await
            };
            match res {
                Ok(updated) => {
                    payments.update(|list| {
                        if let Some(slot) = list.iter_mut().find(|p| p.id == updated.id) {
                            *slot = updated;
                        }
                    });
                    if let Ok(a) = crate::api::get_admin_analytics().await {
                        analytics.set(Some(a));
                    }
                    if let Ok(u) = crate::api::list_admin_users(&q).await {
                        users.set(u);
                    }
                    let msg = if approve {
                        strings(lang.get_untracked()).admin_payment_approved
                    } else {
                        strings(lang.get_untracked()).admin_payment_rejected
                    };
                    store.notify(msg);
                }
                Err(e) => store.notify(e),
            }
            busy_payment.set(None);
        });
    };

    let toggle_user_tier = move |user_id: String, current_override: String| {
        if busy_user.get_untracked().is_some() {
            return;
        }
        let next_tier = if current_override == "free_premium" {
            "free"
        } else {
            "free_premium"
        };
        busy_user.set(Some(user_id.clone()));
        leptos::task::spawn_local(async move {
            match crate::api::update_admin_user_tier(&user_id, next_tier).await {
                Ok(updated) => {
                    users.update(|list| {
                        if let Some(slot) = list.iter_mut().find(|u| u.id == updated.id) {
                            *slot = updated;
                        }
                    });
                    if let Ok(fresh_analytics) = crate::api::get_admin_analytics().await {
                        analytics.set(Some(fresh_analytics));
                    }
                    store.notify(strings(lang.get_untracked()).admin_tier_updated);
                }
                Err(e) => store.notify(e),
            }
            busy_user.set(None);
        });
    };

    view! {
        <div class="page-shell">
            <TopBar/>
            <main class="dashboard-page">
                <header class="dashboard-header">
                    <div>
                        <h1>{move || strings(lang.get()).admin_title}</h1>
                        <p class="muted">{move || strings(lang.get()).admin_subtitle}</p>
                    </div>
                    <a class="btn ghost sm" href="/dashboard">
                        {move || strings(lang.get()).admin_back_dashboard}
                    </a>
                </header>

                {move || {
                    let current = store.user.get();
                    if current.is_none() {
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
                    } else if current.as_ref().is_some_and(|u| u.role != "admin") {
                        view! {
                            <div class="center-pad">
                                <Spinner label=strings(lang.get()).common_loading.to_string()/>
                            </div>
                        }.into_any()
                    } else if loading.get() && analytics.get().is_none() {
                        view! {
                            <div class="center-pad">
                                <Spinner label=strings(lang.get()).common_loading.to_string()/>
                            </div>
                        }.into_any()
                    } else if let Some(err) = error.get() {
                        view! { <ErrorAlert message=err/> }.into_any()
                    } else {
                        let admin_email = current.as_ref().map(|u| u.email.clone()).unwrap_or_default();
                        view! {
                            <div class="admin-workbench">
                                <aside class="admin-sidebar">
                                    <div class="admin-sidebar-brand">
                                        <span class="admin-sidebar-logo"><Icon name="logo" size=18/></span>
                                        <span>"KrafPRD"</span>
                                        <span class="admin-sidebar-badge">{move || strings(lang.get()).role_admin}</span>
                                    </div>

                                    <div class="admin-sidebar-group">
                                        <span class="admin-sidebar-heading">{move || lang.get().pick("MENU UTAMA", "MAIN MENU")}</span>
                                        <a class="admin-nav-item active" href="#admin-overview">
                                            <Icon name="board" size=15/>
                                            <span>{move || strings(lang.get()).admin_analytics_title}</span>
                                        </a>
                                        <a class="admin-nav-item" href="#admin-payments">
                                            <Icon name="check" size=15/>
                                            <span>{move || strings(lang.get()).admin_payments_title}</span>
                                        </a>
                                        <a class="admin-nav-item" href="#admin-users">
                                            <Icon name="list" size=15/>
                                            <span>{move || strings(lang.get()).admin_users_title}</span>
                                        </a>
                                        <a class="admin-nav-item" href="#admin-settings">
                                            <Icon name="settings" size=15/>
                                            <span>{move || strings(lang.get()).admin_settings_title}</span>
                                        </a>
                                    </div>

                                    <div class="admin-sidebar-group">
                                        <span class="admin-sidebar-heading">{move || lang.get().pick("RUANG KERJA", "WORKSPACE")}</span>
                                        <a class="admin-nav-item" href="/dashboard">
                                            <Icon name="layout" size=15/>
                                            <span>{move || strings(lang.get()).nav_dashboard}</span>
                                        </a>
                                        <a class="admin-nav-item" href="/">
                                            <Icon name="sparkles" size=15/>
                                            <span>"Studio"</span>
                                        </a>
                                    </div>

                                    <div class="admin-sidebar-foot">
                                        <span class="admin-sidebar-heading">{move || strings(lang.get()).admin_free_limit_label}</span>
                                        <div class="admin-sidebar-foot-row">
                                            <strong class="tabular">{move || limit_input.get()}</strong>
                                            <a class="admin-sidebar-foot-cta" href="#admin-settings" aria-label="Settings">
                                                <Icon name="arrow-right" size=14/>
                                            </a>
                                        </div>
                                        <span class="admin-sidebar-email">{admin_email}</span>
                                    </div>
                                </aside>

                                <div class="admin-canvas" id="admin-overview">
                                    {move || analytics.get().map(|a| {
                                        let total_users = a.total_users.max(1);
                                        let free_pct = ((a.free_tier_users as f64 / total_users as f64) * 100.0).round() as u32;
                                        let paid_users = a.active_subscribers + a.free_premium_users;
                                        let paid_pct = ((paid_users as f64 / total_users as f64) * 100.0).round() as u32;
                                        view! {
                                            <>
                                                <div class="admin-kpi-row admin-stats-grid">
                                                    <div class="admin-kpi-card">
                                                        <div class="admin-kpi-top">
                                                            <span class="muted small">{move || strings(lang.get()).admin_stat_total_users}</span>
                                                            <span class="admin-kpi-icon"><Icon name="list" size=15/></span>
                                                        </div>
                                                        <strong class="admin-kpi-val tabular">{a.total_users}</strong>
                                                        <span class="admin-kpi-sub muted small">{move || lang.get().pick("Akaun berdaftar", "Registered accounts")}</span>
                                                    </div>
                                                    <div class="admin-kpi-card">
                                                        <div class="admin-kpi-top">
                                                            <span class="muted small">{move || strings(lang.get()).admin_stat_active_subs}</span>
                                                            <span class="admin-kpi-icon accent"><Icon name="sparkles" size=15/></span>
                                                        </div>
                                                        <strong class="admin-kpi-val tabular">{a.active_subscribers}</strong>
                                                        <span class="admin-kpi-sub muted small">"RM 12 / " {move || lang.get().pick("bulan", "mo")}</span>
                                                    </div>
                                                    <div class="admin-kpi-card">
                                                        <div class="admin-kpi-top">
                                                            <span class="muted small">{move || strings(lang.get()).admin_stat_free_tier}</span>
                                                            <span class="admin-kpi-icon"><Icon name="doc" size=15/></span>
                                                        </div>
                                                        <strong class="admin-kpi-val tabular">{a.free_tier_users}</strong>
                                                        <span class="admin-kpi-sub muted small">
                                                            {move || strings(lang.get()).admin_stat_free_premium} ": " {a.free_premium_users}
                                                        </span>
                                                    </div>
                                                    <div class="admin-kpi-card">
                                                        <div class="admin-kpi-top">
                                                            <span class="muted small">{move || strings(lang.get()).admin_stat_total_prds}</span>
                                                            <span class="admin-kpi-icon"><Icon name="graph" size=15/></span>
                                                        </div>
                                                        <strong class="admin-kpi-val tabular">{a.total_prds_generated}</strong>
                                                        <span class="admin-kpi-sub muted small">
                                                            {move || strings(lang.get()).admin_stat_total_plans} ": " {a.total_plans}
                                                        </span>
                                                    </div>
                                                </div>

                                                <div class="admin-mid-grid">
                                                    <div class="admin-left-stack">
                                                        <section class="dashboard-card admin-overview-card">
                                                            <div class="dash-plans-head">
                                                                <h2>{move || strings(lang.get()).admin_analytics_title}</h2>
                                                                <span class="dash-count-pill tabular">{a.total_users}</span>
                                                            </div>
                                                            <div class="admin-perf-split">
                                                                <div class="admin-perf-col">
                                                                    <span class="muted small">{move || strings(lang.get()).admin_stat_free_tier}</span>
                                                                    <strong class="admin-perf-pct tabular">{free_pct}"%"</strong>
                                                                    <div class="admin-perf-track">
                                                                        <div class="admin-perf-fill muted-fill" style=format!("width: {free_pct}%")></div>
                                                                    </div>
                                                                    <span class="muted small tabular">{a.free_tier_users} " / " {a.total_users}</span>
                                                                </div>
                                                                <div class="admin-perf-col">
                                                                    <span class="muted small">{move || lang.get().pick("Pelanggan + Premium", "Paid + Free Premium")}</span>
                                                                    <strong class="admin-perf-pct tabular">{paid_pct}"%"</strong>
                                                                    <div class="admin-perf-track">
                                                                        <div class="admin-perf-fill cta-fill" style=format!("width: {paid_pct}%")></div>
                                                                    </div>
                                                                    <span class="muted small tabular">{paid_users} " / " {a.total_users}</span>
                                                                </div>
                                                            </div>
                                                        </section>

                                                        <section class="dashboard-card" id="admin-payments">
                                                            <div class="dash-plans-head">
                                                                <h2>{move || strings(lang.get()).admin_payments_title}</h2>
                                                                <span class="dash-count-pill tabular">{move || payments.get().len()}</span>
                                                            </div>
                                                            {move || {
                                                                let list = payments.get();
                                                                if list.is_empty() {
                                                                    view! {
                                                                        <p class="muted">{move || strings(lang.get()).admin_payments_empty}</p>
                                                                    }.into_any()
                                                                } else {
                                                                    view! {
                                                                        <div class="admin-table-wrap">
                                                                            <table class="admin-table">
                                                                                <thead>
                                                                                    <tr>
                                                                                        <th>{move || strings(lang.get()).admin_col_email}</th>
                                                                                        <th>{move || strings(lang.get()).admin_col_amount}</th>
                                                                                        <th>{move || strings(lang.get()).admin_col_ref}</th>
                                                                                        <th>{move || strings(lang.get()).admin_col_status}</th>
                                                                                        <th>{move || strings(lang.get()).admin_col_actions}</th>
                                                                                    </tr>
                                                                                </thead>
                                                                                <tbody>
                                                                                    {list.into_iter().map(|p| {
                                                                                        let pid = p.id.clone();
                                                                                        let pid_approve = pid.clone();
                                                                                        let pid_reject = pid.clone();
                                                                                        let pid_reject_dis = pid.clone();
                                                                                        let st = p.status.clone();
                                                                                        let is_pending = st == "pending";
                                                                                        let st_class = match st.as_str() {
                                                                                            "approved" => "qr-status-pill approved",
                                                                                            "rejected" => "qr-status-pill rejected",
                                                                                            _ => "qr-status-pill pending",
                                                                                        };
                                                                                        view! {
                                                                                            <tr>
                                                                                                <td>{p.user_email}</td>
                                                                                                <td class="tabular">"RM " {p.amount_rm}</td>
                                                                                                <td><code>{p.reference}</code></td>
                                                                                                <td>
                                                                                                    <span class=st_class>
                                                                                                        {move || match st.as_str() {
                                                                                                            "approved" => strings(lang.get()).qr_status_approved,
                                                                                                            "rejected" => strings(lang.get()).qr_status_rejected,
                                                                                                            _ => strings(lang.get()).qr_status_pending,
                                                                                                        }}
                                                                                                    </span>
                                                                                                </td>
                                                                                                <td>
                                                                                                    {is_pending.then(|| view! {
                                                                                                        <div class="admin-payment-actions">
                                                                                                            <button
                                                                                                                type="button"
                                                                                                                class="btn primary sm"
                                                                                                                disabled=move || busy_payment.get().as_deref() == Some(&pid)
                                                                                                                on:click=move |_| review_payment(pid_approve.clone(), true)
                                                                                                            >
                                                                                                                {move || strings(lang.get()).admin_approve_btn}
                                                                                                            </button>
                                                                                                            <button
                                                                                                                type="button"
                                                                                                                class="btn ghost sm"
                                                                                                                disabled=move || busy_payment.get().as_deref() == Some(&pid_reject_dis)
                                                                                                                on:click=move |_| review_payment(pid_reject.clone(), false)
                                                                                                            >
                                                                                                                {move || strings(lang.get()).admin_reject_btn}
                                                                                                            </button>
                                                                                                        </div>
                                                                                                    })}
                                                                                                </td>
                                                                                            </tr>
                                                                                        }
                                                                                    }).collect_view()}
                                                                                </tbody>
                                                                            </table>
                                                                        </div>
                                                                    }.into_any()
                                                                }
                                                            }}
                                                        </section>
                                                    </div>

                                                    <section class="dashboard-card admin-settings-card" id="admin-settings">
                                                        <h2>{move || strings(lang.get()).admin_settings_title}</h2>
                                                        <form class="admin-inline-form admin-settings-form" on:submit=on_save_limit>
                                                            <label class="admin-field">
                                                                <span class="muted small">{move || strings(lang.get()).admin_free_limit_label}</span>
                                                                <input
                                                                    type="number"
                                                                    min="0"
                                                                    max="10000"
                                                                    class="admin-input"
                                                                    prop:value=move || limit_input.get()
                                                                    on:input=move |ev| {
                                                                        if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                            limit_input.set(el.value());
                                                                        }
                                                                    }
                                                                />
                                                            </label>
                                                            <label class="admin-field">
                                                                <span class="muted small">{move || strings(lang.get()).qr_price_label}</span>
                                                                <input
                                                                    type="text"
                                                                    class="admin-input"
                                                                    prop:value=move || price_rm.get()
                                                                    on:input=move |ev| {
                                                                        if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                            price_rm.set(el.value());
                                                                        }
                                                                    }
                                                                />
                                                            </label>
                                                            <label class="admin-field admin-field-full">
                                                                <span class="muted small">{move || strings(lang.get()).qr_account_label}</span>
                                                                <input
                                                                    type="text"
                                                                    class="admin-input"
                                                                    prop:value=move || account_name.get()
                                                                    on:input=move |ev| {
                                                                        if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                            account_name.set(el.value());
                                                                        }
                                                                    }
                                                                />
                                                            </label>
                                                            <label class="admin-field admin-field-full">
                                                                <span class="muted small">{move || strings(lang.get()).qr_upload_label}</span>
                                                                <input
                                                                    type="file"
                                                                    accept="image/*"
                                                                    class="admin-input"
                                                                    on:change=on_qr_file
                                                                />
                                                            </label>
                                                            <label class="admin-field admin-field-full">
                                                                <span class="muted small">{move || strings(lang.get()).qr_url_label}</span>
                                                                <input
                                                                    type="text"
                                                                    class="admin-input"
                                                                    prop:value=move || qr_url.get()
                                                                    on:input=move |ev| {
                                                                        if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                            qr_url.set(el.value());
                                                                        }
                                                                    }
                                                                />
                                                            </label>
                                                            {move || {
                                                                let src = qr_url.get();
                                                                (!src.trim().is_empty()).then(|| view! {
                                                                    <div class="admin-qr-preview">
                                                                        <img class="qr-preview-img" src=src alt="QR Preview"/>
                                                                    </div>
                                                                })
                                                            }}
                                                            <label class="admin-field admin-field-full">
                                                                <span class="muted small">{move || strings(lang.get()).qr_instructions_label}</span>
                                                                <input
                                                                    type="text"
                                                                    class="admin-input"
                                                                    prop:value=move || instructions.get()
                                                                    on:input=move |ev| {
                                                                        if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                            instructions.set(el.value());
                                                                        }
                                                                    }
                                                                />
                                                            </label>
                                                            <label class="admin-field admin-field-full">
                                                                <span class="muted small">{move || strings(lang.get()).qr_whatsapp_label}</span>
                                                                <input
                                                                    type="text"
                                                                    class="admin-input"
                                                                    prop:value=move || whatsapp.get()
                                                                    on:input=move |ev| {
                                                                        if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                                            whatsapp.set(el.value());
                                                                        }
                                                                    }
                                                                />
                                                            </label>
                                                            <button
                                                                type="submit"
                                                                class="btn primary sm"
                                                                disabled=move || saving_limit.get()
                                                            >
                                                                {move || strings(lang.get()).qr_save_settings}
                                                            </button>
                                                        </form>
                                                    </section>
                                                </div>
                                            </>
                                        }
                                    })}

                                    <section class="dashboard-card admin-users-card" id="admin-users">
                                    <div class="dash-card-head">
                                        <h2>{move || strings(lang.get()).admin_users_title}</h2>
                                        <form class="admin-search-form" on:submit=on_search>
                                            <input
                                                type="search"
                                                class="admin-input"
                                                placeholder=move || strings(lang.get()).admin_search_placeholder
                                                prop:value=move || search_query.get()
                                                on:input=move |ev| {
                                                    if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()) {
                                                        search_query.set(el.value());
                                                    }
                                                }
                                            />
                                            <button type="submit" class="btn ghost sm">
                                                {move || strings(lang.get()).admin_search_btn}
                                            </button>
                                        </form>
                                    </div>

                                    {move || {
                                        let list = users.get();
                                        if list.is_empty() {
                                            view! {
                                                <p class="muted">{move || strings(lang.get()).admin_users_empty}</p>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <div class="admin-table-wrap">
                                                    <table class="admin-table">
                                                        <thead>
                                                            <tr>
                                                                <th>{move || strings(lang.get()).admin_col_email}</th>
                                                                <th>{move || strings(lang.get()).admin_col_tier}</th>
                                                                <th>{move || strings(lang.get()).admin_col_status}</th>
                                                                <th>{move || strings(lang.get()).admin_col_prds}</th>
                                                                <th>{move || strings(lang.get()).admin_col_actions}</th>
                                                            </tr>
                                                        </thead>
                                                        <tbody>
                                                            {list.into_iter().map(|u| {
                                                                let uid = u.id.clone();
                                                                let uid_busy = u.id.clone();
                                                                let override_val = u.tier_override.clone();
                                                                let override_for_btn = u.tier_override.clone();
                                                                let eff_tier = u.effective_tier.clone();
                                                                let sub_status = u.subscription_status.clone();
                                                                let is_free_prem = override_val == "free_premium";
                                                                let is_prem = eff_tier != "free";
                                                                view! {
                                                                    <tr>
                                                                        <td>
                                                                            <span class="admin-user-email">{u.email}</span>
                                                                            {(u.role == "admin").then(|| view! {
                                                                                <span class="admin-role-tag">{move || strings(lang.get()).role_admin}</span>
                                                                            })}
                                                                        </td>
                                                                        <td>
                                                                            <span class=if is_prem { "tier-badge premium" } else { "tier-badge free" }>
                                                                                {move || tier_label(lang.get(), &eff_tier)}
                                                                            </span>
                                                                        </td>
                                                                        <td>{move || sub_status_label(lang.get(), &sub_status)}</td>
                                                                        <td>{u.prd_generations_used}</td>
                                                                        <td>
                                                                            <button
                                                                                type="button"
                                                                                class=if is_free_prem { "btn ghost sm" } else { "btn primary sm" }
                                                                                disabled=move || busy_user.get().as_deref() == Some(uid_busy.as_str())
                                                                                on:click=move |_| toggle_user_tier(uid.clone(), override_for_btn.clone())
                                                                            >
                                                                                {move || if is_free_prem {
                                                                                    strings(lang.get()).admin_revoke_premium
                                                                                } else {
                                                                                    strings(lang.get()).admin_grant_premium
                                                                                }}
                                                                            </button>
                                                                        </td>
                                                                    </tr>
                                                                }
                                                            }).collect_view()}
                                                        </tbody>
                                                    </table>
                                                </div>
                                            }.into_any()
                                        }
                                    }}
                                </section>
                                </div>
                            </div>
                        }.into_any()
                    }
                }}
            </main>
        </div>
    }
}
