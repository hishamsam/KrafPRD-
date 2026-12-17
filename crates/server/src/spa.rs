use std::path::PathBuf;

use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};

use crate::config::Umami;

/// Serves the built SPA shell (`index.html`) with the optional Umami tracker
/// injected from runtime configuration.
#[derive(Clone)]
pub struct SpaIndex {
    index: PathBuf,
    umami: Option<Umami>,
}

impl SpaIndex {
    pub fn new(index: PathBuf, umami: Option<Umami>) -> Self {
        Self { index, umami }
    }

    pub async fn serve(self) -> Response {
        // Read per request: a local rebuild replaces the hashed asset names in
        // `index.html`, and the old `ServeFile` fallback picked that up live.
        match tokio::fs::read_to_string(&self.index).await {
            Ok(html) => {
                let body = match &self.umami {
                    Some(umami) => inject_umami(&html, umami),
                    None => html,
                };
                ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], body).into_response()
            }
            Err(err) => {
                tracing::error!(
                    error = %err,
                    path = %self.index.display(),
                    "failed to read SPA index.html"
                );
                (StatusCode::NOT_FOUND, "SPA index.html not found").into_response()
            }
        }
    }
}

/// Inserts the tracker tag before `</head>`. Values come from env, so they are
/// attribute-escaped to keep a stray quote from breaking the document.
fn inject_umami(html: &str, umami: &Umami) -> String {
    let tag = format!(
        "<script defer src=\"{}\" data-website-id=\"{}\"></script>",
        escape_attr(&umami.script_url),
        escape_attr(&umami.website_id)
    );
    match html.find("</head>") {
        Some(pos) => {
            let mut out = String::with_capacity(html.len() + tag.len());
            out.push_str(&html[..pos]);
            out.push_str(&tag);
            out.push_str(&html[pos..]);
            out
        }
        None => {
            tracing::warn!("SPA index.html has no </head>; Umami tracker not injected");
            html.to_string()
        }
    }
}

fn escape_attr(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn umami() -> Umami {
        Umami {
            script_url: "https://analytics.example.com/script.js".into(),
            website_id: "3f2504e0-4f89-11d3-9a0c-0305e82c3301".into(),
        }
    }

    #[test]
    fn injects_before_head_close() {
        let html = "<html><head><title>x</title></head><body></body></html>";
        let out = inject_umami(html, &umami());
        let tag = out.find("data-website-id").expect("injected tag");
        let head = out.find("</head>").expect("head close");
        assert!(tag < head);
        assert_eq!(out.matches("data-website-id").count(), 1);
        assert!(out.contains("src=\"https://analytics.example.com/script.js\""));
        assert!(out.contains("</script></head>"));
    }

    #[test]
    fn escapes_attribute_values() {
        let umami = Umami {
            script_url: "https://example.com/script.js?a=1&b=\"2\"".into(),
            website_id: "<id>".into(),
        };
        let out = inject_umami("<head></head>", &umami);
        assert!(out.contains("src=\"https://example.com/script.js?a=1&amp;b=&quot;2&quot;\""));
        assert!(out.contains("data-website-id=\"&lt;id&gt;\""));
        assert!(!out.contains("<id>"));
    }

    #[test]
    fn leaves_document_without_head_unchanged() {
        let html = "<html><body>no head</body></html>";
        assert_eq!(inject_umami(html, &umami()), html);
    }
}
