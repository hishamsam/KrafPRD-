use leptos::prelude::*;

use crate::components::TopBar;
use crate::i18n::strings;
use crate::icons::Icon;
use crate::store::use_store;

#[component]
pub fn TermsPage() -> impl IntoView {
    let store = use_store();
    let lang = store.lang;

    view! {
        <div class="app-shell">
            <TopBar/>
            <main class="terms-page">
                <div class="terms-head">
                    <a class="btn ghost sm" href="/">
                        <Icon name="arrow-left" size=15/>
                        {move || strings(lang.get()).terms_back}
                    </a>
                    <h1>{move || strings(lang.get()).terms_title}</h1>
                    <p class="muted">{move || strings(lang.get()).terms_subtitle}</p>
                </div>

                <div class="terms-card">
                    <section class="terms-section">
                        <h2>{move || strings(lang.get()).terms_s1_title}</h2>
                        <p>{move || strings(lang.get()).terms_s1_body}</p>
                    </section>

                    <section class="terms-section">
                        <h2>{move || strings(lang.get()).terms_s2_title}</h2>
                        <p>{move || strings(lang.get()).terms_s2_body}</p>
                    </section>

                    <section class="terms-section">
                        <h2>{move || strings(lang.get()).terms_s3_title}</h2>
                        <p>{move || strings(lang.get()).terms_s3_body}</p>
                    </section>

                    <section class="terms-section">
                        <h2>{move || strings(lang.get()).terms_s4_title}</h2>
                        <p>{move || strings(lang.get()).terms_s4_body}</p>
                    </section>

                    <section class="terms-section">
                        <h2>{move || strings(lang.get()).terms_s5_title}</h2>
                        <p>{move || strings(lang.get()).terms_s5_body}</p>
                    </section>
                </div>
            </main>
        </div>
    }
}
