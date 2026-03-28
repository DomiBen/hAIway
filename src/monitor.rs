use crate::state::{AppState, InstanceMetrics};
use std::sync::Arc;
use tokio::time::{interval, Duration};

/// Spawn a background task that periodically polls each instance's agent
/// and updates `inst.metrics` with the latest resource snapshot.
pub fn spawn(state: Arc<AppState>, poll_interval_secs: u64) {
    tokio::spawn(async move {
        let mut ticker = interval(Duration::from_secs(poll_interval_secs));
        loop {
            ticker.tick().await;
            poll_all(&state).await;
        }
    });
}

async fn poll_all(state: &AppState) {
    for inst in &state.instances {
        let Some(ref url) = inst.agent_url else {
            continue;
        };

        let new_metrics = match state.client.get(url).send().await {
            Ok(resp) => resp.json::<InstanceMetrics>().await.ok(),
            Err(_) => None,
        };

        *inst.metrics.lock().unwrap() = new_metrics;
    }
}
