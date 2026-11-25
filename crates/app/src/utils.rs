
//! Shared browser utilities (storage, routing helpers, clipboard, files).
#![allow(dead_code)]

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum Lang {
    #[default]
    Ms,
    En,
}

impl Lang {
    pub fn as_str(&self) -> &'static str {
        match self {
            Lang::Ms => "ms",
            Lang::En => "en",
        }
    }

    pub fn from_str(value: &str) -> Self {
        if value == "en" {
            Lang::En
        } else {
            Lang::Ms
        }
    }

    pub fn pick(&self, ms: &'static str, en: &'static str) -> &'static str {
        match self {
            Lang::Ms => ms,
            Lang::En => en,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    #[default]
    Light,
    Dark,
}

impl Theme {
    pub fn as_str(&self) -> &'static str {
        match self {
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    pub fn toggle(&self) -> Theme {
        match self {
            Theme::Light => Theme::Dark,
            Theme::Dark => Theme::Light,
        }
    }
}

/// Workflow step identifiers used across the wizard (2..=5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Discovery,
    Tech,
    Blueprint,
    Prd,
}

impl Step {
    pub fn index(&self) -> usize {
        match self {
            Step::Discovery => 2,
            Step::Tech => 3,
            Step::Blueprint => 4,
            Step::Prd => 5,
        }
    }
}

pub fn storage_get(key: &str) -> Option<String> {
    let window = web_sys::window()?;
    let storage = window.local_storage().ok()??;
    storage.get_item(key).ok()?
}

pub fn storage_set(key: &str, value: &str) {
    if let Some(window) = web_sys::window() {
        if let Ok(Some(storage)) = window.local_storage() {
            let _ = storage.set_item(key, value);
        }
    }
}

pub fn apply_theme(theme: Theme) {
    if let Some(document) = web_sys::window().and_then(|w| w.document()) {
        if let Some(root) = document.document_element() {
            let _ = root.set_attribute("data-theme", theme.as_str());
        }
    }
}

pub fn navigate(path: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_href(path);
    }
}

/// Reads `event.target.value`, which works for input, textarea and select.
pub fn target_value(event: &web_sys::Event) -> String {
    event
        .target()
        .and_then(|target| {
            js_sys::Reflect::get(&target, &JsValue::from_str("value"))
                .ok()
                .and_then(|value| value.as_string())
        })
        .unwrap_or_default()
}

pub fn query_param(name: &str) -> Option<String> {
    let search = web_sys::window()?.location().search().ok()?;
    let trimmed = search.trim_start_matches('?');
    if trimmed.is_empty() {
        return None;
    }
    trimmed.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (key == name).then(|| decode_uri_component(value))
    })
}

pub fn decode_uri_component(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(&value[i + 1..i + 3], 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).to_string()
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mac", "Apr", "Mei", "Jun", "Jul", "Ogos", "Sep", "Okt", "Nov", "Dis",
];

pub fn format_date(iso: &str) -> String {
    let date = js_sys::Date::new(&JsValue::from_str(iso));
    if date.get_time().is_nan() {
        return iso.to_string();
    }
    let month = MONTHS
        .get(date.get_month() as usize)
        .copied()
        .unwrap_or("Jan");
    format!(
        "{:02} {} {:02}:{:02}",
        date.get_date(),
        month,
        date.get_hours(),
        date.get_minutes()
    )
}

pub fn scroll_to_bottom(id: &str) {
    if let Some(document) = web_sys::window().and_then(|w| w.document()) {
        if let Some(element) = document.get_element_by_id(id) {
            element.set_scroll_top(element.scroll_height());
        }
    }
}

/// Invokes the Mermaid renderer installed by `index.html`, debouncing rapid
/// streaming updates with a single reusable closure so no WASM closures leak.
pub fn render_mermaid() {
    use std::cell::RefCell;

    thread_local! {
        static TIMER: RefCell<Option<i32>> = const { RefCell::new(None) };
        static CALLBACK: Closure<dyn FnMut()> = Closure::new(|| {
            TIMER.with(|cell| {
                *cell.borrow_mut() = None;
            });
            if let Ok(value) = js_sys::Reflect::get(
                &js_sys::global(),
                &JsValue::from_str("__speckrafRenderMermaid"),
            ) {
                if let Some(func) = value.dyn_ref::<js_sys::Function>() {
                    let _ = func.call0(&JsValue::NULL);
                }
            }
        });
    }

    let Some(window) = web_sys::window() else {
        return;
    };
    TIMER.with(|cell| {
        if let Some(prev) = cell.borrow_mut().take() {
            window.clear_timeout_with_handle(prev);
        }
        CALLBACK.with(|cb| {
            if let Ok(id) = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                120,
            ) {
                *cell.borrow_mut() = Some(id);
            }
        });
    });
}

pub fn copy_to_clipboard(text: &str) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let _ = window.navigator().clipboard().write_text(text);
    true
}

pub fn download_text(file_name: &str, content: &str, mime: &str) -> bool {
    let Some(document) = web_sys::window().and_then(|w| w.document()) else {
        return false;
    };
    let parts = js_sys::Array::new();
    parts.push(&JsValue::from_str(content));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options) else {
        return false;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return false;
    };
    if let Some(anchor) = document
        .create_element("a")
        .ok()
        .and_then(|el| el.dyn_into::<web_sys::HtmlAnchorElement>().ok())
    {
        anchor.set_href(&url);
        anchor.set_download(file_name);
        let _ = anchor.click();
    }
    let _ = web_sys::Url::revoke_object_url(&url);
    true
}

pub fn open_in_new_tab(url: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.open_with_url_and_target(url, "_blank");
    }
}
