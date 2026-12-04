//! Typed client for the KrafPRD API (browser side).
#![allow(dead_code)]

use gloo_net::http::Request;
use serde::de::DeserializeOwned;
use serde_json::Value;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use crate::i18n::{fill, strings};
use crate::types::*;
use crate::utils::{storage_get, Lang};

const API: &str = "/api";

fn current_lang() -> Lang {
    Lang::from_str(&storage_get("krafprd_lang").unwrap_or_else(|| "ms".into()))
}

/// Where paid artefacts stand for a plan. `handoffToken` is set once the
/// handoff (or the both bundle) has been purchased.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entitlements {
    #[serde(default)]
    pub features: std::collections::HashMap<String, bool>,
    #[serde(default)]
    pub handoff_token: Option<String>,
    #[serde(default)]
    pub payments_enabled: bool,
    /// The buyer's opaque recovery link. Keep it: it is the only way back
    /// without an account.
    #[serde(default)]
    pub claim_url: Option<String>,
}

impl Entitlements {
    fn owns(&self, feature: &str) -> bool {
        self.features.get(feature).copied().unwrap_or(false)
    }

    pub fn has_handoff(&self) -> bool {
        self.owns("handoff") || self.owns("both")
    }
}

pub async fn get_entitlements(plan_id: &str) -> Result<Entitlements, String> {
    get(&format!("/plan/{plan_id}/entitlements")).await
}

pub async fn fetch_agent_handoff(plan_id: &str, query: &str) -> Result<String, String> {
    let url = if query.is_empty() {
        format!("{API}/plan/{plan_id}/agent-handoff")
    } else {
        format!("{API}/plan/{plan_id}/agent-handoff?{query}")
    };
    let response = Request::get(&url)
        .send()
        .await
        .map_err(|err| err.to_string())?;
    let text = response.text().await.map_err(|err| err.to_string())?;
    if !response.ok() {
        return Err(text);
    }
    Ok(text)
}

pub async fn purchase_handoff(plan_id: &str) -> Result<String, String> {
    let value: Value = post(
        &format!("/plan/{plan_id}/purchase-link"),
        &serde_json::json!({ "feature": "handoff" }),
    )
    .await?;
    value
        .get("url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| strings(current_lang()).err_no_checkout_url.to_string())
}

pub const QUOTA_EXCEEDED_PREFIX: &str = "[QUOTA_EXCEEDED] ";

pub fn is_quota_exceeded_error(message: &str) -> bool {
    message.starts_with(QUOTA_EXCEEDED_PREFIX)
}

pub fn strip_quota_prefix(message: &str) -> &str {
    message.strip_prefix(QUOTA_EXCEEDED_PREFIX).unwrap_or(message)
}

pub async fn get_dashboard() -> Result<DashboardData, String> {
    get("/dashboard").await
}

pub async fn get_admin_analytics() -> Result<AdminAnalytics, String> {
    get("/admin/analytics").await
}

pub async fn list_admin_users(query: &str) -> Result<Vec<AdminUserSummary>, String> {
    let q = query.trim();
    let path = if q.is_empty() {
        "/admin/users".to_string()
    } else {
        format!(
            "/admin/users?q={}",
            js_sys::encode_uri_component(q)
                .as_string()
                .unwrap_or_default()
        )
    };
    let res: AdminUsersResponse = get(&path).await?;
    Ok(res.users)
}

pub async fn update_admin_user_tier(
    user_id: &str,
    tier: &str,
) -> Result<AdminUserSummary, String> {
    let res: AdminUpdateUserResponse = patch(
        &format!("/admin/users/{user_id}/tier"),
        &serde_json::json!({ "tier": tier }),
    )
    .await?;
    Ok(res.user)
}

pub async fn update_admin_user_role(
    user_id: &str,
    role: &str,
) -> Result<AdminUserSummary, String> {
    let res: AdminUpdateUserResponse = patch(
        &format!("/admin/users/{user_id}/role"),
        &serde_json::json!({ "role": role }),
    )
    .await?;
    Ok(res.user)
}

pub async fn update_admin_user_subscription(
    user_id: &str,
    subscription_status: &str,
    current_period_end: Option<&str>,
    extend_days: Option<i64>,
) -> Result<AdminUserSummary, String> {
    let mut payload = serde_json::json!({
        "subscriptionStatus": subscription_status,
    });
    if let Some(date) = current_period_end {
        payload["currentPeriodEnd"] = serde_json::json!(date);
    }
    if let Some(days) = extend_days {
        payload["extendDays"] = serde_json::json!(days);
    }
    let res: AdminUpdateUserResponse = patch(
        &format!("/admin/users/{user_id}/subscription"),
        &payload,
    )
    .await?;
    Ok(res.user)
}

pub async fn get_admin_settings() -> Result<AdminSettingsResponse, String> {
    get("/admin/settings").await
}

pub async fn update_admin_settings(
    limit: i64,
    manual_payment: Option<&ManualPaymentConfig>,
) -> Result<AdminSettingsResponse, String> {
    let body = match manual_payment {
        Some(mp) => serde_json::json!({ "freePrdLimit": limit, "manualPayment": mp }),
        None => serde_json::json!({ "freePrdLimit": limit }),
    };
    put("/admin/settings", &body).await
}

pub async fn submit_manual_payment(reference: &str) -> Result<ManualPaymentRequest, String> {
    let res: ManualPaymentActionResponse = post(
        "/billing/manual-request",
        &serde_json::json!({ "reference": reference }),
    )
    .await?;
    Ok(res.payment)
}

pub async fn list_admin_payments() -> Result<Vec<ManualPaymentRequest>, String> {
    let res: AdminPaymentsResponse = get("/admin/payments").await?;
    Ok(res.payments)
}

pub async fn approve_admin_payment(id: &str) -> Result<ManualPaymentRequest, String> {
    let res: ManualPaymentActionResponse =
        post(&format!("/admin/payments/{id}/approve"), &serde_json::json!({})).await?;
    Ok(res.payment)
}

pub async fn reject_admin_payment(id: &str) -> Result<ManualPaymentRequest, String> {
    let res: ManualPaymentActionResponse =
        post(&format!("/admin/payments/{id}/reject"), &serde_json::json!({})).await?;
    Ok(res.payment)
}

pub async fn create_subscription_checkout() -> Result<String, String> {
    let value: Value = post("/billing/subscribe", &serde_json::json!({})).await?;
    value
        .get("url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| strings(current_lang()).err_no_checkout_url.to_string())
}

pub async fn create_portal_session() -> Result<String, String> {
    let value: Value = post("/billing/portal", &serde_json::json!({})).await?;
    value
        .get("url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| strings(current_lang()).err_no_checkout_url.to_string())
}

fn parse_error_text(status: u16, body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        if let Some(message) = value.get("error").and_then(Value::as_str) {
            let is_quota = status == 402
                || value.get("code").and_then(Value::as_str) == Some("QUOTA_EXCEEDED");
            if is_quota {
                return format!("{QUOTA_EXCEEDED_PREFIX}{message}");
            }
            return message.to_string();
        }
    }
    if body.trim().is_empty() {
        format!("HTTP {status}")
    } else {
        body.to_string()
    }
}

async fn parse_error(response: gloo_net::http::Response) -> String {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    parse_error_text(status, &body)
}

async fn decode<T: DeserializeOwned>(response: gloo_net::http::Response) -> Result<T, String> {
    if !response.ok() {
        return Err(parse_error(response).await);
    }
    response.json::<T>().await.map_err(|e| e.to_string())
}

pub async fn get<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let response = Request::get(&format!("{API}{path}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    decode(response).await
}

pub async fn post<T: DeserializeOwned>(path: &str, body: &Value) -> Result<T, String> {
    let response = Request::post(&format!("{API}{path}"))
        .json(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    decode(response).await
}

pub async fn put<T: DeserializeOwned>(path: &str, body: &Value) -> Result<T, String> {
    let response = Request::put(&format!("{API}{path}"))
        .json(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    decode(response).await
}

pub async fn patch<T: DeserializeOwned>(path: &str, body: &Value) -> Result<T, String> {
    let response = Request::patch(&format!("{API}{path}"))
        .json(body)
        .map_err(|e| e.to_string())?
        .send()
        .await
        .map_err(|e| e.to_string())?;
    decode(response).await
}

pub async fn delete<T: DeserializeOwned>(path: &str) -> Result<T, String> {
    let response = Request::delete(&format!("{API}{path}"))
        .send()
        .await
        .map_err(|e| e.to_string())?;
    decode(response).await
}

/* --------------------------------- plans --------------------------------- */

pub async fn list_providers() -> Result<ProvidersResponse, String> {
    get("/llm/providers").await
}

pub async fn auth_me() -> Result<AuthMeResponse, String> {
    get("/auth/me").await
}

pub async fn auth_register(email: &str, password: &str) -> Result<AuthResponse, String> {
    post("/auth/register", &serde_json::json!({ "email": email, "password": password })).await
}

pub async fn auth_login(email: &str, password: &str) -> Result<AuthResponse, String> {
    post("/auth/login", &serde_json::json!({ "email": email, "password": password })).await
}

pub async fn auth_forgot_password(email: &str) -> Result<ForgotPasswordResponse, String> {
    post("/auth/forgot-password", &serde_json::json!({ "email": email })).await
}

pub async fn auth_reset_password(token: &str, new_password: &str) -> Result<(), String> {
    let _: Value = post(
        "/auth/reset-password",
        &serde_json::json!({ "token": token, "new_password": new_password }),
    )
    .await?;
    Ok(())
}

pub async fn auth_logout() -> Result<(), String> {
    let _: Value = post("/auth/logout", &serde_json::json!({})).await?;
    Ok(())
}

pub async fn sync_active_model(meta: &ActiveModelMeta) -> Result<(), String> {
    let body = serde_json::to_value(meta).map_err(|e| e.to_string())?;
    let _: Value = post("/llm/active", &body).await?;
    Ok(())
}

pub async fn test_llm(byom: &ByomConfig) -> Result<TestConnectionResult, String> {
    let body = serde_json::json!({ "byom": byom });
    post("/llm/test", &body).await
}

pub async fn create_plan(
    idea: &str,
    language: &str,
    template_slug: Option<&str>,
    byom: &ByomConfig,
) -> Result<String, String> {
    let mut body = serde_json::json!({
        "idea": idea,
        "language": language,
        "byom": byom,
    });
    if let Some(slug) = template_slug {
        body["templateSlug"] = Value::String(slug.to_string());
    }
    let result: Value = post("/plan/create", &body).await?;
    result
        .get("planId")
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "Missing planId".to_string())
}

pub async fn list_plans() -> Result<Vec<PlanSummary>, String> {
    let result: Value = get("/plan/list").await?;
    serde_json::from_value(result.get("plans").cloned().unwrap_or(Value::Array(vec![])))
        .map_err(|e| e.to_string())
}

pub async fn get_plan(plan_id: &str) -> Result<PlanPayload, String> {
    get(&format!("/plan/{plan_id}")).await
}

pub async fn delete_plan(plan_id: &str) -> Result<(), String> {
    let _: Value = delete(&format!("/plan/{plan_id}")).await?;
    Ok(())
}

pub async fn update_plan(plan_id: &str, patch_body: &Value) -> Result<Plan, String> {
    patch(&format!("/plan/{plan_id}"), patch_body).await
}

pub async fn generate_questions(plan_id: &str, byom: &ByomConfig) -> Result<Vec<Question>, String> {
    let (questions, _) = generate_questions_with_mode(plan_id, byom, false).await?;
    Ok(questions)
}

pub async fn generate_questions_with_mode(
    plan_id: &str,
    byom: &ByomConfig,
    follow_up: bool,
) -> Result<(Vec<Question>, Option<RagMeta>), String> {
    let body = serde_json::json!({
        "planId": plan_id,
        "byom": byom,
        "followUp": follow_up,
    });
    let result: Value = post("/plan/questions", &body).await?;
    let questions: Vec<Question> =
        serde_json::from_value(result.get("questions").cloned().unwrap_or(Value::Array(vec![])))
            .map_err(|e| e.to_string())?;
    let rag_meta: Option<RagMeta> = result
        .get("ragMeta")
        .cloned()
        .and_then(|v| serde_json::from_value(v).ok());
    Ok((questions, rag_meta))
}

pub async fn get_plan_rag(plan_id: &str) -> Result<RagMeta, String> {
    get(&format!("/plan/{plan_id}/rag")).await
}

pub async fn refresh_plan_web_rag(plan_id: &str) -> Result<RagMeta, String> {
    post(&format!("/plan/{plan_id}/web-rag"), &serde_json::json!({})).await
}

pub async fn recommend_tech(
    plan_id: &str,
    byom: &ByomConfig,
) -> Result<TechRecommendation, String> {
    let body = serde_json::json!({ "planId": plan_id, "byom": byom });
    post("/plan/tech/recommend", &body).await
}

pub async fn save_roadmap(
    plan_id: &str,
    roadmap: &Roadmap,
) -> Result<(Roadmap, String, Vec<GeneratedFeature>, Vec<GeneratedTask>), String> {
    let body = serde_json::to_value(roadmap).map_err(|e| e.to_string())?;
    let result: Value = put(&format!("/plan/{plan_id}/roadmap"), &body).await?;
    let roadmap: Roadmap =
        serde_json::from_value(result.get("roadmap").cloned().unwrap_or(Value::Null))
            .unwrap_or_default();
    let title = result
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let features = serde_json::from_value(
        result
            .get("features")
            .cloned()
            .unwrap_or(Value::Array(vec![])),
    )
    .unwrap_or_default();
    let tasks =
        serde_json::from_value(result.get("tasks").cloned().unwrap_or(Value::Array(vec![])))
            .unwrap_or_default();
    Ok((roadmap, title, features, tasks))
}

pub async fn start_roadmap(plan_id: &str, byom: &ByomConfig) -> Result<Roadmap, String> {
    let body = serde_json::json!({ "planId": plan_id, "byom": byom });
    let result: Value = post("/plan/roadmap/generate", &body).await?;
    if result.get("status").and_then(Value::as_str) == Some("error") {
        return Err(result
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Failed to generate feature map")
            .to_string());
    }
    Ok(Roadmap {
        title: result
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        features: serde_json::from_value(
            result
                .get("features")
                .cloned()
                .unwrap_or(Value::Array(vec![])),
        )
        .unwrap_or_default(),
        sub_features: serde_json::from_value(
            result
                .get("subFeatures")
                .cloned()
                .unwrap_or(Value::Array(vec![])),
        )
        .unwrap_or_default(),
    })
}

pub async fn roadmap_status(plan_id: &str) -> Result<Roadmap, String> {
    let result: Value = get(&format!("/plan/roadmap/status?planId={plan_id}")).await?;
    Ok(Roadmap {
        title: result
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        features: serde_json::from_value(
            result
                .get("features")
                .cloned()
                .unwrap_or(Value::Array(vec![])),
        )
        .unwrap_or_default(),
        sub_features: serde_json::from_value(
            result
                .get("subFeatures")
                .cloned()
                .unwrap_or(Value::Array(vec![])),
        )
        .unwrap_or_default(),
    })
}

pub async fn save_document(plan_id: &str, content: &str) -> Result<Vec<DocumentVersion>, String> {
    let body = serde_json::json!({ "planId": plan_id, "content": content });
    let result: Value = post("/plan/save-document", &body).await?;
    serde_json::from_value(
        result
            .get("documents")
            .cloned()
            .unwrap_or(Value::Array(vec![])),
    )
    .map_err(|e| e.to_string())
}

pub async fn upload_attachment(
    plan_id: &str,
    file_name: &str,
    mime: &str,
    text: &str,
) -> Result<Attachment, String> {
    let body = serde_json::json!({ "fileName": file_name, "mimeType": mime, "text": text });
    let result: Value = post(&format!("/plan/{plan_id}/attachments"), &body).await?;
    serde_json::from_value(result.get("attachment").cloned().unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

pub async fn remove_attachment(plan_id: &str, attachment_id: &str) -> Result<(), String> {
    let _: Value = delete(&format!("/plan/{plan_id}/attachments/{attachment_id}")).await?;
    Ok(())
}

pub async fn list_features(plan_id: &str) -> Result<Vec<GeneratedFeature>, String> {
    let result: Value = get(&format!("/plan/features/list?planId={plan_id}")).await?;
    serde_json::from_value(
        result
            .get("features")
            .cloned()
            .unwrap_or(Value::Array(vec![])),
    )
    .map_err(|e| e.to_string())
}

pub async fn list_tasks(plan_id: &str) -> Result<Vec<GeneratedTask>, String> {
    let result: Value = get(&format!("/plan/tasks/list?planId={plan_id}")).await?;
    serde_json::from_value(result.get("tasks").cloned().unwrap_or(Value::Array(vec![])))
        .map_err(|e| e.to_string())
}

pub async fn start_generation(plan_id: &str, byom: &ByomConfig) -> Result<(), String> {
    let body = serde_json::json!({ "planId": plan_id, "byom": byom });
    let _: Value = post("/plan/generation/start", &body).await?;
    Ok(())
}

pub async fn generation_status(plan_id: &str) -> Result<GenerateJob, String> {
    get(&format!("/plan/generation/status?planId={plan_id}")).await
}

pub async fn update_task_status(task_id: &str, status: &str) -> Result<GeneratedTask, String> {
    let body = serde_json::json!({ "status": status });
    let result: Value = patch(&format!("/plan/tasks/{task_id}/status"), &body).await?;
    serde_json::from_value(result.get("task").cloned().unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

pub async fn bulk_task_status(
    plan_id: &str,
    ids: &[String],
    status: &str,
) -> Result<Vec<GeneratedTask>, String> {
    let body = serde_json::json!({ "planId": plan_id, "ids": ids, "status": status });
    let result: Value = patch("/plan/tasks/bulk-status", &body).await?;
    serde_json::from_value(result.get("tasks").cloned().unwrap_or(Value::Array(vec![])))
        .map_err(|e| e.to_string())
}

/* ------------------------------- streaming ------------------------------- */

pub struct StreamHandle {
    reader: web_sys::ReadableStreamDefaultReader,
    decoder: web_sys::TextDecoder,
    done: bool,
}

impl StreamHandle {
    /// Reads the next decoded chunk, or `None` at end of stream.
    pub async fn next_chunk(&mut self) -> Result<Option<String>, String> {
        if self.done {
            return Ok(None);
        }
        let reader = self.reader.clone();
        let promise = reader.read();
        let result = JsFuture::from(promise)
            .await
            .map_err(|e| fill(strings(current_lang()).err_stream_read, &[("err", &format!("{e:?}"))]))?;
        let finished = js_sys::Reflect::get(&result, &JsValue::from_str("done"))
            .ok()
            .and_then(|value| value.as_bool())
            .unwrap_or(true);
        if finished {
            self.done = true;
            let tail = self
                .decoder
                .decode()
                .map_err(|e| fill(strings(current_lang()).err_stream_decode, &[("err", &format!("{e:?}"))]))?;
            if tail.is_empty() {
                return Ok(None);
            }
            return Ok(Some(tail));
        }
        let value = js_sys::Reflect::get(&result, &JsValue::from_str("value"))
            .map_err(|e| fill(strings(current_lang()).err_stream_value, &[("err", &format!("{e:?}"))]))?;
        let bytes = js_sys::Uint8Array::new(&value);
        let mut buffer = vec![0u8; bytes.length() as usize];
        bytes.copy_to(&mut buffer);
        Ok(Some(self.decode(&buffer)?))
    }

    fn decode(&self, buffer: &[u8]) -> Result<String, String> {
        let options = web_sys::TextDecodeOptions::new();
        options.set_stream(true);
        self.decoder
            .decode_with_u8_array_and_options(buffer, &options)
            .map_err(|e| fill(strings(current_lang()).err_stream_decode, &[("err", &format!("{e:?}"))]))
    }
}

async fn fetch_stream(url: &str, body: &Value) -> Result<StreamHandle, String> {
    let window = web_sys::window().ok_or_else(|| strings(current_lang()).err_no_window.to_string())?;
    let headers = web_sys::Headers::new().map_err(|e| format!("{e:?}"))?;
    headers
        .set("Content-Type", "application/json")
        .map_err(|e| format!("{e:?}"))?;

    let init = web_sys::RequestInit::new();
    init.set_method("POST");
    init.set_headers(&headers);
    init.set_body(&JsValue::from_str(&body.to_string()));

    let request =
        web_sys::Request::new_with_str_and_init(url, &init).map_err(|e| format!("{e:?}"))?;
    let response = JsFuture::from(window.fetch_with_request(&request))
        .await
        .map_err(|e| format!("{e:?}"))?;
    let response: web_sys::Response = response
        .dyn_into()
        .map_err(|_| strings(current_lang()).err_invalid_response.to_string())?;

    let status = response.status();
    let content_type = response
        .headers()
        .get("content-type")
        .ok()
        .flatten()
        .unwrap_or_default();

    if status >= 400 || content_type.contains("application/json") {
        let promise = response.text().map_err(|e| format!("{e:?}"))?;
        let text = JsFuture::from(promise)
            .await
            .ok()
            .and_then(|value| value.as_string())
            .unwrap_or_default();
        return Err(parse_error_text(status, &text));
    }

    let body = response
        .body()
        .ok_or_else(|| strings(current_lang()).err_empty_body.to_string())?;
    let reader = body
        .get_reader()
        .dyn_into::<web_sys::ReadableStreamDefaultReader>()
        .map_err(|_| strings(current_lang()).err_cannot_read_stream.to_string())?;
    let decoder = web_sys::TextDecoder::new().map_err(|e| format!("{e:?}"))?;

    Ok(StreamHandle {
        reader,
        decoder,
        done: false,
    })
}

fn floor_char_boundary(s: &str, max_byte: usize) -> usize {
    let mut idx = max_byte.min(s.len());
    while idx > 0 && !s.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

async fn read_prd_stream(
    url: &str,
    body: &Value,
    interrupted_msg: &str,
    mut on_delta: impl FnMut(&str),
) -> Result<String, String> {
    const ERROR_MARKER: &str = "\n\n__KRAFPRD_ERROR__:";
    const KEEPALIVE_MARKER: &str = "<!-- krafprd:keepalive -->\n";
    let hold_back = ERROR_MARKER.len().max(KEEPALIVE_MARKER.len());
    let mut handle = fetch_stream(url, body).await?;

    let mut out = String::new();
    let mut pending = String::new();

    loop {
        match handle.next_chunk().await {
            Ok(Some(chunk)) => {
                pending.push_str(&chunk);
                if pending.contains(KEEPALIVE_MARKER) {
                    pending = pending.replace(KEEPALIVE_MARKER, "");
                    // Signal activity to reset client watchdog without mutating PRD text.
                    on_delta("");
                }
                if let Some(index) = pending.find(ERROR_MARKER) {
                    let safe = pending[..index].to_string();
                    if !safe.is_empty() {
                        out.push_str(&safe);
                        on_delta(&safe);
                    }
                    let mut err_tail = pending[index + ERROR_MARKER.len()..].to_string();
                    while let Ok(Some(rest)) = handle.next_chunk().await {
                        err_tail.push_str(&rest);
                    }
                    let message = err_tail.replace(KEEPALIVE_MARKER, "").trim().to_string();
                    return Err(if message.is_empty() {
                        interrupted_msg.into()
                    } else {
                        message
                    });
                }
                if pending.len() > hold_back {
                    let split = floor_char_boundary(&pending, pending.len() - hold_back);
                    if split > 0 {
                        let safe = pending[..split].to_string();
                        pending = pending[split..].to_string();
                        out.push_str(&safe);
                        on_delta(&safe);
                    }
                }
            }
            Ok(None) => break,
            Err(err) => {
                let cleaned = pending.replace(KEEPALIVE_MARKER, "");
                if !cleaned.is_empty() {
                    out.push_str(&cleaned);
                    on_delta(&cleaned);
                }
                return Err(err.to_string());
            }
        }
    }

    if pending.contains(KEEPALIVE_MARKER) {
        pending = pending.replace(KEEPALIVE_MARKER, "");
    }

    if let Some(index) = pending.find(ERROR_MARKER) {
        let safe = pending[..index].to_string();
        if !safe.is_empty() {
            out.push_str(&safe);
            on_delta(&safe);
        }
        let message = pending[index + ERROR_MARKER.len()..].trim().to_string();
        return Err(if message.is_empty() {
            interrupted_msg.into()
        } else {
            message
        });
    }

    if !pending.is_empty() {
        out.push_str(&pending);
        on_delta(&pending);
    }

    Ok(out)
}

/// Streams the PRD as plain text, calling `on_delta` for every chunk.
pub async fn generate_prd(
    plan_id: &str,
    byom: &ByomConfig,
    on_delta: impl FnMut(&str),
) -> Result<String, String> {
    let body = serde_json::json!({ "planId": plan_id, "byom": byom });
    let full = read_prd_stream(
        &format!("{API}/plan/generate"),
        &body,
        strings(current_lang()).err_prd_stream_interrupted,
        on_delta,
    )
    .await?;

    if full.trim().is_empty() {
        return Err(strings(current_lang()).err_prd_empty.to_string());
    }
    Ok(full)
}

/// Continues an already-started PRD that stopped early, streaming only the appended tail.
pub async fn continue_prd(
    plan_id: &str,
    existing: &str,
    byom: &ByomConfig,
    on_delta: impl FnMut(&str),
) -> Result<String, String> {
    let body = serde_json::json!({
        "planId": plan_id,
        "content": existing,
        "byom": byom,
    });
    let appended = read_prd_stream(
        &format!("{API}/plan/prd/continue"),
        &body,
        strings(current_lang()).err_prd_continue_interrupted,
        on_delta,
    )
    .await?;

    Ok(format!("{existing}{appended}"))
}

#[derive(Debug, Clone)]
pub enum ChatStreamEvent {
    Text(String),
    Finish(String),
    Error(String),
}

/// Sends a revision turn and streams the updated PRD over SSE.
pub async fn send_chat(
    plan_id: &str,
    messages: &[ChatMessage],
    byom: &ByomConfig,
    mut on_event: impl FnMut(ChatStreamEvent),
) -> Result<(), String> {
    let payload: Vec<Value> = messages
        .iter()
        .map(|message| serde_json::json!({ "role": message.role, "content": message.text() }))
        .collect();
    let body = serde_json::json!({ "planId": plan_id, "byom": byom, "messages": payload });
    let mut handle = fetch_stream(&format!("{API}/plan/chat"), &body).await?;

    let mut buffer = String::new();
    let mut stream_error: Option<String> = None;
    let mut saw_finish = false;

    fn process_block(
        block: &str,
        on_event: &mut dyn FnMut(ChatStreamEvent),
        stream_error: &mut Option<String>,
        saw_finish: &mut bool,
    ) {
        let Some(line) = block.lines().find(|line| line.starts_with("data:")) else {
            return;
        };
        let payload = line[5..].trim();
        if payload.is_empty() || payload == "[DONE]" {
            return;
        }
        let Ok(data) = serde_json::from_str::<Value>(payload) else {
            return;
        };
        match data.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(text) = data.get("text").and_then(Value::as_str) {
                    on_event(ChatStreamEvent::Text(text.to_string()));
                }
            }
            Some("finish") => {
                *saw_finish = true;
                if let Some(prd) = data.get("prd").and_then(Value::as_str) {
                    on_event(ChatStreamEvent::Finish(prd.to_string()));
                }
            }
            Some("error") => {
                if let Some(error) = data.get("error").and_then(Value::as_str) {
                    *stream_error = Some(error.to_string());
                    on_event(ChatStreamEvent::Error(error.to_string()));
                }
            }
            _ => {}
        }
    }

    while let Some(chunk) = handle.next_chunk().await? {
        buffer.push_str(&chunk.replace("\r\n", "\n"));
        while let Some(index) = buffer.find("\n\n") {
            let block = buffer[..index].to_string();
            buffer = buffer[index + 2..].to_string();
            process_block(&block, &mut on_event, &mut stream_error, &mut saw_finish);
        }
    }
    if !buffer.trim().is_empty() {
        process_block(&buffer, &mut on_event, &mut stream_error, &mut saw_finish);
    }

    if let Some(error) = stream_error {
        return Err(error);
    }
    if !saw_finish {
        return Err(strings(current_lang()).err_chat_stream_closed.to_string());
    }
    Ok(())
}

/// Subscribes to the task-generation SSE stream. Returns the live `EventSource`.
pub fn subscribe_generation(
    plan_id: &str,
    on_job: impl Fn(GenerateJob) + 'static,
    on_tasks: impl Fn(Vec<GeneratedTask>) + 'static,
) -> Result<web_sys::EventSource, String> {
    use wasm_bindgen::JsCast;

    let source = web_sys::EventSource::new(&format!(
        "{API}/plan/generation/stream?planId={plan_id}"
    ))
    .map_err(|e| format!("{e:?}"))?;

    let on_job = std::rc::Rc::new(on_job);
    let on_job_event = on_job.clone();
    let job_callback = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
        move |event: web_sys::MessageEvent| {
            if let Some(data) = event.data().as_string() {
                if let Ok(job) = serde_json::from_str::<GenerateJob>(&data) {
                    on_job_event(job);
                }
            }
        },
    );
    source
        .add_event_listener_with_callback("job", job_callback.as_ref().unchecked_ref())
        .map_err(|e| format!("{e:?}"))?;
    job_callback.forget();

    let on_tasks = std::rc::Rc::new(on_tasks);
    let on_tasks_event = on_tasks.clone();
    let tasks_callback = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
        move |event: web_sys::MessageEvent| {
            if let Some(data) = event.data().as_string() {
                if let Ok(value) = serde_json::from_str::<Value>(&data) {
                    if let Some(tasks) = value.get("tasks") {
                        if let Ok(tasks) =
                            serde_json::from_value::<Vec<GeneratedTask>>(tasks.clone())
                        {
                            on_tasks_event(tasks);
                        }
                    }
                }
            }
        },
    );
    source
        .add_event_listener_with_callback("tasks", tasks_callback.as_ref().unchecked_ref())
        .map_err(|e| format!("{e:?}"))?;
    tasks_callback.forget();

    // If SSE drops transiently, query the current job status so the UI never hangs forever.
    let plan_id_err = plan_id.to_string();
    let on_job_err = on_job.clone();
    let on_tasks_err = on_tasks.clone();
    let err_callback = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
        let pid = plan_id_err.clone();
        let on_job = on_job_err.clone();
        let on_tasks = on_tasks_err.clone();
        leptos::task::spawn_local(async move {
            if let Ok(job) = generation_status(&pid).await {
                if job.status == "done" {
                    if let Ok(fresh) = list_tasks(&pid).await {
                        if !fresh.is_empty() {
                            on_tasks(fresh);
                        }
                    }
                    on_job(job);
                } else if job.status == "error" || job.status == "idle" {
                    on_job(job);
                }
            }
        });
    });
    source
        .add_event_listener_with_callback("error", err_callback.as_ref().unchecked_ref())
        .map_err(|e| format!("{e:?}"))?;
    err_callback.forget();

    Ok(source)
}
