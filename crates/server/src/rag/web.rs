use std::collections::HashSet;
use std::sync::OnceLock;

use serde_json::Value;
use sqlx::SqlitePool;

use crate::db;
use crate::error::AppResult;
use crate::model::Plan;
use crate::util::urlencode_query_param;

use super::nlp::{extract_key_tags, stem_malay, tokenize_clean, truncate_clean};
use super::{NewChunk, WebRagSource};

fn web_http_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent("KrafPRD/1.0 (+https://github.com/krafprd/krafprd)")
            .connect_timeout(std::time::Duration::from_secs(3))
            .timeout(std::time::Duration::from_millis(4500))
            .build()
            .expect("failed to build web RAG HTTP client")
    })
}

pub(super) fn strip_html_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_tag = false;
    for ch in raw.chars() {
        match ch {
            '<' => {
                in_tag = true;
                out.push(' ');
            }
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&#x27;", "'")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn translate_malay_concept_to_en(tok: &str) -> Option<&'static str> {
    match tok {
        "portfolio" | "peribadi" | "profil" => Some("portfolio"),
        "linktree" | "pautan" | "bio" => Some("link-in-bio"),
        "laman" | "website" | "portal" => Some("cms"),
        "invois" | "sebut" | "resit" | "bil" => Some("invoicing"),
        "cukai" | "sst" | "akaun" | "perakaunan" => Some("accounting"),
        "klinik" | "pergigian" | "pesakit" | "doktor" | "hospital" | "farmasi" => Some("clinic"),
        "tempahan" | "janji" | "temu" | "kalendar" | "jadual" | "slot" => Some("booking"),
        "inventori" | "stok" | "gudang" | "kod" | "barcode" => Some("inventory"),
        "kedai" | "runcit" | "pos" | "jualan" => Some("pos"),
        "edagang" | "e-dagang" | "pasaran" | "troli" | "pesanan" => Some("ecommerce"),
        "penghantaran" | "kurier" | "logistik" => Some("logistics"),
        "kursus" | "pembelajaran" | "pelajar" | "kuiz" | "sijil" | "sekolah" | "tuisyen" => {
            Some("lms")
        }
        "bengkel" => Some("workshop"),
        "kereta" | "kenderaan" => Some("automotive"),
        "servis" => Some("service"),
        "homestay" | "hotel" | "bilik" | "penginapan" => Some("hospitality"),
        "restoran" | "kafe" | "makanan" | "menu" => Some("restaurant"),
        "masjid" | "derma" | "zakat" | "wakaf" | "kempen" => Some("crowdfunding"),
        "cuti" | "pekerja" | "staf" | "gaji" | "kehadiran" => Some("hr"),
        "kewangan" | "perbelanjaan" | "bajet" | "tabung" => Some("expense"),
        "hartanah" => Some("property"),
        "sewa" | "penyewa" => Some("rental"),
        "gelanggang" | "futsal" | "badminton" | "sukan" => Some("court"),
        "dobi" => Some("laundry"),
        "sembang" | "mesej" | "komuniti" | "forum" => Some("community"),
        _ => None,
    }
}

/// Builds concise search queries (English software query + local topic query) from a raw idea.
pub fn build_web_search_queries(idea: &str) -> (String, String) {
    let raw_tokens = tokenize_clean(idea);
    let mut en_concepts: Vec<String> = Vec::new();
    let mut local_terms: Vec<String> = Vec::new();
    let mut seen_en = HashSet::new();

    for tok in &raw_tokens {
        if local_terms.len() < 5 {
            local_terms.push(tok.clone());
        }
        let stem = stem_malay(tok);
        if let Some(mapped) =
            translate_malay_concept_to_en(tok).or_else(|| translate_malay_concept_to_en(&stem))
        {
            for word in mapped.split_whitespace() {
                if seen_en.insert(word.to_string()) {
                    en_concepts.push(word.to_string());
                }
            }
        } else if tok.is_ascii() && tok.chars().count() >= 3 && !is_common_malay_only(tok) {
            if seen_en.insert(tok.clone()) {
                en_concepts.push(tok.clone());
            }
        }
    }

    let en_query = if en_concepts.is_empty() {
        local_terms.iter().take(3).cloned().collect::<Vec<_>>().join(" ")
    } else {
        en_concepts.into_iter().take(4).collect::<Vec<_>>().join(" ")
    };
    let local_query = local_terms.into_iter().take(4).collect::<Vec<_>>().join(" ");
    (en_query, local_query)
}

fn is_common_malay_only(tok: &str) -> bool {
    matches!(
        tok,
        "pengurusan" | "urus" | "harian" | "bulanan" | "ringkas" | "mudah" | "pantas"
            | "lengkap" | "bersepadu" | "automatik" | "tempatan" | "awam" | "admin"
            | "pemilik" | "pelanggan" | "pengguna" | "laporan" | "notifikasi" | "peringatan"
    )
}

async fn fetch_wikipedia_extracts(lang_code: &str, query: &str, limit: usize) -> Vec<NewChunk> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let url = format!(
        "https://{lang_code}.wikipedia.org/w/api.php?action=query&generator=search&gsrsearch={}&gsrlimit={limit}&prop=extracts|info&inprop=url&exintro=1&explaintext=1&exchars=850&format=json",
        urlencode_query_param(query)
    );
    let Ok(resp) = web_http_client().get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(pages) = data.pointer("/query/pages").and_then(Value::as_object) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for page in pages.values() {
        let title = page
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let extract = page
            .get("extract")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if title.is_empty() || extract.chars().count() < 60 {
            continue;
        }
        let page_url = page
            .get("canonicalurl")
            .or_else(|| page.get("fullurl"))
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "https://{lang_code}.wikipedia.org/wiki/{}",
                    urlencode_query_param(&title.replace(' ', "_"))
                )
            });
        let content = format!(
            "Web Reference ({title} — {page_url}):\n{}",
            truncate_clean(extract, 820)
        );
        out.push(NewChunk {
            source_type: "web_search".to_string(),
            source_id: page_url,
            title: title.to_string(),
            section: format!("Wikipedia ({})", lang_code.to_uppercase()),
            tags: extract_key_tags(&format!("{title} {query} {extract}")),
            language: lang_code.to_string(),
            content,
        });
    }
    out
}

async fn fetch_github_software_refs(query: &str, limit: usize) -> Vec<NewChunk> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    // Keep 2 core terms for GitHub search so strict AND matching still yields top OSS projects.
    let short_q = query
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let url = format!(
        "https://api.github.com/search/repositories?q={}&sort=stars&per_page={limit}",
        urlencode_query_param(&short_q)
    );
    let Ok(resp) = web_http_client()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(items) = data.get("items").and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for item in items.iter().take(limit) {
        let full_name = item
            .get("full_name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let desc = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let html_url = item
            .get("html_url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if full_name.is_empty() || desc.chars().count() < 20 || html_url.is_empty() {
            continue;
        }
        let topics: Vec<&str> = item
            .get("topics")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .take(8)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let stars = item
            .get("stargazers_count")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let topic_line = if topics.is_empty() {
            String::new()
        } else {
            format!("\nKey Ecosystem Topics & Capabilities: {}", topics.join(", "))
        };
        let content = format!(
            "Open-Source Product Reference ({full_name}, ★{stars} — {html_url}):\n{desc}{topic_line}"
        );
        out.push(NewChunk {
            source_type: "web_search".to_string(),
            source_id: html_url.to_string(),
            title: full_name.to_string(),
            section: "GitHub OSS".to_string(),
            tags: extract_key_tags(&format!("{full_name} {desc} {}", topics.join(" "))),
            language: "en".to_string(),
            content,
        });
    }
    out
}

async fn fetch_hn_product_discussions(query: &str, limit: usize) -> Vec<NewChunk> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let short_q = query
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let url = format!(
        "https://hn.algolia.com/api/v1/search?query={}&tags=show_hn&hitsPerPage={limit}",
        urlencode_query_param(&short_q)
    );
    let Ok(resp) = web_http_client().get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    };
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let Some(hits) = data.get("hits").and_then(Value::as_array) else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for hit in hits.iter().take(limit) {
        let title = hit
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let story = hit
            .get("story_text")
            .and_then(Value::as_str)
            .map(strip_html_tags)
            .unwrap_or_default();
        if title.is_empty() && story.is_empty() {
            continue;
        }
        let object_id = hit.get("objectID").and_then(Value::as_str).unwrap_or("");
        let link = hit
            .get("url")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("https://news.ycombinator.com/item?id={object_id}"));
        let body = if story.chars().count() >= 30 {
            format!("{title}\n{}", truncate_clean(&story, 650))
        } else {
            title.to_string()
        };
        if body.chars().count() < 35 {
            continue;
        }
        out.push(NewChunk {
            source_type: "web_search".to_string(),
            source_id: link.clone(),
            title: title.trim_start_matches("Show HN:").trim().to_string(),
            section: "Product Launch".to_string(),
            tags: extract_key_tags(&format!("{query} {body}")),
            language: "en".to_string(),
            content: format!("Real-World Product Launch ({link}):\n{body}"),
        });
    }
    out
}

async fn fetch_ddg_instant(query: &str) -> Vec<NewChunk> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let short_q = query
        .split_whitespace()
        .take(2)
        .collect::<Vec<_>>()
        .join(" ");
    let url = format!(
        "https://api.duckduckgo.com/?q={}&format=json&no_html=1&skip_disambig=1",
        urlencode_query_param(&short_q)
    );
    let Ok(resp) = web_http_client().get(&url).send().await else {
        return Vec::new();
    };
    if !resp.status().is_success() {
        return Vec::new();
    }
    let Ok(data) = resp.json::<Value>().await else {
        return Vec::new();
    };
    let abstract_text = data
        .get("AbstractText")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if abstract_text.chars().count() < 50 {
        return Vec::new();
    }
    let heading = data
        .get("Heading")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(&short_q);
    let abs_url = data
        .get("AbstractURL")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://duckduckgo.com");
    vec![NewChunk {
        source_type: "web_search".to_string(),
        source_id: abs_url.to_string(),
        title: heading.to_string(),
        section: "Web Summary".to_string(),
        tags: extract_key_tags(&format!("{heading} {abstract_text}")),
        language: "en".to_string(),
        content: format!(
            "Web Summary ({heading} — {abs_url}):\n{}",
            truncate_clean(abstract_text, 750)
        ),
    }]
}

/// Lists currently indexed `web_search` sources for a plan.
pub async fn list_web_sources(pool: &SqlitePool, plan_id: &str) -> AppResult<Vec<WebRagSource>> {
    let rows = db::list_web_rag_chunks(pool, plan_id, 8).await?;

    Ok(rows
        .into_iter()
        .map(|row| {
            let snippet = row
                .content
                .lines()
                .skip(1)
                .collect::<Vec<_>>()
                .join(" ");
            let snippet = if snippet.trim().is_empty() {
                truncate_clean(&row.content, 160)
            } else {
                truncate_clean(&snippet, 160)
            };
            WebRagSource {
                title: row.title,
                url: row.source_id,
                provider: row.section,
                snippet,
            }
        })
        .collect())
}

/// Automatically searches public web knowledge sources related to `plan.idea`
/// when no manual RAG attachment is uploaded (or when `force_refresh` is requested),
/// caching the resulting chunks in SQLite FTS5 for subsequent workflow steps.
pub async fn ensure_web_rag_for_idea(
    pool: &SqlitePool,
    plan: &Plan,
    force_refresh: bool,
) -> AppResult<Vec<WebRagSource>> {
    if plan.idea.trim().is_empty() {
        return Ok(Vec::new());
    }

    let idea_sig: String = plan.idea.trim().chars().take(160).collect();
    if !force_refresh {
        let existing = list_web_sources(pool, &plan.id).await?;
        let prev_sig = db::get_web_rag_signature(pool, &plan.id).await?;
        if !existing.is_empty() && prev_sig.as_deref() == Some(idea_sig.as_str()) {
            return Ok(existing);
        }
    }

    let (en_query, local_query) = build_web_search_queries(&plan.idea);

    // Hermetic local mock mode (unit tests or Playwright offline E2E suite).
    if cfg!(test)
        || std::env::var("KRAFPRD_MOCK_UPSTREAM")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .is_some()
    {
        let mock_chunks = vec![NewChunk {
            source_type: "web_search".to_string(),
            source_id: format!(
                "https://en.wikipedia.org/wiki/Special:Search?search={}",
                urlencode_query_param(&en_query)
            ),
            title: format!(
                "Rujukan Web: {}",
                if en_query.is_empty() {
                    &local_query
                } else {
                    &en_query
                }
            ),
            section: "Web Search".to_string(),
            tags: extract_key_tags(&format!("{} {}", plan.idea, en_query)),
            language: plan.language.clone(),
            content: format!(
                "Web Research Context for \"{}\": Standard industry workflows, user roles, validation rules, and data model patterns.",
                truncate_clean(&plan.idea, 180)
            ),
        }];
        db::replace_web_search_chunks(pool, &plan.id, &mock_chunks).await?;
        db::set_web_rag_signature(pool, &plan.id, &idea_sig).await?;
        return list_web_sources(pool, &plan.id).await;
    }

    tracing::info!(
        plan_id = %plan.id,
        en_query = %en_query,
        local_query = %local_query,
        "fetching web RAG context for idea"
    );

    let wiki_en_q = format!("{en_query} software");
    let run_ms_wiki = plan.language != "en" && !local_query.is_empty();
    let (gh_chunks, wiki_en_chunks, wiki_ms_chunks, hn_chunks, ddg_chunks) = tokio::join!(
        fetch_github_software_refs(&en_query, 3),
        fetch_wikipedia_extracts("en", &wiki_en_q, 2),
        async {
            if run_ms_wiki {
                fetch_wikipedia_extracts("ms", &local_query, 2).await
            } else {
                Vec::new()
            }
        },
        fetch_hn_product_discussions(&en_query, 2),
        fetch_ddg_instant(&en_query),
    );

    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut merged: Vec<NewChunk> = Vec::new();
    for chunk in gh_chunks
        .into_iter()
        .chain(hn_chunks)
        .chain(wiki_en_chunks)
        .chain(wiki_ms_chunks)
        .chain(ddg_chunks)
    {
        if seen_urls.insert(chunk.source_id.clone()) {
            merged.push(chunk);
        }
        if merged.len() >= 7 {
            break;
        }
    }

    if !merged.is_empty() {
        db::replace_web_search_chunks(pool, &plan.id, &merged).await?;
        db::set_web_rag_signature(pool, &plan.id, &idea_sig).await?;
    }

    list_web_sources(pool, &plan.id).await
}
