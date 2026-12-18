pub mod admin;
pub mod auth;
pub mod billing;
pub mod llm;
pub mod mock_proxy;
pub mod plan;
pub mod support;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::config::Config;
use crate::error::AppResult;

/// Events pushed to `GET /api/plan/generation/stream` subscribers.
#[derive(Debug, Clone)]
pub enum GenEvent {
    Job(serde_json::Value),
    Tasks(serde_json::Value),
}

#[derive(Clone)]
pub struct AppState {
    pub pool: SqlitePool,
    pub config: Arc<Config>,
    pub auth: even_better_auth::BetterAuth,
    pub http: reqwest::Client,
    pub jobs: Arc<Mutex<HashMap<String, serde_json::Value>>>,
    pub subscribers: Arc<Mutex<HashMap<String, broadcast::Sender<GenEvent>>>>,
}

impl AppState {
    pub async fn new(pool: SqlitePool, config: Config) -> AppResult<Self> {
        let auth = crate::auth::build_better_auth(&pool, &config).await?;
        Ok(Self {
            pool,
            config: Arc::new(config),
            auth,
            http: reqwest::Client::new(),
            jobs: Arc::new(Mutex::new(HashMap::new())),
            subscribers: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn sender_for(&self, plan_id: &str) -> broadcast::Sender<GenEvent> {
        let mut map = self.subscribers.lock().expect("subscribers poisoned");
        map.entry(plan_id.to_string())
            .or_insert_with(|| broadcast::channel(64).0)
            .clone()
    }

    pub fn broadcast(&self, plan_id: &str, event: GenEvent) {
        let sender = {
            let map = self.subscribers.lock().expect("subscribers poisoned");
            map.get(plan_id).cloned()
        };
        if let Some(sender) = sender {
            let _ = sender.send(event);
        }
    }

    pub fn set_job(&self, plan_id: &str, job: serde_json::Value) {
        self.jobs
            .lock()
            .expect("jobs poisoned")
            .insert(plan_id.to_string(), job);
    }

    pub fn job(&self, plan_id: &str) -> Option<serde_json::Value> {
        self.jobs
            .lock()
            .expect("jobs poisoned")
            .get(plan_id)
            .cloned()
    }
}
