use leptos::prelude::*;
use wasm_bindgen::prelude::*;

use crate::i18n::{strings, T};
use crate::types::*;
use crate::utils::*;

const LANG_KEY: &str = "krafprd_lang";
const THEME_KEY: &str = "krafprd_theme";
const BYOM_KEY: &str = "krafprd_byom_v1";

#[derive(Clone, Copy)]
pub struct AppStore {
    pub lang: RwSignal<Lang>,
    pub theme: RwSignal<Theme>,
    pub byom: RwSignal<ByomConfig>,
    pub byom_expired: RwSignal<bool>,
    pub providers: RwSignal<Vec<ProviderPreset>>,
    pub server_default: RwSignal<Option<ServerDefault>>,
    pub drawer_open: RwSignal<bool>,
    pub history_open: RwSignal<bool>,
    pub auth_open: RwSignal<bool>,
    pub reset_token: RwSignal<Option<String>>,
    pub user: RwSignal<Option<AuthUser>>,
    pub session_loaded: RwSignal<bool>,
    pub google_oauth_enabled: RwSignal<bool>,
    #[allow(dead_code)]
    pub self_hosted: RwSignal<bool>,
    pub toast: RwSignal<Option<String>>,
}

impl AppStore {
    pub fn new() -> Self {
        let lang = Lang::from_str(&storage_get(LANG_KEY).unwrap_or_else(|| "ms".into()));
        let theme = match storage_get(THEME_KEY).as_deref() {
            Some("dark") => Theme::Dark,
            _ => Theme::Light,
        };
        apply_theme(theme);

        let now_ms = js_sys::Date::now();
        let mut was_expired = false;
        let byom = storage_get(BYOM_KEY)
            .and_then(|raw| serde_json::from_str::<ByomConfig>(&raw).ok())
            .map(|mut config| {
                config.use_server_default = false;
                let (cleaned, expired) = clear_expired_byom(config, now_ms);
                if expired {
                    was_expired = true;
                    if let Ok(raw) = serde_json::to_string(&cleaned) {
                        storage_set(BYOM_KEY, &raw);
                    }
                }
                cleaned
            })
            .unwrap_or_default();

        let store = Self {
            lang: RwSignal::new(lang),
            theme: RwSignal::new(theme),
            byom: RwSignal::new(byom),
            byom_expired: RwSignal::new(was_expired),
            providers: RwSignal::new(Vec::new()),
            server_default: RwSignal::new(None),
            drawer_open: RwSignal::new(false),
            history_open: RwSignal::new(false),
            auth_open: RwSignal::new(false),
            reset_token: RwSignal::new(None),
            user: RwSignal::new(None),
            session_loaded: RwSignal::new(false),
            google_oauth_enabled: RwSignal::new(true),
            self_hosted: RwSignal::new(true),
            toast: RwSignal::new(None),
        };
        if was_expired {
            store.notify(strings(lang).byom_key_expired);
        }
        store
    }

    pub fn expire_byom_if_stale(&self) -> bool {
        let current = self.byom.get_untracked();
        let (cleaned, expired) = clear_expired_byom(current, js_sys::Date::now());
        if !expired {
            return false;
        }
        self.byom.set(cleaned.clone());
        self.byom_expired.set(true);
        if let Ok(raw) = serde_json::to_string(&cleaned) {
            storage_set(BYOM_KEY, &raw);
        }
        self.notify(strings(self.lang.get_untracked()).byom_key_expired);
        true
    }

    #[allow(dead_code)]
    pub fn t(&self) -> &'static T {
        strings(self.lang.get_untracked())
    }

    pub fn is_llm_ready(&self) -> bool {
        self.byom.get().is_configured()
            || self
                .server_default
                .get()
                .map(|s| s.configured)
                .unwrap_or(false)
    }

    pub fn effective_byom(&self) -> ByomConfig {
        let _ = self.expire_byom_if_stale();
        let cfg = self.byom.get_untracked().normalized();
        if cfg.is_configured() {
            return cfg;
        }
        if self
            .server_default
            .get_untracked()
            .map(|s| s.configured)
            .unwrap_or(false)
        {
            return ByomConfig {
                use_server_default: true,
                ..ByomConfig::default()
            };
        }
        cfg
    }

    pub fn ensure_llm_ready(&self) -> bool {
        let stale = self.expire_byom_if_stale();
        if !stale
            && (self.byom.get_untracked().is_configured()
                || self
                    .server_default
                    .get_untracked()
                    .map(|s| s.configured)
                    .unwrap_or(false))
        {
            return true;
        }
        self.drawer_open.set(true);
        if !stale {
            self.notify(strings(self.lang.get_untracked()).home_byom_missing);
        }
        false
    }

    pub fn notify(&self, message: impl Into<String>) {
        let message = message.into();
        self.toast.set(Some(message.clone()));
        let toast = self.toast;
        let handle = Closure::<dyn FnMut()>::new(move || {
            if toast.get_untracked().as_deref() == Some(message.as_str()) {
                toast.set(None);
            }
        });
        if let Some(window) = web_sys::window() {
            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                handle.as_ref().unchecked_ref(),
                3200,
            );
        }
        handle.forget();
    }

    pub fn set_lang(&self, lang: Lang) {
        self.lang.set(lang);
        storage_set(LANG_KEY, lang.as_str());
        if let Some(document) = web_sys::window().and_then(|w| w.document()) {
            if let Some(root) = document.document_element() {
                let _ = root.set_attribute("lang", lang.as_str());
            }
        }
    }

    pub fn toggle_theme(&self) {
        let next = self.theme.get_untracked().toggle();
        self.theme.set(next);
        apply_theme(next);
        storage_set(THEME_KEY, next.as_str());
    }

    pub fn save_byom(&self, config: ByomConfig) {
        let mut normalized = config.normalized();
        normalized.saved_at = if normalized.api_key.is_empty() {
            None
        } else {
            Some(js_sys::Date::now())
        };
        self.byom_expired.set(false);
        self.byom.set(normalized.clone());
        if let Ok(raw) = serde_json::to_string(&normalized) {
            storage_set(BYOM_KEY, &raw);
        }
        if normalized.is_configured() {
            let meta = ActiveModelMeta {
                provider: normalized.provider.clone(),
                protocol: normalized.protocol.clone(),
                base_url: normalized.base_url.clone(),
                model: normalized.model.clone(),
                prd_model: normalized.prd_model.clone(),
            };
            leptos::task::spawn_local(async move {
                let _ = crate::api::sync_active_model(&meta).await;
            });
        }
    }

    pub fn active_display_name(&self) -> String {
        let config = self.byom.get();
        if !config.is_configured() {
            if let Some(server) = self.server_default.get().filter(|s| s.configured) {
                if !server.model.trim().is_empty() {
                    return server.model;
                }
                return strings(self.lang.get()).byom_server_default.into();
            }
        }
        if config.use_server_default {
            return strings(self.lang.get()).byom_server_default.into();
        }
        let providers = self.providers.get();
        let preset = providers.iter().find(|p| p.id == config.provider);
        if let Some(preset) = preset {
            if let Some(model) = preset.models.iter().find(|m| m.id == config.model) {
                return model.label.clone();
            }
        }
        if !config.model.trim().is_empty() {
            config.model.clone()
        } else {
            preset
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "BYOM".into())
        }
    }

    pub fn load_session(&self) {
        let user = self.user;
        let session_loaded = self.session_loaded;
        let google_oauth_enabled = self.google_oauth_enabled;
        let self_hosted = self.self_hosted;
        let store = *self;
        leptos::task::spawn_local(async move {
            if let Ok(resp) = crate::api::auth_me().await {
                google_oauth_enabled.set(resp.google_oauth_enabled);
                self_hosted.set(resp.self_hosted);
                user.set(resp.user);
            }
            session_loaded.set(true);
            if let Some(win) = web_sys::window() {
                if let Ok(search) = win.location().search() {
                    if search.contains("auth_error=") {
                        store.notify(strings(store.lang.get_untracked()).auth_google_error);
                    }
                    if let Some(idx) = search.find("reset_token=") {
                        let raw = &search[idx + "reset_token=".len()..];
                        let tok = raw.split('&').next().unwrap_or("").trim();
                        if !tok.is_empty() {
                            store.reset_token.set(Some(tok.to_string()));
                            store.auth_open.set(true);
                        }
                    }
                }
            }
        });
    }

    pub fn load_providers(&self) {
        let providers = self.providers;
        let server_default = self.server_default;
        let byom = self.byom;
        leptos::task::spawn_local(async move {
            if let Ok(response) = crate::api::list_providers().await {
                if !response.providers.is_empty() {
                    providers.set(response.providers);
                }
                server_default.set(response.server_default);
                // Sync the persisted BYOM selection once at startup.
                let config = byom.get_untracked();
                if config.is_configured() {
                    let meta = ActiveModelMeta {
                        provider: config.provider.clone(),
                        protocol: config.protocol.clone(),
                        base_url: config.base_url.clone(),
                        model: config.model.clone(),
                        prd_model: config.prd_model.clone(),
                    };
                    let _ = crate::api::sync_active_model(&meta).await;
                }
            }
        });
    }
}

impl Default for AppStore {
    fn default() -> Self {
        Self::new()
    }
}

pub fn provide_store() -> AppStore {
    let store = AppStore::new();
    provide_context(store);
    store.load_session();
    store
}

pub fn use_store() -> AppStore {
    use_context::<AppStore>().expect("AppStore context missing")
}
