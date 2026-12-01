use serde_json::Value;

use crate::error::{AppError, AppResult};

use super::thinking::strip_think_blocks;

/// Checks whether a JSON response was cut off mid-object/array/string so we can
/// continue generating the missing tail rather than silently amputating items.
pub fn looks_truncated_json(raw: &str) -> bool {
    let cleaned = strip_think_blocks(raw).trim().to_string();
    if cleaned.is_empty() {
        return false;
    }
    let body = if let Some(start) = cleaned.find("```") {
        let after = &cleaned[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        match after.find("```") {
            Some(end) => after[..end].trim(),
            None => after.trim(),
        }
    } else {
        cleaned.as_str()
    };

    let Some(start) = body.find(['{', '[']) else {
        return false;
    };
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;
    for ch in body[start..].chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth == 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    in_string || depth > 0
}


fn extract_balanced_json(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let start = bytes.iter().position(|b| *b == b'{' || *b == b'[')?;
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escaped = false;

    for i in start..bytes.len() {
        let ch = bytes[i];
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == b'"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(input[start..=i].to_string());
                }
            }
            _ => {}
        }
    }

    let end = bytes
        .iter()
        .rposition(|b| *b == b'}' || *b == b']')
        .unwrap_or(0);
    if end > start {
        Some(input[start..=end].to_string())
    } else {
        None
    }
}

fn sanitize_json_candidate(candidate: &str) -> String {
    let mut out = String::with_capacity(candidate.len());
    let mut in_string = false;
    let mut escaped = false;

    for ch in candidate.chars() {
        if in_string {
            if escaped {
                out.push(ch);
                escaped = false;
                continue;
            }
            match ch {
                '\\' => {
                    out.push(ch);
                    escaped = true;
                }
                '"' => {
                    in_string = false;
                    out.push(ch);
                }
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                other => out.push(other),
            }
            continue;
        }
        if ch == '"' {
            in_string = true;
        }
        out.push(ch);
    }

    remove_trailing_commas(&out)
}

fn remove_trailing_commas(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == ',' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                i += 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn parse_json(text: &str) -> AppResult<Value> {
    let without_think = strip_think_blocks(text).trim().to_string();

    let cleaned = if let Some(start) = without_think.find("```") {
        let after = &without_think[start + 3..];
        let after = after.strip_prefix("json").unwrap_or(after);
        match after.find("```") {
            Some(end) => after[..end].trim().to_string(),
            None => after.trim().to_string(),
        }
    } else {
        without_think.clone()
    };

    if let Ok(value) = serde_json::from_str::<Value>(&cleaned) {
        return Ok(value);
    }

    let extracted = extract_balanced_json(&cleaned).unwrap_or_else(|| cleaned.clone());
    if let Ok(value) = serde_json::from_str::<Value>(&extracted) {
        return Ok(value);
    }

    let sanitized = sanitize_json_candidate(&extracted);
    match serde_json::from_str::<Value>(&sanitized) {
        Ok(value) => Ok(value),
        Err(err) => Err(AppError::upstream(format!(
            "Model did not return valid JSON ({}; received: \"{}\")",
            err,
            cleaned.chars().take(80).collect::<String>()
        ))),
    }
}

