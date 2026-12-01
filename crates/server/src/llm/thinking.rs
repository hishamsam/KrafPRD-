pub fn strip_think_blocks(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;
    while let Some(start_rel) = lower[cursor..].find("<think>") {
        let start = cursor + start_rel;
        out.push_str(&input[cursor..start]);
        match lower[start..].find("</think>") {
            Some(end_rel) => cursor = start + end_rel + "</think>".len(),
            None => return out,
        }
    }
    out.push_str(&input[cursor..]);
    out
}

/// Incremental filter that suppresses inline `<think>...</think>` blocks emitted
/// by some OpenAI-compatible reasoning proxies inside `delta.content`.
pub(super) struct ThinkFilter {
    in_think: bool,
    pending: String,
    pub(super) saw_think: bool,
}

impl ThinkFilter {
    pub(super) fn new() -> Self {
        Self {
            in_think: false,
            pending: String::new(),
            saw_think: false,
        }
    }

    pub(super) fn push(&mut self, chunk: &str, emit: &mut dyn FnMut(&str)) {
        self.pending.push_str(chunk);
        loop {
            if self.in_think {
                let lower = self.pending.to_ascii_lowercase();
                if let Some(pos) = lower.find("</think>") {
                    self.pending.drain(..pos + "</think>".len());
                    self.in_think = false;
                    // Strip leading blank lines directly after </think>
                    let trimmed_len = self.pending.len() - self.pending.trim_start_matches(['\r', '\n']).len();
                    if trimmed_len > 0 {
                        self.pending.drain(..trimmed_len);
                    }
                    continue;
                }
                // Keep at most 8 bytes so a split `</think>` tag can still match.
                if self.pending.len() > 8 {
                    let mut cut = self.pending.len() - 8;
                    while cut > 0 && !self.pending.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    self.pending.drain(..cut);
                }
                break;
            } else {
                let lower = self.pending.to_ascii_lowercase();
                if let Some(pos) = lower.find("<think>") {
                    if pos > 0 {
                        emit(&self.pending[..pos]);
                    }
                    self.pending.drain(..pos + "<think>".len());
                    self.in_think = true;
                    self.saw_think = true;
                    continue;
                }
                // Hold trailing bytes if they could be the start of `<think>`.
                let keep = Self::trailing_tag_prefix_len(&lower, "<think>");
                let emit_len = self.pending.len() - keep;
                if emit_len > 0 {
                    let mut safe = emit_len;
                    while safe > 0 && !self.pending.is_char_boundary(safe) {
                        safe -= 1;
                    }
                    if safe > 0 {
                        emit(&self.pending[..safe]);
                        self.pending.drain(..safe);
                    }
                }
                break;
            }
        }
    }

    pub(super) fn flush(&mut self, emit: &mut dyn FnMut(&str)) {
        if !self.in_think && !self.pending.is_empty() {
            emit(&self.pending);
        }
        self.pending.clear();
    }

    fn trailing_tag_prefix_len(lower: &str, tag: &str) -> usize {
        let max_check = lower.len().min(tag.len().saturating_sub(1));
        for len in (1..=max_check).rev() {
            if lower.is_char_boundary(lower.len() - len)
                && lower.ends_with(&tag[..len])
            {
                return len;
            }
        }
        0
    }
}
