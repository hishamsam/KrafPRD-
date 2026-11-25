//! Typed client for the SpecKraf API (browser side).
#![allow(dead_code)]

use gloo_net::http::Request;
use serde::de::DeserializeOwned;
use serde_json::Value;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use crate::types::*;

const API: &str = "/api";

async fn parse_error(response: gloo_net::http::Response) -> String {
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    if let Ok(value) = serde_json::from_str::<Value>(&body) {
        if let Some(message) = value.get("error").and_then(Value::as_str) {
            return message.to_string();
        }
    }
    if body.trim().is_empty() {
        format!("HTTP {status}")
    } else {
        body
    }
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
    let body = serde_json::json!({ "planId": plan_id, "byom": byom });
    let result: Value = post("/plan/questions", &body).await?;
    serde_json::from_value(result.get("questions").cloned().unwrap_or(Value::Array(vec![])))
        .map_err(|e| e.to_string())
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
            .map_err(|e| format!("stream read failed: {e:?}"))?;
        let finished = js_sys::Reflect::get(&result, &JsValue::from_str("done"))
            .ok()
            .and_then(|value| value.as_bool())
            .unwrap_or(true);
        if finished {
            self.done = true;
            return Ok(None);
        }
        let value = js_sys::Reflect::get(&result, &JsValue::from_str("value"))
            .map_err(|e| format!("stream value failed: {e:?}"))?;
        let bytes = js_sys::Uint8Array::new(&value);
        let mut buffer = vec![0u8; bytes.length() as usize];
        bytes.copy_to(&mut buffer);
        Ok(Some(self.decode(&buffer)?))
    }

    fn decode(&self, buffer: &[u8]) -> Result<String, String> {
        self.decoder
            .decode_with_u8_array(buffer)
            .map_err(|e| format!("decode failed: {e:?}"))
    }
}

async fn fetch_stream(url: &str, body: &Value) -> Result<StreamHandle, String> {
    let window = web_sys::window().ok_or("no window")?;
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
    let response: web_sys::Response = response.dyn_into().map_err(|_| "invalid response")?;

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
        let message = serde_json::from_str::<Value>(&text)
            .ok()
            .and_then(|value| {
                value
                    .get("error")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| {
                if text.trim().is_empty() {
                    format!("HTTP {status}")
                } else {
                    text
                }
            });
        return Err(message);
    }

    let body = response.body().ok_or("empty response body")?;
    let reader = body
        .get_reader()
        .dyn_into::<web_sys::ReadableStreamDefaultReader>()
        .map_err(|_| "cannot read stream")?;
    let decoder = web_sys::TextDecoder::new().map_err(|e| format!("{e:?}"))?;

    Ok(StreamHandle {
        reader,
        decoder,
        done: false,
    })
}

/// Streams the PRD as plain text, calling `on_delta` for every chunk.
pub async fn generate_prd(
    plan_id: &str,
    byom: &ByomConfig,
    mut on_delta: impl FnMut(&str),
) -> Result<String, String> {
    const ERROR_MARKER: &str = "\n\n__SPECKRAF_ERROR__:";
    let body = serde_json::json!({ "planId": plan_id, "byom": byom });
    let mut handle = fetch_stream(&format!("{API}/plan/generate"), &body).await?;

    let mut full = String::new();
    let mut pending = String::new();

    while let Some(chunk) = handle.next_chunk().await? {
        pending.push_str(&chunk);
        if let Some(index) = pending.find(ERROR_MARKER) {
            let safe = pending[..index].to_string();
            if !safe.is_empty() {
                full.push_str(&safe);
                on_delta(&safe);
            }
            let message = pending[index + ERROR_MARKER.len()..].trim().to_string();
            return Err(if message.is_empty() {
                "PRD stream interrupted".into()
            } else {
                message
            });
        }
        if pending.len() > ERROR_MARKER.len() {
            let split = pending.len() - ERROR_MARKER.len();
            let safe = pending[..split].to_string();
            pending = pending[split..].to_string();
            if !safe.is_empty() {
                full.push_str(&safe);
                on_delta(&safe);
            }
        }
    }

    if !pending.is_empty() {
        full.push_str(&pending);
        on_delta(&pending);
    }

    if full.trim().is_empty() {
        return Err("Model returned an empty PRD document".into());
    }
    Ok(full)
}

/// Continues an already-started PRD that stopped early, streaming only the appended tail.
pub async fn continue_prd(
    plan_id: &str,
    existing: &str,
    byom: &ByomConfig,
    mut on_delta: impl FnMut(&str),
) -> Result<String, String> {
    const ERROR_MARKER: &str = "\n\n__SPECKRAF_ERROR__:";
    let body = serde_json::json!({
        "planId": plan_id,
        "content": existing,
        "byom": byom,
    });
    let mut handle = fetch_stream(&format!("{API}/plan/prd/continue"), &body).await?;

    let mut appended = String::new();
    let mut pending = String::new();

    while let Some(chunk) = handle.next_chunk().await? {
        pending.push_str(&chunk);
        if let Some(index) = pending.find(ERROR_MARKER) {
            let safe = pending[..index].to_string();
            if !safe.is_empty() {
                appended.push_str(&safe);
                on_delta(&safe);
            }
            let message = pending[index + ERROR_MARKER.len()..].trim().to_string();
            return Err(if message.is_empty() {
                "PRD continuation interrupted".into()
            } else {
                message
            });
        }
        if pending.len() > ERROR_MARKER.len() {
            let split = pending.len() - ERROR_MARKER.len();
            let safe = pending[..split].to_string();
            pending = pending[split..].to_string();
            if !safe.is_empty() {
                appended.push_str(&safe);
                on_delta(&safe);
            }
        }
    }

    if !pending.is_empty() {
        appended.push_str(&pending);
        on_delta(&pending);
    }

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

    fn process_block(
        block: &str,
        on_event: &mut dyn FnMut(ChatStreamEvent),
        stream_error: &mut Option<String>,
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
        buffer.push_str(&chunk);
        while let Some(index) = buffer.find("\n\n") {
            let block = buffer[..index].to_string();
            buffer = buffer[index + 2..].to_string();
            process_block(&block, &mut on_event, &mut stream_error);
        }
    }
    if !buffer.trim().is_empty() {
        process_block(&buffer, &mut on_event, &mut stream_error);
    }

    match stream_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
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

    let job_callback = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
        move |event: web_sys::MessageEvent| {
            if let Some(data) = event.data().as_string() {
                if let Ok(job) = serde_json::from_str::<GenerateJob>(&data) {
                    on_job(job);
                }
            }
        },
    );
    source
        .add_event_listener_with_callback("job", job_callback.as_ref().unchecked_ref())
        .map_err(|e| format!("{e:?}"))?;
    job_callback.forget();

    let tasks_callback = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
        move |event: web_sys::MessageEvent| {
            if let Some(data) = event.data().as_string() {
                if let Ok(value) = serde_json::from_str::<Value>(&data) {
                    if let Some(tasks) = value.get("tasks") {
                        if let Ok(tasks) =
                            serde_json::from_value::<Vec<GeneratedTask>>(tasks.clone())
                        {
                            on_tasks(tasks);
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

    Ok(source)
}
