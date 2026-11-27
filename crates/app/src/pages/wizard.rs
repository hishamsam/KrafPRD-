use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map, use_query_map};

use crate::components::*;
use crate::i18n::strings;
use crate::icons::Icon;
use crate::pages;
use crate::store::{use_store, AppStore};
use crate::types::*;
use crate::utils::*;

#[derive(Clone)]
pub struct PlanCtx {
    pub plan_id: String,
    pub payload: RwSignal<PlanPayload>,
    pub lang: Signal<Lang>,
    pub store: AppStore,
    /// Client-side step navigation (keeps the SPA mounted, no page reload).
    pub goto: Callback<usize>,
}

impl PlanCtx {
    pub fn reload(&self) {
        let payload = self.payload;
        let plan_id = self.plan_id.clone();
        leptos::task::spawn_local(async move {
            if let Ok(fresh) = crate::api::get_plan(&plan_id).await {
                payload.set(fresh);
            }
        });
    }

    pub fn notify(&self, message: impl Into<String>) {
        self.store.notify(message);
    }
}

pub fn use_plan() -> PlanCtx {
    use_context::<PlanCtx>().expect("PlanCtx missing")
}

#[component]
pub fn PlanWizard() -> impl IntoView {
    let store = use_store();
    let params = use_params_map();
    let query = use_query_map();
    let navigate = use_navigate();

    let payload = RwSignal::new(PlanPayload::default());
    let status = RwSignal::new("loading".to_string());
    let loaded_id = RwSignal::new(String::new());
    let requested_step = RwSignal::new(2usize);

    let plan_id = move || params.read().get("id").unwrap_or_default();

    // Fetch the plan whenever the route id changes.
    Effect::new(move |_| {
        let id = plan_id();
        if id.is_empty() || loaded_id.get_untracked() == id {
            return;
        }
        status.set("loading".into());
        let id_for_fetch = id.clone();
        leptos::task::spawn_local(async move {
            match crate::api::get_plan(&id_for_fetch).await {
                Ok(loaded) => {
                    payload.set(loaded);
                    loaded_id.set(id_for_fetch);
                    status.set("ready".into());
                }
                Err(_) => status.set("missing".into()),
            }
        });
    });

    // Track `?step=` reactively so in-app navigation updates the view.
    Effect::new(move |_| {
        let step = query
            .read()
            .get("step")
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(2)
            .clamp(2, 5);
        requested_step.set(step);
    });

    let plan_lang = Signal::derive(move || store.lang.get());

    let goto = {
        let navigate = navigate.clone();
        Callback::new(move |step: usize| {
            let id = plan_id();
            if id.is_empty() {
                return;
            }
            navigate(&format!("/plans/{id}?step={step}"), Default::default());
        })
    };

    let ctx = PlanCtx {
        plan_id: plan_id(),
        payload,
        lang: plan_lang,
        store,
        goto,
    };
    provide_context(ctx);

    let max_step = Memo::new(move |_| {
        let payload = payload.get();
        let persisted = if !payload.tasks.is_empty()
            || payload
                .plan
                .generated_prd
                .as_deref()
                .map(|prd| !prd.trim().is_empty())
                .unwrap_or(false)
        {
            6
        } else if payload.plan.roadmap.is_some() {
            4
        } else {
            3
        };
        persisted
            .max(payload.plan.step.max(3) as usize)
            .min(6)
            .max(requested_step.get())
    });

    let current = Memo::new(move |_| requested_step.get().clamp(2, 5));

    view! {
        <div class="wizard">
            <TopBar
                plan_id=Signal::derive(move || Some(plan_id()).filter(|id| !id.is_empty()))
                step=Signal::derive(move || current.get())
                max_step=Signal::derive(move || max_step.get())
            />
            {move || match status.get().as_str() {
                "loading" => view! {
                    <div class="center-pad tall">
                        <Spinner label=strings(store.lang.get()).wizard_loading.to_string()/>
                    </div>
                }.into_any(),
                "missing" => view! {
                    <div class="center-pad tall">
                        <Icon name="alert" size=32/>
                        <h2>{move || strings(store.lang.get()).wizard_not_found}</h2>
                        <a class="btn primary" href="/">{move || strings(store.lang.get()).wizard_create_new}</a>
                    </div>
                }.into_any(),
                _ => view! {
                    <div class="wizard-body">
                        {move || match current.get() {
                            3 => view! { <pages::tech::TechStep/> }.into_any(),
                            4 => view! { <pages::roadmap::RoadmapStep/> }.into_any(),
                            5 => view! { <pages::prd::PrdStep/> }.into_any(),
                            _ => view! { <pages::questions::QuestionsStep/> }.into_any(),
                        }}
                    </div>
                }.into_any(),
            }}
        </div>
    }
}

#[component]
pub fn StepperFooter(
    #[prop(into)] next_label: Signal<String>,
    #[prop(into)] on_next: Callback<()>,
    #[prop(optional, into)] busy: Signal<bool>,
    #[prop(optional, into)] disabled: Signal<bool>,
) -> impl IntoView {
    let store = use_store();
    let ctx = use_plan();

    let back = {
        let goto = ctx.goto;
        let navigate = use_navigate();
        move |_| {
            let current = query_step().unwrap_or(2);
            if current <= 2 {
                navigate("/", Default::default());
            } else {
                goto.run(current.saturating_sub(1).max(2));
            }
        }
    };

    view! {
        <div class="stepper-footer">
            <div class="stepper-hint"></div>
            <div class="stepper-actions">
                <button class="btn ghost" on:click=back>
                    <Icon name="arrow-left"/>
                    {move || strings(store.lang.get()).nav_back}
                </button>
                <button
                    class="btn primary"
                    disabled=move || disabled.get()
                    aria-busy=move || if busy.get() { "true" } else { "false" }
                    on:click=move |_| on_next.run(())
                >
                    {move || if busy.get() {
                        strings(store.lang.get()).q_processing.to_string()
                    } else {
                        next_label.get()
                    }}
                    <Icon name="arrow-right"/>
                </button>
            </div>
        </div>
    }
}

/// Reads the current `?step=` value from the URL.
pub fn query_step() -> Option<usize> {
    query_param("step").and_then(|value| value.parse::<usize>().ok())
}

/// Saves a partial plan patch, then navigates to `step` client-side.
pub fn save_and_goto(ctx: &PlanCtx, patch: serde_json::Value, step: usize) {
    let plan_id = ctx.plan_id.clone();
    let payload = ctx.payload;
    let goto = ctx.goto;
    leptos::task::spawn_local(async move {
        if let Ok(mut updated) = crate::api::update_plan(&plan_id, &patch).await {
            payload.update(|current| {
                // PATCH /api/plan/{id} returns raw plan columns without attached
                // document versions; preserve them so navigating back doesn't blank PRD.
                if updated.generated_prd.is_none() {
                    updated.generated_prd = current.plan.generated_prd.clone();
                }
                if updated.versions.is_none() {
                    updated.versions = current.plan.versions.clone();
                }
                current.plan = updated;
            });
        }
        goto.run(step);
    });
}
