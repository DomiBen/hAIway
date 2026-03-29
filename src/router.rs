use crate::{
    config::{DynamoConfig, LoadBalancedConfig, LoadWindow, RoutingStrategy},
    state::{AppState, Instance},
};
use log::{info, warn};
use std::sync::{atomic::Ordering, Arc};

/// DynamoLLM request size classification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RequestClass {
    Short,
    Medium,
    Long,
}

impl std::fmt::Display for RequestClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Short => write!(f, "short"),
            Self::Medium => write!(f, "medium"),
            Self::Long => write!(f, "long"),
        }
    }
}

/// Routing metadata returned alongside the selected instance.
pub struct RoutingInfo {
    pub strategy: String,
    pub classification: Option<String>,
}

/// Select the best instance for a given request body, returning both instance and routing info.
///
/// This is the main entry point for the proxy handler that needs routing metadata for logging.
pub async fn pick_instance_with_info(
    state: &AppState,
    body: &[u8],
) -> Option<(Arc<Instance>, RoutingInfo)> {
    let requested_model = extract_model(body);
    let strategy = resolve_strategy(state);
    let candidates = get_candidates(state, &requested_model).await;

    let effective_candidates = if candidates.is_empty() {
        warn!(
            "[router] No instance has model {:?}, falling back to all instances",
            requested_model
        );
        state.instances.iter().map(Arc::clone).collect()
    } else {
        candidates
    };

    let (instance, classification) = match &strategy {
        RoutingStrategy::DynamoLlm => {
            let dynamo_cfg = &state.routing.dynamo;
            let request_class = classify_request(body, dynamo_cfg);
            info!("[dynamo] request classified as {request_class}");
            let inst = dynamo_pick(&effective_candidates, request_class, dynamo_cfg)
                .or_else(|| least_conn(&effective_candidates))?;
            (inst, Some(request_class.to_string()))
        }
        RoutingStrategy::LoadBalanced => {
            let load_cfg = &state.routing.load_balanced;
            let inst = load_balanced_pick(&effective_candidates, load_cfg)
                .or_else(|| least_conn(&effective_candidates))?;
            (inst, None)
        }
        _ => {
            let inst = apply_strategy(&effective_candidates, &strategy, &state.rr_counter)?;
            (inst, None)
        }
    };

    let strategy_str = match strategy {
        RoutingStrategy::LeastConn => "least_conn",
        RoutingStrategy::RoundRobin => "round_robin",
        RoutingStrategy::DynamoLlm => "dynamo_llm",
        RoutingStrategy::LoadBalanced => "load_balanced",
    }
    .to_string();

    Some((
        instance,
        RoutingInfo {
            strategy: strategy_str,
            classification,
        },
    ))
}

/// Select the best instance for a given request body.
///
/// Resolution order:
/// 1. Parse `model` from the JSON body.
/// 2. Filter instances by model availability.
/// 3. Apply the configured global strategy.
/// 4. If no candidates survive, fall back to all instances with the same global strategy.
#[allow(dead_code)]
pub async fn pick_instance(state: &AppState, body: &[u8]) -> Option<Arc<Instance>> {
    pick_instance_with_info(state, body)
        .await
        .map(|(instance, _)| instance)
}

/// Return the global routing strategy from config.
fn resolve_strategy(state: &AppState) -> RoutingStrategy {
    state.routing.default_strategy.clone()
}

/// Return instances that host the requested model (or all instances if no model is specified).
async fn get_candidates(state: &AppState, requested_model: &Option<String>) -> Vec<Arc<Instance>> {
    let mut candidates = Vec::new();

    for inst in &state.instances {
        if let Some(model) = requested_model {
            if !inst.models.read().await.iter().any(|m| &m.id == model) {
                continue;
            }
        }
        candidates.push(Arc::clone(inst));
    }

    candidates
}

fn apply_strategy(
    candidates: &[Arc<Instance>],
    strategy: &RoutingStrategy,
    rr_counter: &std::sync::atomic::AtomicUsize,
) -> Option<Arc<Instance>> {
    if candidates.is_empty() {
        return None;
    }
    match strategy {
        RoutingStrategy::LeastConn => least_conn(candidates),
        RoutingStrategy::RoundRobin => round_robin(candidates, rr_counter),
        RoutingStrategy::DynamoLlm => least_conn(candidates), // handled in pick_instance; fallback here
        RoutingStrategy::LoadBalanced => least_conn(candidates), // handled in pick_instance; fallback here
    }
}

/// Pick the instance with the fewest in-flight requests.
fn least_conn(candidates: &[Arc<Instance>]) -> Option<Arc<Instance>> {
    candidates
        .iter()
        .min_by_key(|i| i.active_requests.load(Ordering::Relaxed))
        .map(Arc::clone)
}

/// Pick the next instance in a cyclic sequence across all callers.
fn round_robin(
    candidates: &[Arc<Instance>],
    counter: &std::sync::atomic::AtomicUsize,
) -> Option<Arc<Instance>> {
    let idx = counter.fetch_add(1, Ordering::Relaxed) % candidates.len();
    candidates.get(idx).map(Arc::clone)
}

/// Extract the `model` field from a JSON request body, if present.
fn extract_model(body: &[u8]) -> Option<String> {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("model")?.as_str().map(String::from))
}

// ── DynamoLLM helpers ───────────────────────────────────────────────────────

/// Classify a request as Short/Medium/Long based on estimated token count.
fn classify_request(body: &[u8], config: &DynamoConfig) -> RequestClass {
    let tokens = estimate_tokens(body);
    if tokens < config.short_threshold {
        RequestClass::Short
    } else if tokens > config.long_threshold {
        RequestClass::Long
    } else {
        RequestClass::Medium
    }
}

/// Estimate combined input + output tokens from the request body.
///
/// Input: sum of `messages[].content` character lengths / 4.
/// Output: `max_tokens` field if present, otherwise 256 as a conservative default.
fn estimate_tokens(body: &[u8]) -> usize {
    let val = match serde_json::from_slice::<serde_json::Value>(body) {
        Ok(v) => v,
        Err(_) => return 0,
    };

    let input_chars: usize = val
        .get("messages")
        .and_then(|m| m.as_array())
        .map(|msgs| {
            msgs.iter()
                .filter_map(|msg| msg.get("content").and_then(|c| c.as_str()))
                .map(|s| s.len())
                .sum()
        })
        .unwrap_or(0);

    let input_tokens = input_chars / 4;

    let output_tokens = val
        .get("max_tokens")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(256);

    input_tokens + output_tokens
}

/// Pick the best instance using DynamoLLM fitness scoring.
///
/// Each instance receives a fitness score based on live metrics, with weights
/// that shift depending on the request class:
/// - Short  → prefer least-loaded (capacity irrelevant)
/// - Long   → prefer highest-RAM (tolerate higher load)
/// - Medium → balanced
fn dynamo_pick(candidates: &[Arc<Instance>], class: RequestClass, config: &DynamoConfig) -> Option<Arc<Instance>> {
    if candidates.is_empty() {
        return None;
    }

    // Collect raw values for normalization.
    let mut ram_totals: Vec<f64> = Vec::with_capacity(candidates.len());
    let mut free_ratios: Vec<f64> = Vec::with_capacity(candidates.len());
    let mut active_reqs: Vec<f64> = Vec::with_capacity(candidates.len());
    let mut cpu_pcts: Vec<f64> = Vec::with_capacity(candidates.len());
    let mut has_metrics = false;

    for inst in candidates {
        let m = inst.metrics.lock().unwrap();
        if let Some(ref metrics) = *m {
            has_metrics = true;
            ram_totals.push(metrics.ram_total_mb as f64);
            free_ratios.push(if metrics.ram_total_mb > 0 {
                metrics.ram_free_mb as f64 / metrics.ram_total_mb as f64
            } else {
                0.0
            });
            cpu_pcts.push(metrics.cpu_pct as f64 / 100.0);
        } else {
            ram_totals.push(0.0);
            free_ratios.push(0.0);
            cpu_pcts.push(0.0);
        }
        active_reqs.push(inst.active_requests.load(Ordering::Relaxed) as f64);
    }

    // If no instance has metrics, fall back to least_conn.
    if !has_metrics {
        return least_conn(candidates);
    }

    // Normalize ram_total and active_requests to 0.0–1.0 range.
    let ram_max = ram_totals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let ram_min = ram_totals.iter().cloned().fold(f64::INFINITY, f64::min);
    let ram_range = (ram_max - ram_min).max(1.0);

    let req_max = active_reqs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let req_min = active_reqs.iter().cloned().fold(f64::INFINITY, f64::min);
    let req_range = (req_max - req_min).max(1.0);

    // Weights per request class:         capacity  availability  load    cpu
    let (w_cap, w_avail, w_load, w_cpu) = match class {
        RequestClass::Short  => (0.0, 0.3, 1.0, 0.3),
        RequestClass::Medium => (0.3, 0.4, 0.5, 0.3),
        RequestClass::Long   => (1.0, 0.3, 0.2, 0.3),
    };

    // Zero out RAM-based weights when use_ram is disabled.
    let (w_cap, w_avail) = if config.use_ram {
        (w_cap, w_avail)
    } else {
        (0.0, 0.0)
    };

    let mut best_idx = 0;
    let mut best_score = f64::NEG_INFINITY;

    for i in 0..candidates.len() {
        let norm_cap = (ram_totals[i] - ram_min) / ram_range;
        let norm_req = (active_reqs[i] - req_min) / req_range;

        let score = w_cap * norm_cap
            + w_avail * free_ratios[i]
            - w_load * norm_req
            - w_cpu * cpu_pcts[i];

        if score > best_score {
            best_score = score;
            best_idx = i;
        }
    }

    Some(Arc::clone(&candidates[best_idx]))
}

// ── LoadBalanced helpers ────────────────────────────────────────────────────

/// Pick the instance with the lowest system load average.
///
/// This strategy aims to keep the load balanced across all instances by always
/// routing to the least-loaded system. The load average window (1m, 5m, or 15m)
/// can be configured to balance between responsiveness and stability.
///
/// If metrics are unavailable for any instance, those instances receive a penalty
/// (treated as having maximum load) to prefer instances with working metrics.
fn load_balanced_pick(candidates: &[Arc<Instance>], config: &LoadBalancedConfig) -> Option<Arc<Instance>> {
    if candidates.is_empty() {
        return None;
    }

    let mut best_idx = 0;
    let mut best_load = f32::MAX;
    let mut has_any_metrics = false;

    for (i, inst) in candidates.iter().enumerate() {
        let m = inst.metrics.lock().unwrap();
        
        let load = if let Some(ref metrics) = *m {
            has_any_metrics = true;
            match config.load_window {
                LoadWindow::OneMinute => metrics.load_average_1m,
                LoadWindow::FiveMinutes => metrics.load_average_5m,
                LoadWindow::FifteenMinutes => metrics.load_average_15m,
            }
        } else {
            // No metrics available for this instance - assign a penalty load
            // This ensures instances with metrics are preferred
            f32::MAX
        };

        if load < best_load {
            best_load = load;
            best_idx = i;
        }
    }

    // If no instance has metrics, fall back to least_conn strategy
    if !has_any_metrics {
        info!("[load_balanced] No metrics available, falling back to least_conn");
        return least_conn(candidates);
    }

    info!(
        "[load_balanced] Selected {} with load={:.2} (window={:?})",
        candidates[best_idx].name,
        best_load,
        config.load_window
    );

    Some(Arc::clone(&candidates[best_idx]))
}
