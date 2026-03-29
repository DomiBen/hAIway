use crate::{router, state::AppState};
use axum::{
    body::Body,
    extract::State,
    http::{Request, StatusCode},
    response::Response,
};
use log::info;
use std::sync::{atomic::Ordering, Arc};
use uuid::Uuid;

/// Catch-all handler: routes to the best instance via the configured strategy,
/// then streams the response back to the client.
pub async fn proxy_handler(
    State(state): State<Arc<AppState>>,
    req: Request<Body>,
) -> Response {
    let path = req.uri().path_and_query().map(|p| p.as_str()).unwrap_or("/").to_string();
    let method = reqwest::Method::from_bytes(req.method().as_str().as_bytes()).unwrap();
    let headers = req.headers().clone();

    let body_bytes = match axum::body::to_bytes(req.into_body(), 10 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => return error_response(StatusCode::BAD_REQUEST, "Failed to read request body"),
    };

    let (instance, routing_info) = match router::pick_instance_with_info(&state, &body_bytes).await {
        Some(i) => i,
        None => return error_response(StatusCode::SERVICE_UNAVAILABLE, "No suitable instance found"),
    };

    let target_url = format!("{}{}", instance.url, path);
    
    // Generate request ID for logging
    let request_id = Uuid::new_v4();
    
    info!(
        "[router] {} {} → {} (active: {}, request_id: {})",
        method,
        path,
        instance.name,
        instance.active_requests.load(Ordering::Relaxed),
        request_id
    );

    instance.active_requests.fetch_add(1, Ordering::Relaxed);
    instance.total_requests.fetch_add(1, Ordering::Relaxed);

    // Log request start if usage logging is enabled and log_on_request is true
    if state.log_on_request {
        if let Some(logger) = &state.usage_logger {
            logger.log_request_start(
                request_id,
                path.clone(),
                method.to_string(),
                &instance,
                routing_info.strategy,
                routing_info.classification,
            );
        }
    }

    let mut builder = state.client.request(method, &target_url).body(body_bytes);
    for (key, value) in &headers {
        builder = builder.header(key, value);
    }
    if let Some(key) = &instance.api_key {
        builder = builder.bearer_auth(key);
    }

    let result = match builder.send().await {
        Ok(upstream) => {
            let status = upstream.status();
            let resp_headers = upstream.headers().clone();

            // Stream response — required for token-by-token LLM output
            let stream = upstream.bytes_stream();
            let body = Body::from_stream(stream);

            let mut response = Response::builder().status(status.as_u16());
            for (key, value) in &resp_headers {
                response = response.header(key, value);
            }
            response.body(body).unwrap()
        }
        Err(e) => error_response(StatusCode::BAD_GATEWAY, &format!("Upstream error: {e}")),
    };

    instance.active_requests.fetch_sub(1, Ordering::Relaxed);

    // Log request complete if usage logging is enabled and log_on_request is true
    if state.log_on_request {
        if let Some(logger) = &state.usage_logger {
            logger.log_request_complete(request_id, &instance);
        }
    }

    result
}

pub fn error_response(status: StatusCode, msg: &str) -> Response {
    Response::builder()
        .status(status)
        .body(Body::from(msg.to_string()))
        .unwrap()
}
