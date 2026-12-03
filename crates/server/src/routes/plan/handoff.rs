use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap};
use axum::response::{IntoResponse, Response};

use crate::auth::OptionalAuthUser;
use crate::db;
use crate::error::AppResult;
use crate::model::{GeneratedTask, Plan};
use crate::routes::AppState;

use super::blueprint::build_roadmap_mermaid;
use super::{require_plan, require_plan_access};

pub(super) async fn agent_handoff(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    Path(plan_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    // A valid handoff token is a capability: the curl command shown in the
    // tasks panel runs from a coding agent with no session cookie, so it must
    // authorize the fetch on its own.
    let token_grants = match query.get("token").map(String::as_str).filter(|t| !t.is_empty()) {
        Some(token) => matches!(
            db::resolve_access_token(&state.pool, token, "handoff").await?,
            Some(owner) if owner == plan_id
        ),
        None => false,
    };
    let plan = if token_grants {
        require_plan(&state, &plan_id).await?
    } else {
        require_plan_access(&state, &plan_id, user.as_ref()).await?
    };
    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let features = db::list_features(&state.pool, &plan.id).await?;
    let feature_map: HashMap<String, String> =
        features.into_iter().map(|f| (f.id, f.name)).collect();
    let tasks = db::list_tasks(&state.pool, &plan.id).await?;
    let web_stack = is_web_or_ui_stack(&plan);
    let skills = HandoffSkillOptions::from_query(&query, web_stack);

    // Paid access: active subscription / free_premium, valid token, or recorded entitlement.
    let paid = user.as_ref().is_some_and(|u| u.is_premium())
        || token_grants
        || db::has_entitlement(&state.pool, &plan.id, "handoff").await?
        || db::has_entitlement(&state.pool, &plan.id, "both").await?;
    let en = plan.language == "en";
    if !paid {
        return Ok((
            [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
            handoff_preview(&plan, &tasks, en),
        )
            .into_response());
    }

    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("localhost:8787");
    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("http");
    let origin = format!("{scheme}://{host}");

    let stack_items: Vec<String> = [
        ("frontend", &plan.tech_stack.frontend),
        ("backend", &plan.tech_stack.backend),
        ("database", &plan.tech_stack.database),
        ("auth", &plan.tech_stack.auth),
        ("deployment", &plan.tech_stack.deployment),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty() && *v != "ai-pilih")
    .map(|(k, v)| format!("- {k}: {v}"))
    .collect();

    let title = plan.title.clone().unwrap_or_else(|| "Project".into());
    let blueprint = build_roadmap_mermaid(&title, &plan.roadmap);

    let context7_lines: Vec<String> = if skills.context7 {
        let mut lines = vec![
            if en {
                "## Context7 Documentation Skill (Auto-Enabled)".to_string()
            } else {
                "## Kemahiran Dokumentasi Context7 (Aktif Automatik)".to_string()
            },
            if en {
                "Before implementing any library/framework API, ALWAYS invoke the `context7` MCP tool (`resolve-library-id` -> `query-docs`) to fetch up-to-date official documentation and examples for the stack above.".to_string()
            } else {
                "Sebelum melaksanakan sebarang kod atau API rangka kerja, SENTIASA gunakan alat MCP `context7` (`resolve-library-id` -> `query-docs`) untuk mendapatkan dokumentasi rasmi dan contoh terkini bagi timbunan teknologi di atas.".to_string()
            },
            "use context7".to_string(),
            String::new(),
            if en {
                "### Context7 Check & Auto-Setup (If Not Yet Installed in Agent)".to_string()
            } else {
                "### Semakan & Pemasangan Automatik Context7 (Jika Belum Terpasang di Ejen)".to_string()
            },
            if en {
                "First check whether `context7` MCP tools (`resolve-library-id`, `query-docs`) are available in your active agent environment. If NOT installed yet, run the official Context7 auto-setup command for your client (`--antigravity`, `--claude`, `--cursor`, `--vscode`, `--codex`, `--opencode`, `--gemini`, `--copilot`, `--devin`, requires Node.js 22.13+):".to_string()
            } else {
                "Semak dahulu sama ada alat MCP `context7` (`resolve-library-id`, `query-docs`) sudah tersedia dalam persekitaran ejen anda. Jika BELUM terpasang, jalankan arahan pemasangan automatik rasmi Context7 mengikut klien anda (`--antigravity`, `--claude`, `--cursor`, `--vscode`, `--codex`, `--opencode`, `--gemini`, `--copilot`, `--devin`, memerlukan Node.js 22.13+):".to_string()
            },
            "- Recommended (`ctx7` OAuth + Skill, replace `<client>` with your client flag): `npx ctx7@latest setup --<client> --mcp --oauth --yes`".to_string(),
            "- Streamable HTTP MCP URL (`mcp.json` / `mcp_config.json`):".to_string(),
            "```json".to_string(),
            "{".to_string(),
            "  \"mcpServers\": {".to_string(),
            "    \"context7\": {".to_string(),
            "      \"serverUrl\": \"https://mcp.context7.com/mcp/oauth\"".to_string(),
            "    }".to_string(),
            "  }".to_string(),
            "}".to_string(),
            "```".to_string(),
            "- Local stdio fallback (`@upstash/context7-mcp`, if OAuth HTTP MCP is unsupported): `npx -y @upstash/context7-mcp`".to_string(),
            String::new(),
        ];
        lines.shrink_to_fit();
        lines
    } else {
        Vec::new()
    };

    let mut lines: Vec<String> = vec![
        format!("# KrafPRD Agent Execution Handoff — {title}"),
        String::new(),
        "## Context & Tech Stack".to_string(),
        if stack_items.is_empty() {
            "- Tech stack: as specified in PRD".to_string()
        } else {
            stack_items.join("\n")
        },
        String::new(),
    ];

    if !blueprint.is_empty() {
        lines.push(if en {
            "## Feature Blueprint (Mermaid)".to_string()
        } else {
            "## Pelan Ciri (Mermaid)".to_string()
        });
        lines.push("```mermaid".to_string());
        lines.push(blueprint);
        lines.push("```".to_string());
        lines.push(String::new());
    }

    lines.extend(context7_lines);
    lines.extend(build_skills_section(&skills, en));
    lines.push("## Implementation Tasks".to_string());
    lines.push("REQUIRED — Live Web Board Sync: As you work through each task below, run the `in_progress` curl before starting and the `done` curl immediately after verification so the KrafPRD web page updates automatically.".to_string());
    lines.push(String::new());
    // The agent runs these outside a browser session, so the capability token
    // that authorized the handoff fetch must ride along on each status update.
    let token_q = match query.get("token").map(String::as_str).filter(|t| !t.is_empty()) {
        Some(token) => format!("?token={token}"),
        None => String::new(),
    };

    for (idx, task) in tasks.iter().enumerate() {
        let feature = task
            .feature_id
            .as_ref()
            .and_then(|id| feature_map.get(id))
            .map(|name| format!(" ({name})"))
            .unwrap_or_default();
        let mut block = format!(
            "{}. [{}] **{}**{} — `taskId: {}`",
            idx + 1,
            task.status,
            task.title,
            feature,
            task.id
        );
        if let Some(description) = task.description.as_deref().filter(|d| !d.is_empty()) {
            block.push_str(&format!("\n   - Details: {description}"));
        }
        block.push_str(&format!(
            "\n   - Start (in_progress): `curl -s -X PATCH {origin}/api/plan/tasks/{}/status{token_q} -H \"Content-Type: application/json\" -d '{{\"status\":\"in_progress\"}}'`",
            task.id
        ));
        block.push_str(&format!(
            "\n   - Complete (done): `curl -s -X PATCH {origin}/api/plan/tasks/{}/status{token_q} -H \"Content-Type: application/json\" -d '{{\"status\":\"done\"}}'`",
            task.id
        ));
        lines.push(block);
    }

    lines.push(String::new());
    lines.push("## PRD Reference".to_string());
    lines.push(
        latest
            .map(|d| d.content)
            .unwrap_or_else(|| "(No PRD generated yet)".into()),
    );

    Ok((
        [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
        lines.join("\n"),
    )
        .into_response())
}

/// Free tier of the handoff: enough to judge the plan, not enough to hand to
/// an agent. Deliberately labelled as limited rather than silently truncated.
fn handoff_preview(plan: &Plan, tasks: &[GeneratedTask], en: bool) -> String {
    let title = plan.title.clone().unwrap_or_else(|| "Project".into());
    let stack: Vec<String> = [
        ("frontend", &plan.tech_stack.frontend),
        ("backend", &plan.tech_stack.backend),
        ("database", &plan.tech_stack.database),
        ("auth", &plan.tech_stack.auth),
        ("deployment", &plan.tech_stack.deployment),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty() && *v != "ai-pilih")
    .map(|(k, v)| format!("- {k}: {v}"))
    .collect();

    let mut lines = vec![
        format!("# KrafPRD Handoff (Preview) — {title}"),
        String::new(),
        if en {
            "**This is the free preview.** The agent-ready prompt, Context7 & skill auto-setup (Security Audit, Playwright, Impeccable), PRD reference, and full task details unlock with a KrafPRD Subscription (RM 12/month) or Free Premium."
        } else {
            "**Ini pratonton percuma.** Prompt sedia ejen, persediaan automatik Context7 & kemahiran (Audit Keselamatan, Playwright, Impeccable), rujukan PRD, dan butiran penuh tugas dibuka dengan Langganan KrafPRD (RM 12/bulan) atau Premium Percuma."
        }
        .to_string(),
        String::new(),
        if en { "## Tech Stack" } else { "## Timbunan Teknologi" }.to_string(),
    ];
    if stack.is_empty() {
        lines.push(if en { "- As specified in PRD" } else { "- Seperti dalam PRD" }.into());
    } else {
        lines.extend(stack);
    }
    lines.push(String::new());

    let blueprint = build_roadmap_mermaid(&title, &plan.roadmap);
    if !blueprint.is_empty() {
        lines.push(if en { "## Feature Blueprint (Mermaid)" } else { "## Pelan Ciri (Mermaid)" }.into());
        lines.push("```mermaid".into());
        lines.push(blueprint);
        lines.push("```".into());
        lines.push(String::new());
    }

    lines.push(if en { "## Tasks" } else { "## Tugas" }.into());
    if tasks.is_empty() {
        lines.push(if en { "_No tasks generated yet._" } else { "_Tiada tugas dijana lagi._" }.into());
    } else {
        for (idx, task) in tasks.iter().take(3).enumerate() {
            lines.push(format!("{}. **{}**", idx + 1, task.title));
        }
        if tasks.len() > 3 {
            lines.push(format!(
                "*{} {}*",
                tasks.len() - 3,
                if en { "more tasks hidden in the full handoff." } else { "tugas lagi disembunyikan dalam handoff penuh." }
            ));
        }
    }
    lines.push(String::new());
    lines.push(
        if en {
            "## Unlock the Full Handoff\nSubscribe for RM 12/month in your Dashboard to unlock unlimited PRDs, styled PDF export, and Full Agent Execution Handoff. Your BYOM keys stay yours."
        } else {
            "## Buka Handoff Penuh\nLanggan RM 12/bulan di Papan Pemuka untuk membuka PRD tanpa had, eksport PDF bergaya, dan Handoff Ejen Penuh. Kunci BYOM anda kekal milik anda."
        }
        .to_string(),
    );
    lines.push("`/dashboard`".to_string());
    lines.join("\n")
}

struct HandoffSkillOptions {
    context7: bool,
    security: bool,
    playwright: bool,
    impeccable: bool,
    quality: bool,
}

impl HandoffSkillOptions {
    fn from_query(query: &HashMap<String, String>, web_stack: bool) -> Self {
        let parse_flag = |key: &str, default: bool| -> bool {
            query.get(key).map(|v| v != "0" && v != "false").unwrap_or(default)
        };
        Self {
            context7: parse_flag("context7", true),
            security: parse_flag("security", true),
            playwright: parse_flag("playwright", web_stack),
            impeccable: parse_flag("impeccable", web_stack),
            quality: parse_flag("quality", true),
        }
    }
}

fn is_web_or_ui_stack(plan: &Plan) -> bool {
    let frontend = plan.tech_stack.frontend.trim().to_ascii_lowercase();
    if !frontend.is_empty() {
        return !matches!(
            frontend.as_str(),
            "none" | "tiada" | "cli" | "api" | "api-only" | "backend-only" | "library" | "crate" | "daemon"
        );
    }
    let combined = format!("{} {}", plan.idea, plan.tech_stack.backend).to_ascii_lowercase();
    let has_web_hint = ["web", "ui", "frontend", "dashboard", "saas", "portal", "html", "react", "next", "vue", "svelte", "leptos", "laman"]
        .iter()
        .any(|kw| combined.contains(kw));
    if has_web_hint {
        return true;
    }
    let has_cli_hint = ["cli", "command-line", "daemon", "crate", "library"]
        .iter()
        .any(|kw| combined.contains(kw));
    !has_cli_hint
}

fn build_skills_section(skills: &HandoffSkillOptions, en: bool) -> Vec<String> {
    if !skills.security && !skills.playwright && !skills.impeccable && !skills.quality {
        return Vec::new();
    }
    let mut lines = vec![
        if en {
            "## Agent Skills & Quality Guardrails (Auto-Install)".to_string()
        } else {
            "## Kemahiran Ejen & Pengawal Kualiti (Pemasangan Automatik)".to_string()
        },
        if en {
            "Check your agent skills directory (e.g. `.agents/skills/` or `~/.agents/skills/`). If any enabled skill below is missing, install it before writing production code:".to_string()
        } else {
            "Semak direktori kemahiran ejen anda (cth. `.agents/skills/` atau `~/.agents/skills/`). Jika mana-mana kemahiran aktif di bawah belum dipasang, pasangkannya sebelum menulis kod pengeluaran:".to_string()
        },
        String::new(),
    ];

    if skills.security {
        lines.push(if en {
            "### 1. Security Audit Skill (`security-audit`)"
        } else {
            "### 1. Kemahiran Audit Keselamatan (`security-audit`)"
        }.to_string());
        lines.push("- Repo: `https://github.com/cloudflare/security-audit-skill.git`".to_string());
        lines.push("- Install if missing: `git clone --depth 1 https://github.com/cloudflare/security-audit-skill.git ~/.agents/skills/security-audit-skill`".to_string());
        lines.push(if en {
            "- Usage: Audit authentication, authorization, input validation, SQL queries, and secrets handling before completing any security-sensitive task."
        } else {
            "- Penggunaan: Audit pengesahan, kebenaran, pengesahan input, kueri SQL, dan pengendalian rahsia sebelum menyelesaikan tugas sensitif keselamatan."
        }.to_string());
        lines.push(String::new());
    }

    if skills.playwright {
        lines.push(if en {
            "### 2. Playwright E2E Testing (`playwright`)"
        } else {
            "### 2. Ujian E2E Playwright (`playwright`)"
        }.to_string());
        lines.push("- Repo: `https://github.com/microsoft/playwright.git`".to_string());
        lines.push("- Install if missing: `npm i -D @playwright/test && npx playwright install` (skill reference: `https://github.com/microsoft/playwright.git`)".to_string());
        lines.push(if en {
            "- Usage: Write and execute real end-to-end browser tests for every critical user flow and UI state."
        } else {
            "- Penggunaan: Tulis dan jalankan ujian pelayar hujung-ke-hujung sebenar bagi setiap aliran pengguna dan keadaan UI kritikal."
        }.to_string());
        lines.push(String::new());
    }

    if skills.impeccable {
        lines.push(if en {
            "### 3. Impeccable UI/UX Craft (`impeccable`)"
        } else {
            "### 3. Kemahiran UI/UX Impeccable (`impeccable`)"
        }.to_string());
        lines.push("- Repo: `https://github.com/pbakaus/impeccable.git`".to_string());
        lines.push("- Install if missing: `git clone --depth 1 https://github.com/pbakaus/impeccable.git ~/.agents/skills/impeccable`".to_string());
        lines.push(if en {
            "- Usage: Apply visual hierarchy, responsive layout, typography, contrast, and accessible interaction polish to all frontend views."
        } else {
            "- Penggunaan: Terapkan hierarki visual, susun atur responsif, tipografi, kontras, dan interaksi mudah capai pada semua paparan antara muka."
        }.to_string());
        lines.push(String::new());
    }

    if skills.quality {
        lines.push(if en {
            "### 4. Output-Quality Skills (`tdd` & `verification`)"
        } else {
            "### 4. Kemahiran Kualiti Output (`tdd` & `verification`)"
        }.to_string());
        lines.push(if en {
            "- **`tdd`**: Follow red -> green -> refactor at public seams (HTTP routes, DB boundaries, UI flows); never write implementation-coupled or tautological tests."
        } else {
            "- **`tdd`**: Ikuti kitaran merah -> hijau -> refaktor pada sempadan awam (laluan HTTP, pangkalan data, aliran UI)."
        }.to_string());
        lines.push(if en {
            "- **`verification`**: Run type checks, unit tests, and E2E tests after your final edit and report exact observed results."
        } else {
            "- **`verification`**: Jalankan semakan jenis, ujian unit, dan ujian E2E selepas suntingan akhir dan laporkan keputusan sebenar."
        }.to_string());
        lines.push(String::new());
    }

    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::header::{COOKIE, SET_COOKIE};
    use axum::http::{Request, StatusCode};
    use tower::ServiceExt;

    async fn setup_test_app() -> (sqlx::SqlitePool, axum::Router) {
        let dir = std::env::temp_dir().join(format!("krafprd-handoff-{}", db::new_id()));
        let pool = db::init_pool(&dir).await.unwrap();
        let state = AppState::new(pool.clone(), crate::config::Config::from_env());
        let app = axum::Router::new()
            .nest(
                "/api",
                crate::routes::auth::router().merge(crate::routes::plan::router()),
            )
            .with_state(state);
        (pool, app)
    }

    async fn register_and_cookie(app: &axum::Router, email: &str) -> (String, String) {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/auth/register")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({ "email": email, "password": "password123" })
                            .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);
        let cookie = res
            .headers()
            .get(SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let parsed: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let user_id = parsed["user"]["id"].as_str().unwrap().to_string();
        (user_id, cookie)
    }

    #[tokio::test]
    async fn free_tier_gets_labelled_preview_and_subscriber_gets_full_handoff_with_skills() {
        let (pool, app) = setup_test_app().await;
        let (user_id, cookie) = register_and_cookie(&app, "handoff-sub@example.com").await;

        let mut plan = db::create_plan(&pool, "SaaS invoicing web app", "en", Some(&user_id), None)
            .await
            .unwrap();
        plan.tech_stack.frontend = "nextjs".into();
        plan.tech_stack.backend = "rust".into();
        db::update_plan(
            &pool,
            &plan.id,
            db::PlanPatch {
                tech_stack: Some(plan.tech_stack.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        // Free Tier receives labelled preview without full skill auto-install.
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/plan/{}/agent-handoff", plan.id))
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let preview = String::from_utf8(
            to_bytes(res.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(preview.contains("Preview"));
        assert!(preview.contains("RM 12/month"));
        assert!(!preview.contains("https://github.com/cloudflare/security-audit-skill.git"));

        // Upgrade user to active Subscription.
        db::update_user_subscription(
            &pool,
            &user_id,
            Some("cus_test"),
            "active",
            Some("2027-01-01T00:00:00Z"),
        )
        .await
        .unwrap();

        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/plan/{}/agent-handoff", plan.id))
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let full = String::from_utf8(
            to_bytes(res.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(full.contains("https://github.com/cloudflare/security-audit-skill.git"));
        assert!(full.contains("https://github.com/microsoft/playwright.git"));
        assert!(full.contains("https://github.com/pbakaus/impeccable.git"));
        assert!(full.contains("resolve-library-id"));
        assert!(full.contains("tdd"));
        assert!(full.contains("verification"));
    }

    #[tokio::test]
    async fn agent_handoff_respects_skill_query_toggles_and_non_web_defaults() {
        let (pool, app) = setup_test_app().await;
        let (user_id, cookie) = register_and_cookie(&app, "handoff-cli@example.com").await;
        sqlx::query("UPDATE users SET tier_override = 'free_premium' WHERE id = ?")
            .bind(&user_id)
            .execute(&pool)
            .await
            .unwrap();

        let mut plan = db::create_plan(&pool, "Rust CLI log analyzer", "en", Some(&user_id), None)
            .await
            .unwrap();
        plan.tech_stack.frontend = "cli".into();
        plan.tech_stack.backend = "rust".into();
        db::update_plan(
            &pool,
            &plan.id,
            db::PlanPatch {
                tech_stack: Some(plan.tech_stack.clone()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        // Non-web stack defaults Playwright & Impeccable OFF, Security & Context7 & Quality ON.
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/plan/{}/agent-handoff", plan.id))
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = String::from_utf8(
            to_bytes(res.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(body.contains("https://github.com/cloudflare/security-audit-skill.git"));
        assert!(body.contains("resolve-library-id"));
        assert!(body.contains("tdd"));
        assert!(!body.contains("https://github.com/microsoft/playwright.git"));
        assert!(!body.contains("https://github.com/pbakaus/impeccable.git"));

        // Explicit query toggles override defaults.
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!(
                        "/api/plan/{}/agent-handoff?context7=0&security=0&playwright=1&impeccable=1&quality=0",
                        plan.id
                    ))
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let toggled = String::from_utf8(
            to_bytes(res.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(!toggled.contains("resolve-library-id"));
        assert!(!toggled.contains("https://github.com/cloudflare/security-audit-skill.git"));
        assert!(toggled.contains("https://github.com/microsoft/playwright.git"));
        assert!(toggled.contains("https://github.com/pbakaus/impeccable.git"));
        assert!(!toggled.contains("Output-Quality Skills"));
    }

    // The curl command the tasks panel hands to a coding agent carries no
    // session cookie: the token alone must fetch the full handoff and drive
    // the board-sync status updates.
    #[tokio::test]
    async fn anonymous_agent_with_handoff_token_fetches_full_and_syncs_status() {
        let (pool, app) = setup_test_app().await;
        let (user_id, cookie) = register_and_cookie(&app, "handoff-agent@example.com").await;
        let plan = db::create_plan_for_user(
            &pool,
            "Web dashboard",
            "en",
            None,
            None,
            Some(&user_id),
        )
        .await
        .unwrap();
        db::replace_tasks(
            &pool,
            &plan.id,
            &[db::NewTask {
                id: None,
                feature_id: None,
                title: "Ship it".into(),
                description: None,
                status: None,
            }],
        )
        .await
        .unwrap();
        let token = db::ensure_access_token(&pool, &plan.id, "handoff").await.unwrap();
        let task_id = db::list_tasks(&pool, &plan.id).await.unwrap()[0].id.clone();

        // Anonymous fetch without a token is still rejected.
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/plan/{}/agent-handoff", plan.id))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

        // Anonymous fetch with the token gets the full handoff.
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!(
                        "/api/plan/{}/agent-handoff?context7=1&token={token}",
                        plan.id
                    ))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let full = String::from_utf8(
            to_bytes(res.into_body(), usize::MAX).await.unwrap().to_vec(),
        )
        .unwrap();
        assert!(full.contains("Agent Execution Handoff"));
        assert!(full.contains("Implementation Tasks"));
        assert!(!full.contains("Preview"));
        // Sync curls carry the token so the agent can actually run them.
        assert!(full.contains(&format!("/status?token={token}")));

        // Anonymous status update with the token syncs the board.
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/plan/tasks/{task_id}/status?token={token}"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"status":"done"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            db::get_task(&pool, &task_id).await.unwrap().unwrap().status,
            "done"
        );

        // Anonymous status update without a token is still rejected.
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri(format!("/api/plan/tasks/{task_id}/status"))
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"status":"todo"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
        // The cookie session still works as before.
        let res = app
            .oneshot(
                Request::builder()
                    .method("GET")
                    .uri(format!("/api/plan/{}/agent-handoff", plan.id))
                    .header(COOKIE, &cookie)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }
}
