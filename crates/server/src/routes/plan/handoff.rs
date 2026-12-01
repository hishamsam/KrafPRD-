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
use super::require_plan;

pub(super) async fn agent_handoff(
    State(state): State<AppState>,
    OptionalAuthUser(user): OptionalAuthUser,
    Path(plan_id): Path<String>,
    Query(query): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> AppResult<Response> {
    let plan = require_plan(&state, &plan_id).await?;
    let latest = db::latest_document(&state.pool, &plan.id).await?;
    let features = db::list_features(&state.pool, &plan.id).await?;
    let feature_map: HashMap<String, String> =
        features.into_iter().map(|f| (f.id, f.name)).collect();
    let tasks = db::list_tasks(&state.pool, &plan.id).await?;
    let include_context7 = query.get("context7").map(|v| v != "0").unwrap_or(true);

    // Paid access: active subscription / free_premium, valid token, or recorded entitlement.
    let paid = user.as_ref().is_some_and(|u| u.is_premium())
        || match query.get("token").map(String::as_str).filter(|t| !t.is_empty()) {
            Some(token) => matches!(
                db::resolve_access_token(&state.pool, token, "handoff").await?,
                Some(owner) if owner == plan.id
            ),
            None => db::has_entitlement(&state.pool, &plan.id, "handoff").await?
                || db::has_entitlement(&state.pool, &plan.id, "both").await?,
        };
    let en = plan.language == "en";
    if !paid {
        return Ok((
            [(header::CONTENT_TYPE, "text/markdown; charset=utf-8")],
            handoff_preview(&plan, &tasks, en),
        )
            .into_response());
    }
    let _ = include_context7;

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
        ("deployment", &plan.tech_stack.deployment),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty() && *v != "ai-pilih")
    .map(|(k, v)| format!("- {k}: {v}"))
    .collect();

    let title = plan.title.clone().unwrap_or_else(|| "Project".into());
    let blueprint = build_roadmap_mermaid(&title, &plan.roadmap);

    let context7_lines: Vec<String> = if include_context7 {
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
    lines.push("## Implementation Tasks".to_string());
    lines.push("REQUIRED — Live Web Board Sync: As you work through each task below, run the `in_progress` curl before starting and the `done` curl immediately after verification so the KrafPRD web page updates automatically.".to_string());
    lines.push(String::new());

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
            "\n   - Start (in_progress): `curl -s -X PATCH {origin}/api/plan/tasks/{}/status -H \"Content-Type: application/json\" -d '{{\"status\":\"in_progress\"}}'`",
            task.id
        ));
        block.push_str(&format!(
            "\n   - Complete (done): `curl -s -X PATCH {origin}/api/plan/tasks/{}/status -H \"Content-Type: application/json\" -d '{{\"status\":\"done\"}}'`",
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
            "**This is the free preview.** The agent-ready prompt, Context7 setup, PRD reference and full task details unlock with a one-time purchase."
        } else {
            "**Ini pratonton percuma.** Prompt sedia ejen, persediaan Context7, rujukan PRD dan butiran penuh tugas dibuka dengan pembelian sekali sahaja."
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
            "## Unlock the Full Handoff\nOne-time purchase. No subscription, no account. Your model keys stay yours."
        } else {
            "## Buka Handoff Penuh\nBayar sekali sahaja. Tiada langganan, tiada akaun. Kunci model anda kekal milik anda."
        }
        .to_string(),
    );
    lines.push(format!(
        "`POST /api/plan/{}/purchase-link` {{\"feature\":\"handoff\"}}",
        plan.id
    ));
    lines.join("\n")
}
