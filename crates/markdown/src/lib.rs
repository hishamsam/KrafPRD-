//! Minimal, dependency-free Markdown renderer tuned for the PRD output:
//! GFM tables, fenced code (with Mermaid passthrough), headings with anchors,
//! nested lists, blockquotes and inline formatting.

pub fn push_escaped_html(out: &mut String, input: &str) {
    out.reserve(input.len());
    for byte_chunk in input.split_inclusive(['&', '<', '>', '"']) {
        let last = byte_chunk.as_bytes().last().copied();
        match last {
            Some(b'&') => {
                out.push_str(&byte_chunk[..byte_chunk.len() - 1]);
                out.push_str("&amp;");
            }
            Some(b'<') => {
                out.push_str(&byte_chunk[..byte_chunk.len() - 1]);
                out.push_str("&lt;");
            }
            Some(b'>') => {
                out.push_str(&byte_chunk[..byte_chunk.len() - 1]);
                out.push_str("&gt;");
            }
            Some(b'"') => {
                out.push_str(&byte_chunk[..byte_chunk.len() - 1]);
                out.push_str("&quot;");
            }
            _ => out.push_str(byte_chunk),
        }
    }
}

pub fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    push_escaped_html(&mut out, input);
    out
}

fn slugify(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last_dash = false;
    for c in text.chars() {
        if c.is_alphanumeric() {
            for lower in c.to_lowercase() {
                out.push(lower);
            }
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

fn push_inline(out: &mut String, text: &str) {
    let bytes = text.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        // Convert inline `<br>`, `<br/>`, `<br />` inside table cells/lists to clean line breaks
        // while keeping all other raw HTML tags strictly escaped.
        if bytes[i] == b'<' {
            let lower_rem = text[i..].get(..6).unwrap_or(&text[i..]).to_ascii_lowercase();
            for tag in ["<br/>", "<br />", "<br>"] {
                if lower_rem.starts_with(tag) {
                    out.push_str("<br/>");
                    i += tag.len();
                    break;
                }
            }
            if i >= bytes.len() {
                break;
            }
            if text.as_bytes().get(i) != Some(&b'<')
                || text[i..].to_ascii_lowercase().starts_with("<br")
            {
                if text.as_bytes().get(i) != Some(&b'<') {
                    continue;
                }
            }
        }
        match bytes[i] {
            b'`' => {
                if let Some(rel) = text[i + 1..].find('`') {
                    let code = &text[i + 1..i + 1 + rel];
                    out.push_str("<code>");
                    push_escaped_html(out, code);
                    out.push_str("</code>");
                    i += 1 + rel + 1;
                    continue;
                }
            }
            b'*' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                if let Some(rel) = text[i + 2..].find("**") {
                    let inner = &text[i + 2..i + 2 + rel];
                    out.push_str("<strong>");
                    push_inline(out, inner);
                    out.push_str("</strong>");
                    i += 2 + rel + 2;
                    continue;
                }
            }
            b'~' if i + 1 < bytes.len() && bytes[i + 1] == b'~' => {
                if let Some(rel) = text[i + 2..].find("~~") {
                    let inner = &text[i + 2..i + 2 + rel];
                    out.push_str("<del>");
                    push_inline(out, inner);
                    out.push_str("</del>");
                    i += 2 + rel + 2;
                    continue;
                }
            }
            b'*' => {
                if let Some(rel) = text[i + 1..].find('*') {
                    let inner = &text[i + 1..i + 1 + rel];
                    if !inner.trim().is_empty() {
                        out.push_str("<em>");
                        push_inline(out, inner);
                        out.push_str("</em>");
                        i += 1 + rel + 1;
                        continue;
                    }
                }
            }
            b'_' => {
                let prev_alnum = i > 0
                    && text[..i]
                        .chars()
                        .next_back()
                        .is_some_and(|c| c.is_alphanumeric());
                if !prev_alnum {
                    if let Some(rel) = text[i + 1..].find('_') {
                        let close = i + 1 + rel;
                        let next_alnum = text[close + 1..]
                            .chars()
                            .next()
                            .is_some_and(|c| c.is_alphanumeric());
                        let inner = &text[i + 1..close];
                        if !next_alnum && !inner.trim().is_empty() && !inner.contains(' ') {
                            out.push_str("<em>");
                            push_inline(out, inner);
                            out.push_str("</em>");
                            i = close + 1;
                            continue;
                        }
                    }
                }
            }
            b'[' => {
                if let Some(close_rel) = text[i + 1..].find(']') {
                    let close = i + 1 + close_rel;
                    if close + 1 < bytes.len() && bytes[close + 1] == b'(' {
                        if let Some(paren_rel) = text[close + 2..].find(')') {
                            let label = &text[i + 1..close];
                            let href_raw = &text[close + 2..close + 2 + paren_rel];
                            let href = href_raw.split_whitespace().next().unwrap_or("");
                            let safe = if href.starts_with("http://")
                                || href.starts_with("https://")
                                || href.starts_with('#')
                            {
                                href
                            } else {
                                "#"
                            };
                            out.push_str("<a href=\"");
                            push_escaped_html(out, safe);
                            out.push_str("\" target=\"_blank\" rel=\"noopener noreferrer\">");
                            push_inline(out, label);
                            out.push_str("</a>");
                            i = close + 2 + paren_rel + 1;
                            continue;
                        }
                    }
                }
            }
            _ => {}
        }

        // Advance one UTF-8 character safely and push with HTML escaping.
        let ch = text[i..].chars().next().expect("valid utf8 boundary");
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
        i += ch.len_utf8();
    }
}

pub fn render_inline(text: &str) -> String {
    inline(text)
}

fn inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_inline(&mut out, text);
    out
}

fn is_table_separator(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('-') || !trimmed.contains('|') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

fn split_row(line: &str) -> Vec<String> {
    let trimmed = line.trim();
    let trimmed = trimmed.strip_prefix('|').unwrap_or(trimmed);
    let trimmed = if trimmed.ends_with('|') && !trimmed.ends_with("\\|") {
        &trimmed[..trimmed.len() - 1]
    } else {
        trimmed
    };

    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut in_code = false;
    let mut chars = trimmed.chars().peekable();

    while let Some(ch) = chars.next() {
        if ch == '\\' && chars.peek() == Some(&'|') {
            chars.next();
            cur.push('|');
            continue;
        }
        if ch == '`' {
            in_code = !in_code;
            cur.push(ch);
            continue;
        }
        if ch == '|' && !in_code {
            cells.push(cur.trim().to_string());
            cur.clear();
            continue;
        }
        cur.push(ch);
    }
    cells.push(cur.trim().to_string());
    cells
}

fn render_table(lines: &[&str]) -> String {
    let mut out = String::from("<div class=\"md-table\"><table>");
    let header = split_row(lines.first().copied().unwrap_or(""));
    let col_count = header.len().max(1);
    out.push_str("<thead><tr>");
    for cell in &header {
        out.push_str(&format!("<th>{}</th>", inline(cell)));
    }
    out.push_str("</tr></thead><tbody>");
    for row in lines.iter().skip(2) {
        if row.trim().is_empty() {
            continue;
        }
        out.push_str("<tr>");
        let mut cells = split_row(row);
        if cells.len() > col_count {
            let tail = cells.split_off(col_count - 1).join(" | ");
            if let Some(last) = cells.last_mut() {
                last.push_str(" | ");
                last.push_str(&tail);
            }
        }
        while cells.len() < col_count {
            cells.push(String::new());
        }
        for cell in cells {
            out.push_str(&format!("<td>{}</td>", inline(&cell)));
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table></div>");
    out
}

fn render_list(items: &[(usize, bool, String)]) -> String {
    if items.is_empty() {
        return String::new();
    }

    // A list item is (indent level, ordered?, text). Track the open lists in a
    // stack so nesting levels open and close exactly once.
    let mut out = String::new();
    let mut stack: Vec<(usize, bool)> = Vec::new();

    for (level, ordered, text) in items {
        let level = *level;

        while stack.last().map(|(depth, _)| *depth > level).unwrap_or(false) {
            let (_, was_ordered) = stack.pop().expect("non-empty");
            out.push_str(if was_ordered { "</li></ol>" } else { "</li></ul>" });
        }

        match stack.last() {
            Some((depth, was_ordered)) if *depth == level => {
                if *was_ordered != *ordered {
                    // Same depth but a different list type: close and reopen.
                    out.push_str(if *was_ordered { "</li></ol>" } else { "</li></ul>" });
                    stack.pop();
                    out.push_str(if *ordered { "<ol>" } else { "<ul>" });
                    stack.push((level, *ordered));
                } else {
                    out.push_str("</li>");
                }
            }
            Some(_) => {
                // Deeper level: nest a new list inside the previous item.
                out.push_str(if *ordered { "<ol>" } else { "<ul>" });
                stack.push((level, *ordered));
            }
            None => {
                out.push_str(if *ordered { "<ol>" } else { "<ul>" });
                stack.push((level, *ordered));
            }
        }

        out.push_str("<li>");
        out.push_str(&inline(text));
    }

    while let Some((_, was_ordered)) = stack.pop() {
        out.push_str(if was_ordered { "</li></ol>" } else { "</li></ul>" });
    }
    out
}

pub fn render_markdown(markdown: &str) -> String {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut out = String::with_capacity(markdown.len() + markdown.len() / 4);
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code blocks
        if trimmed.starts_with("```") {
            let lang = trimmed.trim_start_matches('`').trim().to_ascii_lowercase();
            let mut body: Vec<&str> = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                body.push(lines[i]);
                i += 1;
            }
            let closed = i < lines.len();
            if closed {
                i += 1;
            }
            let code = body.join("\n");
            // Wait for the closing fence before emitting a Mermaid mount so
            // streaming partial diagrams do not trigger Mermaid syntax errors.
            if lang == "mermaid" && closed {
                out.push_str(&format!(
                    "<pre class=\"mermaid\">{}</pre>",
                    escape_html(&code)
                ));
            } else {
                let language_class = if lang.is_empty() {
                    String::new()
                } else {
                    format!(" class=\"language-{}\"", escape_html(&lang))
                };
                out.push_str(&format!(
                    "<pre class=\"md-code\"><code{}>{}</code></pre>",
                    language_class,
                    escape_html(&code)
                ));
            }
            continue;
        }

        // Horizontal rule
        if (trimmed.chars().all(|c| c == '-') && trimmed.len() >= 3)
            || (trimmed.chars().all(|c| c == '*') && trimmed.len() >= 3)
            || (trimmed.chars().all(|c| c == '_') && trimmed.len() >= 3)
        {
            out.push_str("<hr/>");
            i += 1;
            continue;
        }

        // Headings
        if let Some(rest) = trimmed.strip_prefix('#') {
            let level = 1 + rest.chars().take_while(|c| *c == '#').count();
            let text = trimmed.trim_start_matches('#').trim();
            if !text.is_empty() && level <= 6 {
                let id = slugify(text);
                out.push_str(&format!(
                    "<h{level} id=\"{id}\">{}</h{level}>",
                    inline(text)
                ));
                i += 1;
                continue;
            }
        }

        // Tables
        if trimmed.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]) {
            let mut table_lines: Vec<&str> = vec![line, lines[i + 1]];
            i += 2;
            while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                table_lines.push(lines[i]);
                i += 1;
            }
            out.push_str(&render_table(&table_lines));
            continue;
        }

        // Blockquote
        if trimmed.starts_with('>') {
            let mut body: Vec<String> = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                body.push(
                    lines[i]
                        .trim_start()
                        .trim_start_matches('>')
                        .trim_start()
                        .to_string(),
                );
                i += 1;
            }
            out.push_str(&format!(
                "<blockquote>{}</blockquote>",
                inline(&body.join(" "))
            ));
            continue;
        }

        // Lists (with nesting by indentation and loose-list blank line continuity)
        if is_bullet_item(trimmed) || is_ordered_item(trimmed) {
            let mut items: Vec<(usize, bool, String)> = Vec::new();
            while i < lines.len() {
                let current = lines[i];
                let current_trimmed = current.trim_start();
                if current_trimmed.is_empty() {
                    // Look ahead across blank lines: if the next non-empty line is
                    // another list item, keep the list contiguous so `<ol>` numbering
                    // does not reset to `1.` on loose Markdown lists.
                    let mut next_non_empty = i + 1;
                    while next_non_empty < lines.len() && lines[next_non_empty].trim().is_empty() {
                        next_non_empty += 1;
                    }
                    if next_non_empty < lines.len() {
                        let peek = lines[next_non_empty].trim_start();
                        if is_bullet_item(peek) || is_ordered_item(peek) {
                            i = next_non_empty;
                            continue;
                        }
                    }
                    break;
                }
                let indent = current
                    .chars()
                    .take_while(|c| *c == ' ' || *c == '\t')
                    .map(|c| if c == '\t' { 2 } else { 1 })
                    .sum::<usize>();
                let level = if indent == 0 {
                    0
                } else if indent <= 3 {
                    1
                } else {
                    2
                };
                if is_bullet_item(current_trimmed) {
                    items.push((
                        level,
                        false,
                        current_trimmed[2..].trim().to_string(),
                    ));
                } else if is_ordered_item(current_trimmed) {
                    let text = current_trimmed
                        .split_once('.')
                        .map(|(_, rest)| rest.trim().to_string())
                        .unwrap_or_default();
                    items.push((level, true, text));
                } else if indent >= 2 && !items.is_empty() && !current_trimmed.starts_with('#') && !current_trimmed.starts_with("```") {
                    if let Some((_, _, prev_text)) = items.last_mut() {
                        prev_text.push(' ');
                        prev_text.push_str(current_trimmed.trim());
                    }
                } else {
                    break;
                }
                i += 1;
            }
            out.push_str(&render_list(&items));
            continue;
        }

        // Paragraph
        let mut paragraph: Vec<&str> = Vec::new();
        while i < lines.len() {
            let current = lines[i];
            let current_trimmed = current.trim();
            if current_trimmed.is_empty()
                || current_trimmed.starts_with('#')
                || current_trimmed.starts_with("```")
                || current_trimmed.starts_with('>')
                || is_bullet_item(current_trimmed)
                || is_ordered_item(current_trimmed)
                || (current_trimmed.contains('|')
                    && i + 1 < lines.len()
                    && is_table_separator(lines[i + 1]))
            {
                break;
            }
            paragraph.push(current_trimmed);
            i += 1;
        }
        if !paragraph.is_empty() {
            out.push_str(&format!("<p>{}</p>", inline(&paragraph.join(" "))));
        } else if i < lines.len() {
            // Defensive progress guarantee: never stall on an unconsumed line
            // (e.g. a bare `#` / `###` mid-stream or a `#######` level-7 line).
            out.push_str(&format!("<p>{}</p>", inline(lines[i].trim())));
            i += 1;
        }
    }

    out
}

fn is_bullet_item(line: &str) -> bool {
    line.starts_with("- ") || line.starts_with("* ") || line.starts_with("+ ")
}

fn is_ordered_item(line: &str) -> bool {
    let mut chars = line.chars();
    let mut digits = 0;
    while let Some(c) = chars.next() {
        if c.is_ascii_digit() {
            digits += 1;
        } else {
            return digits > 0 && c == '.' && chars.next().map(|c| c == ' ').unwrap_or(false);
        }
    }
    false
}

#[derive(Debug, Clone, PartialEq)]
pub struct OutlineItem {
    pub level: usize,
    pub text: String,
    pub id: String,
}

pub fn extract_outline(markdown: &str) -> Vec<OutlineItem> {
    let mut items = Vec::new();
    let mut in_code = false;
    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix('#') {
            let level = 1 + rest.chars().take_while(|c| *c == '#').count();
            if level > 3 {
                continue;
            }
            let text = trimmed.trim_start_matches('#').trim().to_string();
            if text.is_empty() {
                continue;
            }
            items.push(OutlineItem {
                level,
                id: slugify(&text),
                text,
            });
        }
    }
    items
}

/// Very small inline-to-plain-text helper used for summaries/previews.
pub fn strip_markdown(markdown: &str) -> String {
    markdown
        .replace("```", "")
        .replace(['#', '*', '`', '>'], "")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_sibling_bullets_without_stray_tags() {
        let html = render_markdown("- satu\n- dua\n- tiga\n");
        assert_eq!(
            html,
            "<ul><li>satu</li><li>dua</li><li>tiga</li></ul>"
        );
    }

    #[test]
    fn renders_nested_bullets() {
        let html = render_markdown("- satu\n  - anak\n- dua\n");
        assert_eq!(
            html,
            "<ul><li>satu<ul><li>anak</li></ul></li><li>dua</li></ul>"
        );
    }

    #[test]
    fn renders_ordered_list() {
        let html = render_markdown("1. satu\n2. dua\n");
        assert_eq!(html, "<ol><li>satu</li><li>dua</li></ol>");
    }

    #[test]
    fn renders_table_with_header_and_rows() {
        let html = render_markdown("| A | B |\n| --- | --- |\n| 1 | 2 |\n");
        assert!(html.contains("<th>A</th>"));
        assert!(html.contains("<td>1</td>"));
    }

    #[test]
    fn keeps_mermaid_fences_for_client_rendering() {
        let html = render_markdown("```mermaid\nflowchart LR\n  A --> B\n```");
        assert!(html.contains("class=\"mermaid\""));
        assert!(html.contains("flowchart LR"));
    }

    #[test]
    fn defers_unclosed_mermaid_fence_until_closed() {
        let html = render_markdown("```mermaid\nflowchart LR\n  A -->");
        assert!(!html.contains("class=\"mermaid\""));
        assert!(html.contains("language-mermaid"));
    }

    #[test]
    fn escapes_raw_html() {
        let html = render_markdown("<script>alert(1)</script>");
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
    }

    #[test]
    fn extracts_headings_for_outline() {
        let outline = extract_outline("# Satu\n\n## Dua\n\n```\n## not-a-heading\n```\n");
        assert_eq!(outline.len(), 2);
        assert_eq!(outline[1].text, "Dua");
        assert_eq!(outline[1].level, 2);
    }

    #[test]
    fn preserves_pipes_in_code_spans_and_loose_ordered_lists() {
        let md = "1. Langkah satu\n\n2. Langkah dua\n\n| ID | Status |\n| --- | --- |\n| **API-1** | `200 | 409` <br/> Sedia |\n";
        let html = render_markdown(md);
        assert!(html.contains("<ol><li>Langkah satu</li><li>Langkah dua</li></ol>"));
        assert!(html.contains("<code>200 | 409</code> <br/> Sedia"));
    }

    #[test]
    fn preserves_intraword_underscores_in_identifiers() {
        let html = render_inline("Medan (id, owner_id, ip_address) dan kod SSH_UNREACHABLE/SSH_AUTH_FAILED serta _penting_.");
        assert!(html.contains("owner_id, ip_address"));
        assert!(html.contains("SSH_UNREACHABLE/SSH_AUTH_FAILED"));
        assert!(!html.contains("<em>UNREACHABLE"));
        assert!(html.contains("<em>penting</em>"));
    }

    #[test]
    fn does_not_hang_on_bare_hashes_or_deep_headings_mid_stream() {
        let html = render_markdown("# Tajuk\n\n##\n### \n####### Terlalu dalam\n+ item");
        assert!(html.contains("<h1 id=\"tajuk\">Tajuk</h1>"));
        assert!(html.contains("<li>item</li>"));
    }
}
