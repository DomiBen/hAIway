use crate::{
    state::{AppState, Instance},
    types::ModelObject,
};
use axum::{extract::State, response::IntoResponse, Json};
use log::warn;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};

#[derive(Serialize)]
struct ModelsListResponse {
    object: &'static str,
    data: Vec<ModelObject>,
}

/// Minimal wrapper to parse the upstream /v1/models JSON response.
#[derive(Deserialize)]
struct UpstreamModelsResponse {
    data: Vec<ModelObject>,
}

/// Query a single instance for its available models.
pub async fn fetch_models_from(client: &Client, instance: &Instance) -> Vec<ModelObject> {
    let url = format!("{}/v1/models", instance.url);

    let mut req = client.get(&url);
    if let Some(key) = &instance.api_key {
        req = req.bearer_auth(key);
    }

    match req.send().await {
        Ok(resp) => match resp.json::<UpstreamModelsResponse>().await {
            Ok(body) => body.data,
            Err(e) => {
                warn!("[{}] Failed to parse models response: {}", instance.url, e);
                vec![]
            }
        },
        Err(e) => {
            warn!("[{}] Unreachable: {}", instance.url, e);
            vec![]
        }
    }
}

/// GET /v1/models — returns a deduplicated, merged list across all instances.
pub async fn models_handler(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let mut seen = HashSet::new();
    let mut data = vec![];

    for inst in &state.instances {
        for model in inst.models.read().await.iter() {
            if seen.insert(model.id.clone()) {
                data.push(model.clone());
            }
        }
    }

    Json(ModelsListResponse { object: "list", data })
}
