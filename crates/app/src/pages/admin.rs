use leptos::prelude::*;
use wasm_bindgen::JsCast;

use crate::components::{ErrorAlert, Spinner};
use crate::i18n::strings;
use crate::icons::Icon;
use crate::pages::dashboard::DashboardPage;
use crate::store::use_store;
use crate::types::{AdminAnalytics, AdminUserSummary};

#[component]
pub fn AdminPage() -> impl IntoView {
    let store = use_store();
    view! {
        <DashboardPage/>
        <Show when=move || store.user.get().is_some_and(|u| u.role == "admin")>
            <div class="page-shell">
                <main class="dash-studio">
                    <AdminWorkspace/>
                </main>
            </div>
        </Show>
    }
}

#[component]
pub fn AdminWorkspace(#[prop(optional)] _on_change: Option<Callback<()>>) -> impl IntoView {
    let store = use_store();
    let lang = store.lang;

    let analytics: RwSignal<Option<AdminAnalytics>> = RwSignal::new(None);
    let users: RwSignal<Vec<AdminUserSummary>> = RwSignal::new(Vec::new());
    let search_query = RwSignal::new(String::new());
    let loading = RwSignal::new(false);
    let busy_user: RwSignal<Option<String>> = RwSignal::new(None);
    let error: RwSignal<Option<String>> = RwSignal::new(None);

    let notify_parent = move || {
        if let Some(cb) = _on_change {
            cb.run(());
        }
    };

    let load_all = move |q: String| {
        loading.set(true);
        error.set(None);
        leptos::task::spawn_local(async move {
            let a_res = crate::api::get_admin_analytics().await;
            let u_res = crate::api::list_admin_users(&q).await;
            match (a_res, u_res) {
                (Ok(a), Ok(u)) => {
                    analytics.set(Some(a));
                    users.set(u);
                    error.set(None);
                }
                (Err(e), _) | (_, Err(e)) => {
                    error.set(Some(e));
                }
            }
            loading.set(false);
        });
    };

    Effect::new(move |_| {
        let current = store.user.get();
        let is_admin = current.as_ref().is_some_and(|u| u.role == "admin");
        if !is_admin {
            analytics.set(None);
            users.set(Vec::new());
            loading.set(false);
            return;
        }
        load_all(search_query.get_untracked());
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

    let toggle_user_role = move |user_id: String, current_role: String| {
        if busy_user.get_untracked().is_some() {
            return;
        }
        let next_role = if current_role == "admin" {
            "user"
        } else {
            "admin"
        };
        busy_user.set(Some(user_id.clone()));
        leptos::task::spawn_local(async move {
            match crate::api::update_admin_user_role(&user_id, next_role).await {
                Ok(updated) => {
                    users.update(|list| {
                        if let Some(slot) = list.iter_mut().find(|u| u.id == updated.id) {
                            *slot = updated;
                        }
                    });
                    notify_parent();
                    store.notify(strings(lang.get_untracked()).admin_role_updated);
                }
                Err(e) => store.notify(e),
            }
            busy_user.set(None);
        });
    };

    view! {
        <div class="dash-admin-wrap">
            {move || {
                if loading.get() && analytics.get().is_none() {
                    view! {
                        <div class="center-pad">
                            <Spinner label=strings(lang.get()).common_loading.to_string()/>
                        </div>
                    }.into_any()
                } else if let Some(err) = error.get() {
                    view! { <ErrorAlert message=err/> }.into_any()
                } else {
                    view! {
                        <div class="dash-admin-stack">
                            {move || analytics.get().map(|a| view! {
                                <div class="admin-kpi-row admin-stats-grid">
                                    <div class="admin-kpi-card">
                                        <div class="admin-kpi-top">
                                            <span class="muted small">{move || strings(lang.get()).admin_stat_total_users}</span>
                                            <span class="admin-kpi-icon"><Icon name="user" size=16/></span>
                                        </div>
                                        <strong class="admin-kpi-val tabular">{a.total_users}</strong>
                                        <span class="admin-kpi-sub muted small">{move || lang.get().pick("Akaun berdaftar", "Registered accounts")}</span>
                                    </div>
                                    <div class="admin-kpi-card">
                                        <div class="admin-kpi-top">
                                            <span class="muted small">{move || strings(lang.get()).admin_stat_total_plans}</span>
                                            <span class="admin-kpi-icon"><Icon name="doc" size=16/></span>
                                        </div>
                                        <strong class="admin-kpi-val tabular">{a.total_plans}</strong>
                                        <span class="admin-kpi-sub muted small">{move || lang.get().pick("Pelan dalam pangkalan data", "Plans in database")}</span>
                                    </div>
                                    <div class="admin-kpi-card">
                                        <div class="admin-kpi-top">
                                            <span class="muted small">{move || strings(lang.get()).admin_stat_total_prds}</span>
                                            <span class="admin-kpi-icon"><Icon name="graph" size=16/></span>
                                        </div>
                                        <strong class="admin-kpi-val tabular">{a.total_prds_generated}</strong>
                                        <span class="admin-kpi-sub muted small">{move || lang.get().pick("Penjanaan PRD selesai", "PRD generations completed")}</span>
                                    </div>
                                </div>
                            })}

                            <section class="dashboard-card admin-users-card" id="admin-users">
                                <div class="dash-card-head">
                                    <h2>{move || strings(lang.get()).admin_users_title}</h2>
                                    <form class="admin-search-form" on:submit=on_search>
                                        <input
                                            type="search"
                                            class="admin-input"
                                            aria-label=move || strings(lang.get()).admin_search_placeholder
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
                                                            <th>{move || strings(lang.get()).admin_col_role}</th>
                                                            <th>{move || strings(lang.get()).admin_col_prds}</th>
                                                        </tr>
                                                    </thead>
                                                    <tbody>
                                                        {list.into_iter().map(|u| {
                                                            let uid_role = u.id.clone();
                                                            let uid_role_busy = u.id.clone();
                                                            let uid_self = u.id.clone();
                                                            let is_self = store.user.get_untracked().is_some_and(|me| me.id == uid_self);
                                                            let role_val = u.role.clone();
                                                            let is_admin_row = role_val == "admin";
                                                            view! {
                                                                <tr>
                                                                    <td>
                                                                        <span class="admin-user-email">{u.email}</span>
                                                                        {is_self.then(|| view! {
                                                                            <span class="admin-role-tag">{move || lang.get().pick("Anda", "You")}</span>
                                                                        })}
                                                                    </td>
                                                                    <td class="admin-cell-nowrap">
                                                                        <select
                                                                            class=if is_admin_row { "admin-role-select is-admin" } else { "admin-role-select" }
                                                                            aria-label=move || strings(lang.get()).admin_col_role
                                                                            disabled=move || is_self || busy_user.get().as_deref() == Some(uid_role_busy.as_str())
                                                                            prop:value=role_val.clone()
                                                                            on:change=move |ev| {
                                                                                if let Some(el) = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok()) {
                                                                                    let next = el.value();
                                                                                    if next != role_val {
                                                                                        toggle_user_role(uid_role.clone(), role_val.clone());
                                                                                    }
                                                                                }
                                                                            }
                                                                        >
                                                                            <option value="user" selected=!is_admin_row>{move || strings(lang.get()).role_user}</option>
                                                                            <option value="admin" selected=is_admin_row>{move || strings(lang.get()).role_admin}</option>
                                                                        </select>
                                                                    </td>
                                                                    <td class="tabular">{u.prd_generations_used}</td>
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
                    }.into_any()
                }
            }}
        </div>
    }
}
