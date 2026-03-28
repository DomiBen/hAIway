use crate::{
    config::RoutingStrategy,
    state::{AppState, Instance},
};
use log::warn;
use std::sync::{atomic::Ordering, Arc};

/// Select the best instance for a given request body.
///
/// Resolution order:
/// 1. Parse `model` from the JSON body.
/// 2. Filter instances by model availability.
/// 3. Apply the configured global strategy (least_conn / round_robin).
/// 4. If no candidates survive, fall back to all instances with the same global strategy.
pub async fn pick_instance(state: &AppState, body: &[u8]) -> Option<Arc<Instance>> {
    let requested_model = extract_model(body);

    let strategy = resolve_strategy(state);

    let candidates = get_candidates(state, &requested_model).await;

    if candidates.is_empty() {
        warn!(
            "[router] No instance has model {:?}, falling back to all instances",
            requested_model
        );
        let all: Vec<Arc<Instance>> = state.instances.iter().map(Arc::clone).collect();
        return apply_strategy(&all, &strategy, &state.rr_counter);
    }

    apply_strategy(&candidates, &strategy, &state.rr_counter)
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
