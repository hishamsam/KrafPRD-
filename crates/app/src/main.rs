mod api;
mod components;
mod i18n;
mod icons;
mod pages;
mod store;
mod task_helpers;
mod types;
mod utils;

use leptos::prelude::*;
use leptos_router::components::{Route, Router, Routes};
use leptos_router::path;

use crate::components::{AuthModal, ByomDrawer, HistoryDrawer, ToastHost};
use crate::pages::home::HomePage;
use crate::pages::tasks::TasksWorkspace;
use crate::pages::wizard::PlanWizard;
use crate::store::provide_store;

#[component]
fn App() -> impl IntoView {
    let store = provide_store();
    store.load_providers();
    store.load_session();

    view! {
        <Router>
            <Routes fallback=|| view! { <NotFound/> }>
                <Route path=path!("/") view=HomePage/>
                <Route path=path!("/plans/:id") view=PlanWizard/>
                <Route path=path!("/plans/:id/tasks") view=TasksWorkspace/>
            </Routes>
            <ByomDrawer/>
            <AuthModal/>
            <HistoryDrawer/>
            <ToastHost/>
        </Router>
    }
}

#[component]
fn NotFound() -> impl IntoView {
    let store = crate::store::use_store();
    view! {
        <div class="center-pad tall">
            <h1>"404"</h1>
            <p class="muted">
                {move || crate::i18n::strings(store.lang.get()).wizard_not_found}
            </p>
            <a class="btn primary" href="/">
                {move || crate::i18n::strings(store.lang.get()).wizard_create_new}
            </a>
        </div>
    }
}

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(App);
}
