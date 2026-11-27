use leptos::prelude::*;

use crate::components::*;
use crate::i18n::{fill, strings};
use crate::icons::Icon;
use crate::pages::wizard::{use_plan, StepperFooter};
use crate::store::use_store;
use crate::types::*;
use crate::utils::*;

#[derive(Clone, Debug, Default)]
struct DraftFeature {
    id: Option<String>,
    name: String,
    summary: String,
    subs: Vec<DraftSub>,
}

#[derive(Clone, Debug, Default)]
struct DraftSub {
    id: Option<String>,
    name: String,
    summary: String,
}

fn draft_from(roadmap: &Roadmap) -> Vec<DraftFeature> {
    roadmap
        .features
        .iter()
        .map(|feature| DraftFeature {
            id: feature.id.clone(),
            name: feature.name.clone(),
            summary: feature.summary.clone(),
            subs: roadmap
                .sub_features
                .iter()
                .filter(|sub| sub.parent_name == feature.name)
                .map(|sub| DraftSub {
                    id: sub.id.clone(),
                    name: sub.name.clone(),
                    summary: sub.summary.clone(),
                })
                .collect(),
        })
        .collect()
}

fn draft_to_roadmap(draft: &[DraftFeature], title: String) -> Roadmap {
    let mut features = Vec::new();
    let mut sub_features = Vec::new();
    for feature in draft.iter().filter(|feature| !feature.name.trim().is_empty()) {
        features.push(Feature {
            id: feature.id.clone(),
            name: feature.name.trim().to_string(),
            summary: feature.summary.clone(),
        });
        for sub in feature.subs.iter().filter(|sub| !sub.name.trim().is_empty()) {
            sub_features.push(SubFeature {
                id: sub.id.clone(),
                name: sub.name.trim().to_string(),
                summary: sub.summary.clone(),
                parent_name: feature.name.trim().to_string(),
            });
        }
    }
    Roadmap {
        title,
        features,
        sub_features,
    }
}

#[component]
pub fn RoadmapStep() -> impl IntoView {
    let store = use_store();
    let ctx = use_plan();
    let payload = ctx.payload;
    let lang = ctx.lang;
    let plan_id = ctx.plan_id.clone();

    let existing = payload.get_untracked().plan.roadmap;
    let draft = RwSignal::new(
        existing
            .as_ref()
            .map(draft_from)
            .unwrap_or_default(),
    );
    let title = RwSignal::new(
        existing
            .as_ref()
            .map(|roadmap| roadmap.title.clone())
            .unwrap_or_else(|| payload.get_untracked().plan.display_title()),
    );
    let view_mode = RwSignal::new("tree".to_string());
    let graph_zoom = RwSignal::new(Option::<f64>::None);
    let graph_fs = RwSignal::new(false);
    let esc_handle = window_event_listener(leptos::ev::keydown, move |ev| {
        if ev.key() == "Escape" && graph_fs.try_get_untracked() == Some(true) {
            graph_fs.set(false);
        }
    });
    on_cleanup(move || esc_handle.remove());
    let loading = RwSignal::new(false);
    let generating = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let error = RwSignal::new(Option::<String>::None);

    let generate = Callback::new({
        let plan_id = plan_id.clone();
        let ctx = ctx.clone();
        move |_: ()| {
            if generating.get_untracked() || !store.ensure_llm_ready() {
                return;
            }
            let plan_id = plan_id.clone();
            let byom = store.effective_byom();
            generating.set(true);
            loading.set(true);
            error.set(None);
            let ctx = ctx.clone();
            leptos::task::spawn_local(async move {
                match crate::api::start_roadmap(&plan_id, &byom).await {
                    Ok(roadmap) => {
                        title.set(roadmap.title.clone());
                        draft.set(draft_from(&roadmap));
                        ctx.reload();
                    }
                    Err(message) => error.set(Some(message)),
                }
                generating.set(false);
                loading.set(false);
            });
        }
    });

    // Auto-generate when no blueprint exists yet.
    Effect::new({
        move |_| {
            if !draft.get_untracked().is_empty() || generating.get_untracked() {
                return;
            }
            generate.run(());
        }
    });

    let save_now = Callback::new({
        let plan_id = plan_id.clone();
        let ctx = ctx.clone();
        move |_: ()| {
            let plan_id = plan_id.clone();
            let roadmap = draft_to_roadmap(&draft.get_untracked(), title.get_untracked());
            saving.set(true);
            let ctx = ctx.clone();
            leptos::task::spawn_local(async move {
                match crate::api::save_roadmap(&plan_id, &roadmap).await {
                    Ok((roadmap, new_title, _features, tasks)) => {
                        title.set(new_title.clone());
                        draft.set(draft_from(&roadmap));
                        payload.update(|current| {
                            current.plan.roadmap = Some(roadmap);
                            current.plan.title = Some(new_title);
                            current.tasks = tasks;
                        });
                        ctx.notify(strings(ctx.lang.get_untracked()).rm_saved);
                    }
                    Err(message) => error.set(Some(message)),
                }
                saving.set(false);
            });
        }
    });

    let feature_count = Memo::new(move |_| draft.get().len());
    let sub_count = Memo::new(move |_| {
        draft.get().iter().map(|feature| feature.subs.len()).sum::<usize>()
    });
    let has_features = Memo::new(move |_| !draft.get().is_empty());


    let on_next = {
        let plan_id = plan_id.clone();
        let ctx = ctx.clone();
        move |_| {
            let plan_id = plan_id.clone();
            let roadmap = draft_to_roadmap(&draft.get_untracked(), title.get_untracked());
            saving.set(true);
            let ctx = ctx.clone();
            leptos::task::spawn_local(async move {
                match crate::api::save_roadmap(&plan_id, &roadmap).await {
                    Ok((roadmap, new_title, _features, tasks)) => {
                        title.set(new_title.clone());
                        draft.set(draft_from(&roadmap));
                        payload.update(|current| {
                            current.plan.roadmap = Some(roadmap);
                            current.plan.title = Some(new_title);
                            current.tasks = tasks;
                        });
                        saving.set(false);
                        ctx.goto.run(5);
                    }
                    Err(message) => {
                        error.set(Some(message));
                        saving.set(false);
                    }
                }
            });
        }
    };

    let subtitle = move || {
        fill(
            &strings(lang.get()).rm_features_count,
            &[
                ("features", &feature_count.get().to_string()),
                ("subs", &sub_count.get().to_string()),
            ],
        )
    };

    let header_title = move || {
        let value = title.get();
        if value.trim().is_empty() {
            strings(lang.get()).rm_drafting.to_string()
        } else {
            value
        }
    };

    let body = move || {
        if loading.get() {
            return view! {
                <div class="card center-pad">
                    <Spinner label=strings(lang.get()).rm_loading.to_string()/>
                </div>
            }.into_any();
        }
        if !has_features.get() {
            return view! {
                <div class="card center-pad">
                    <Icon name="tree" size=28/>
                    <p class="muted">{move || strings(lang.get()).rm_empty}</p>
                </div>
            }.into_any();
        }
        if view_mode.get() == "graph" {
            let zoom_label = move || match graph_zoom.get() {
                None => strings(lang.get()).diagram_fit.to_string(),
                Some(z) => format!("{}%", (z * 100.0).round() as i32),
            };
            let graph_style = move || match graph_zoom.get() {
                None => String::new(),
                Some(z) => format!("zoom: {z:.2};"),
            };
            return view! {
                <div class=move || if graph_fs.get() { "mermaid-frame is-fullscreen" } else { "mermaid-frame" }>
                    <div class="mermaid-toolbar">
                        <span class="mermaid-badge">{move || strings(lang.get()).rm_view_graph}</span>
                        <div class="mermaid-controls">
                            <button
                                type="button"
                                class="mermaid-btn"
                                title=move || strings(lang.get()).diagram_zoom_out
                                on:click=move |_| graph_zoom.update(|z| {
                                    let cur = z.unwrap_or(1.0);
                                    *z = Some((cur - 0.2).clamp(0.5, 2.5));
                                })
                            >"−"</button>
                            <span class="mermaid-zoom">{zoom_label}</span>
                            <button
                                type="button"
                                class="mermaid-btn"
                                title=move || strings(lang.get()).diagram_zoom_in
                                on:click=move |_| graph_zoom.update(|z| {
                                    let cur = z.unwrap_or(1.0);
                                    *z = Some((cur + 0.2).clamp(0.5, 2.5));
                                })
                            >"+"</button>
                            <button
                                type="button"
                                class=move || if graph_zoom.get().is_none() { "mermaid-btn active" } else { "mermaid-btn" }
                                on:click=move |_| graph_zoom.set(None)
                            >{move || strings(lang.get()).diagram_fit}</button>
                            <button
                                type="button"
                                class="mermaid-btn"
                                on:click=move |_| graph_fs.update(|v| *v = !*v)
                            >
                                {move || if graph_fs.get() {
                                    strings(lang.get()).diagram_exit_fs
                                } else {
                                    strings(lang.get()).diagram_fullscreen
                                }}
                            </button>
                        </div>
                    </div>
                    <div class="graph-viewport">
                        <div class="graph" style=graph_style>
                            <div class="graph-root">
                                <span class="graph-root-label">{move || title.get()}</span>
                            </div>
                            <div class="graph-columns">{graph_view(draft, lang)}</div>
                        </div>
                    </div>
                </div>
            }.into_any();
        }
        view! {
            <div class="tree">
                <div class="tree-root">
                    <span class="tree-root-title">{move || title.get()}</span>
                </div>
                {tree_view(draft, lang)}
            </div>
        }
        .into_any()
    };

    let on_add_feature = move |_| {
        draft.update(|features| {
            features.push(DraftFeature {
                id: None,
                name: String::new(),
                summary: String::new(),
                subs: Vec::new(),
            });
        });
    };

    view! {
        <div class="step-page">
            <SectionHeader
                title=Signal::derive(header_title)
                subtitle=Signal::derive(subtitle)
            />

            <label class="field title-field">
                <span>{move || strings(lang.get()).rm_product_title}</span>
                <input
                    class="title-input"
                    prop:value=move || title.get()
                    on:input=move |ev| title.set(target_value(&ev))
                />
            </label>

            <div class="toolbar">
                <div class="seg">
                    <button
                        class=move || if view_mode.get() == "tree" { "active" } else { "" }
                        on:click=move |_| view_mode.set("tree".into())
                    >
                        <Icon name="tree"/>{move || strings(lang.get()).rm_view_tree}
                    </button>
                    <button
                        class=move || if view_mode.get() == "graph" { "active" } else { "" }
                        on:click=move |_| view_mode.set("graph".into())
                    >
                        <Icon name="graph"/>{move || strings(lang.get()).rm_view_graph}
                    </button>
                </div>
                <div class="toolbar-right">
                    <button class="btn ghost sm" on:click=move |_| generate.run(()) disabled=move || generating.get()>
                        <Icon name="refresh"/>{move || strings(lang.get()).rm_regenerate}
                    </button>
                    <button class="btn ghost sm" on:click=on_add_feature>
                        <Icon name="plus"/>{move || strings(lang.get()).rm_add_feature}
                    </button>
                    <button class="btn primary sm" on:click=move |_| save_now.run(()) disabled=move || saving.get()>
                        {move || if saving.get() {
                            strings(lang.get()).rm_saving.to_string()
                        } else {
                            strings(lang.get()).rm_save.to_string()
                        }}
                    </button>
                </div>
            </div>

            {move || error.get().map(|message| view! { <ErrorAlert message=message/> })}

            {body}

            <StepperFooter
                next_label=Signal::derive(move || strings(lang.get()).rm_proceed.to_string())
                on_next=Callback::new(on_next)
                busy=Signal::derive(move || generating.get())
                disabled=Signal::derive(move || !has_features.get())
            />
        </div>
    }
}

fn tree_view(draft: RwSignal<Vec<DraftFeature>>, lang: Signal<Lang>) -> impl IntoView {
    move || {
        let features = draft.get();
        features
            .into_iter()
            .enumerate()
            .map(|(index, feature)| {
                let subs: Vec<AnyView> = feature
                    .subs
                    .into_iter()
                    .enumerate()
                    .map(|(sub_index, sub)| {
                        view! {
                            <div class="tree-sub">
                                <span class="s-code">{format!("{}.{}", index + 1, sub_index + 1)}</span>
                                <div class="tree-sub-fields">
                                    <input
                                        class="inline-input"
                                        prop:value=sub.name.clone()
                                        placeholder=move || strings(lang.get()).rm_sub_placeholder
                                        on:change=move |ev| {
                                            let value = target_value(&ev);
                                            draft.update(|features| {
                                                if let Some(feature) = features.get_mut(index) {
                                                    if let Some(sub) = feature.subs.get_mut(sub_index) {
                                                        sub.name = value;
                                                    }
                                                }
                                            });
                                        }
                                    />
                                    <textarea
                                        rows="2"
                                        class="inline-input subtle"
                                        prop:value=sub.summary.clone()
                                        placeholder=move || strings(lang.get()).rm_sub_summary_placeholder
                                        on:change=move |ev| {
                                            let value = target_value(&ev);
                                            draft.update(|features| {
                                                if let Some(feature) = features.get_mut(index) {
                                                    if let Some(sub) = feature.subs.get_mut(sub_index) {
                                                        sub.summary = value;
                                                    }
                                                }
                                            });
                                        }
                                    />
                                </div>
                                <button class="icon-btn sm danger" on:click=move |_| {
                                    draft.update(|features| {
                                        if let Some(feature) = features.get_mut(index) {
                                            if sub_index < feature.subs.len() {
                                                feature.subs.remove(sub_index);
                                            }
                                        }
                                    });
                                }>
                                    <Icon name="x" size=14/>
                                </button>
                            </div>
                        }
                        .into_any()
                    })
                    .collect();

                view! {
                    <div class="tree-feature">
                        <div class="tree-feature-head">
                            <span class="f-code">{format!("F{}", index + 1)}</span>
                            <div class="tree-feature-fields">
                                <input
                                    class="inline-input strong"
                                    prop:value=feature.name.clone()
                                    placeholder=move || strings(lang.get()).rm_feature_placeholder
                                    on:change=move |ev| {
                                        let value = target_value(&ev);
                                        draft.update(|features| {
                                            if let Some(item) = features.get_mut(index) {
                                                item.name = value;
                                            }
                                        });
                                    }
                                />
                                <textarea
                                    rows="2"
                                    class="inline-input"
                                    prop:value=feature.summary.clone()
                                    placeholder=move || strings(lang.get()).rm_feature_summary_placeholder
                                    on:change=move |ev| {
                                        let value = target_value(&ev);
                                        draft.update(|features| {
                                            if let Some(item) = features.get_mut(index) {
                                                item.summary = value;
                                            }
                                        });
                                    }
                                />
                            </div>
                            <div class="tree-feature-actions">
                                <button class="btn ghost xs" on:click=move |_| {
                                    draft.update(|features| {
                                        if let Some(item) = features.get_mut(index) {
                                            item.subs.push(DraftSub::default());
                                        }
                                    });
                                }>
                                    <Icon name="plus" size=12/>
                                    {move || strings(lang.get()).rm_add_sub}
                                </button>
                                <button class="icon-btn sm danger" on:click=move |_| {
                                    draft.update(|features| {
                                        if index < features.len() {
                                            features.remove(index);
                                        }
                                    });
                                }>
                                    <Icon name="trash" size=14/>
                                </button>
                            </div>
                        </div>
                        <div class="tree-subs">{subs}</div>
                    </div>
                }
                .into_any()
            })
            .collect_view()
            .into_any()
    }
}

fn graph_view(draft: RwSignal<Vec<DraftFeature>>, _lang: Signal<Lang>) -> impl IntoView {
    move || {
        draft
            .get()
            .into_iter()
            .enumerate()
            .map(|(index, feature)| {
                let subs: Vec<AnyView> = feature
                    .subs
                    .into_iter()
                    .enumerate()
                    .map(|(sub_index, sub)| {
                        view! {
                            <div class="graph-node sub">
                                <span class="node-code">{format!("{}.{}", index + 1, sub_index + 1)}</span>
                                <span>{sub.name}</span>
                            </div>
                        }
                        .into_any()
                    })
                    .collect();
                let has_subs = !subs.is_empty();
                view! {
                    <div class="graph-column">
                        <div class="graph-node feature">
                            <span class="node-code">{format!("F{}", index + 1)}</span>
                            <div class="graph-node-text">
                                <strong>{feature.name}</strong>
                                <span class="muted small">{feature.summary}</span>
                            </div>
                        </div>
                        {has_subs.then(|| view! {
                            <div class="graph-sub-stack">{subs}</div>
                        })}
                    </div>
                }
                .into_any()
            })
            .collect_view()
            .into_any()
    }
}
