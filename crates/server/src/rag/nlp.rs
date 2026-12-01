use std::collections::HashSet;

fn stopword(tok: &str) -> bool {
    matches!(
        tok,
        "yang" | "dan" | "atau" | "untuk" | "dengan" | "dalam" | "pada" | "dari" | "daripada"
            | "kepada" | "adalah" | "ialah" | "akan" | "boleh" | "dapat" | "perlu" | "saya"
            | "kami" | "anda" | "kita" | "mahu" | "ingin" | "nak" | "bina" | "buat" | "satu"
            | "sebuah" | "ini" | "itu" | "juga" | "bagi" | "seperti" | "ala" | "macam" | "lebih"
            | "the" | "and" | "for" | "with" | "from" | "that" | "this" | "into" | "your"
            | "have" | "will" | "can" | "want" | "build" | "create" | "make" | "system"
            | "application" | "app" | "sistem" | "aplikasi" | "perisian" | "software"
    )
}

/// Lightweight Bahasa Melayu affix stripper so morphological variants
/// (`pengurusan` -> `urus`, `pembayaran` -> `bayar`, `penerbitan` -> `terbit`) align.
pub(super) fn stem_malay(word: &str) -> String {
    let mut s = word.to_string();
    if s.chars().count() <= 5 {
        return s;
    }
    for suffix in ["kan", "nya", "an"] {
        if s.chars().count() > 5 && s.ends_with(suffix) {
            s.truncate(s.len() - suffix.len());
            break;
        }
    }
    for (prefix, replacement) in [
        ("peng", ""),
        ("pem", ""),
        ("pen", ""),
        ("per", ""),
        ("meng", ""),
        ("mem", ""),
        ("men", ""),
        ("ber", ""),
        ("ter", ""),
        ("ke", ""),
        ("di", ""),
        ("se", ""),
    ] {
        if s.chars().count() > 5 && s.starts_with(prefix) {
            let rest = &s[prefix.len()..];
            if rest.chars().count() >= 4 {
                s = format!("{replacement}{rest}");
                break;
            }
        }
    }
    s
}

fn bilingual_synonyms(token: &str) -> &'static [&'static str] {
    match token {
        "portfolio" | "peribadi" | "personal" | "linktree" | "bio" => {
            &["portfolio", "peribadi", "personal", "linktree", "profil", "profile", "cms", "seo"]
        }
        "website" | "laman" | "web" | "portal" => &["website", "laman", "portal", "seo"],
        "invois" | "invoice" | "sebut" | "quotation" | "cukai" | "sst" | "akaun" | "resit" => {
            &["invois", "invoice", "quotation", "sst", "lhdn", "myinvois", "payment", "bayaran"]
        }
        "klinik" | "clinic" | "doktor" | "pesakit" | "patient" | "tempahan" | "booking"
        | "appointment" | "kalendar" | "slot" => {
            &["klinik", "clinic", "booking", "tempahan", "appointment", "slot", "pesakit", "patient"]
        }
        "inventori" | "inventory" | "stok" | "stock" | "gudang" | "pos" | "runcit" | "barcode"
        | "kedai" => &["inventori", "inventory", "stok", "stock", "pos", "barcode", "sku", "branch"],
        "edagang" | "ecommerce" | "marketplace" | "troli" | "cart" | "checkout" | "pesanan"
        | "order" | "kurier" | "shipping" => {
            &["ecommerce", "marketplace", "cart", "checkout", "order", "shipping", "voucher"]
        }
        "kursus" | "course" | "lms" | "pelajar" | "kuiz" | "quiz" | "sijil" | "kelas" => {
            &["lms", "course", "kursus", "quiz", "kuiz", "certificate", "sijil"]
        }
        "saas" | "crm" | "hr" | "cuti" | "kelulusan" | "approval" | "organisasi" | "tenant" => {
            &["saas", "rbac", "tenant", "approval", "kelulusan", "audit"]
        }
        "ai" | "llm" | "chatbot" | "rag" | "ejen" | "agent" => {
            &["ai", "llm", "chatbot", "rag", "agent", "streaming"]
        }
        "bayaran" | "pembayaran" | "payment" | "deposit" | "fpx" | "stripe" => {
            &["payment", "bayaran", "fpx", "stripe", "deposit", "webhook"]
        }
        _ => &[],
    }
}

pub(super) fn tokenize_clean(input: &str) -> Vec<String> {
    input
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '-' && c != '_')
        .map(|s| s.trim_matches(['-', '_']))
        .filter(|s| s.chars().count() >= 2 && !stopword(s))
        .map(str::to_string)
        .collect()
}

/// Expands a raw query with stemmed Malay variants and bilingual domain synonyms.
pub fn build_expanded_query_terms(raw_query: &str) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();

    for tok in tokenize_clean(raw_query) {
        let fts_safe: String = tok
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if fts_safe.chars().count() >= 2 && seen.insert(fts_safe.clone()) {
            out.push(fts_safe.clone());
        }
        let stemmed = stem_malay(&fts_safe);
        if stemmed.chars().count() >= 4 && seen.insert(stemmed.clone()) {
            out.push(stemmed.clone());
        }
        for syn in bilingual_synonyms(&fts_safe)
            .iter()
            .chain(bilingual_synonyms(&stemmed).iter())
        {
            let s = (*syn).to_string();
            if seen.insert(s.clone()) {
                out.push(s);
            }
        }
        if out.len() >= 32 {
            break;
        }
    }
    out
}

pub(super) fn extract_key_tags(text: &str) -> String {
    let mut seen = HashSet::new();
    let mut tags = Vec::new();
    for tok in tokenize_clean(text) {
        if seen.insert(tok.clone()) {
            tags.push(tok);
        }
        if tags.len() >= 18 {
            break;
        }
    }
    tags.join(" ")
}

pub(super) fn char_trigrams(text: &str) -> HashSet<[char; 3]> {
    let chars: Vec<char> = text
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .take(900)
        .collect();
    let mut set = HashSet::with_capacity(chars.len());
    for win in chars.windows(3) {
        set.insert([win[0], win[1], win[2]]);
    }
    set
}

pub(super) fn trigram_jaccard(a: &HashSet<[char; 3]>, b: &HashSet<[char; 3]>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = (a.len() + b.len()) as f64 - inter;
    if union <= 0.0 {
        0.0
    } else {
        inter / union
    }
}

pub(super) fn truncate_clean(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.trim().to_string();
    }
    let cut: String = text.chars().take(max_chars).collect();
    if let Some(pos) = cut.rfind(['\n', '.', ' ']) {
        if pos > max_chars / 2 {
            return format!("{}...", cut[..pos].trim_end());
        }
    }
    format!("{}...", cut.trim_end())
}

pub(super) fn tail_chars(text: &str, count: usize) -> String {
    let total = text.chars().count();
    if total <= count {
        return text.to_string();
    }
    text.chars().skip(total - count).collect()
}
