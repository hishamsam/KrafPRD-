use serde_json::Value;

fn encode_with_space(input: &str, space_repr: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push_str(space_repr),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// RFC 3986 percent-encoding (`%20` for spaces).
pub fn percent_encode(input: &str) -> String {
    encode_with_space(input, "%20")
}

/// Query-parameter URL encoding (`+` for spaces).
pub fn urlencode_query_param(input: &str) -> String {
    encode_with_space(input, "+")
}

/// Formats a Discovery answer JSON value into a human-readable string,
/// returning `None` for skipped (`__skipped`), empty, or `null` answers.
pub fn format_answer_value(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => {
            if s == "__skipped" {
                return None;
            }
            let clean = s.strip_prefix("__custom:").unwrap_or(s).trim();
            (!clean.is_empty()).then(|| clean.to_string())
        }
        Value::Array(items) => {
            let joined = items
                .iter()
                .filter_map(|item| item.as_str())
                .filter(|s| *s != "__skipped")
                .map(|s| s.strip_prefix("__custom:").unwrap_or(s).trim())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(", ");
            (!joined.is_empty()).then_some(joined)
        }
        Value::Null => None,
        other => Some(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn percent_encodes_rfc3986_and_query_params() {
        assert_eq!(percent_encode("gemini-2.5-flash"), "gemini-2.5-flash");
        assert_eq!(percent_encode("a b/c?d=1"), "a%20b%2Fc%3Fd%3D1");
        assert_eq!(urlencode_query_param("a b/c"), "a+b%2Fc");
    }

    #[test]
    fn formats_discovery_answer_values_consistently() {
        assert_eq!(format_answer_value(&json!("__skipped")), None);
        assert_eq!(format_answer_value(&json!("   ")), None);
        assert_eq!(format_answer_value(&json!(null)), None);
        assert_eq!(
            format_answer_value(&json!("__custom:  Stripe + FPX ")),
            Some("Stripe + FPX".to_string())
        );
        assert_eq!(
            format_answer_value(&json!(["__skipped", "__custom: Web", "Mobile", ""])),
            Some("Web, Mobile".to_string())
        );
        assert_eq!(format_answer_value(&json!(42)), Some("42".to_string()));
    }
}
