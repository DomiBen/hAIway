use crate::{
    config::{InstanceConfig, RoutingConfig},
    types::ModelObject,
    usage_logger::UsageLogger,
};
use reqwest::Client;
use serde::Deserialize;
use std::sync::{atomic::AtomicUsize, Arc, Mutex};
use tokio::sync::RwLock;

/// Live resource snapshot for one instance, populated by the monitor.
#[derive(Deserialize, Clone)]
pub struct InstanceMetrics {
    pub cpu_pct: f32,
    pub ram_free_mb: u64,
    pub ram_total_mb: u64,
    pub gpu_utilization_pct: f32,
    pub gpu_model_name: String,
    pub load_average_1m: f32,
    pub load_average_5m: f32,
    pub load_average_15m: f32,
}

/// Runtime representation of a single LLM backend instance.
pub struct Instance {
    pub name: String,
    pub url: String,
    pub api_key: Option<String>,
    /// Full URL of the tobahn-agent metrics endpoint, if configured.
    pub agent_url: Option<String>,
    /// Populated at startup by querying /v1/models; refreshable later.
    pub models: RwLock<Vec<ModelObject>>,
    /// Number of requests currently in-flight to this instance.
    pub active_requests: AtomicUsize,
    /// Total number of requests routed to this instance since startup.
    pub total_requests: AtomicUsize,
    /// Latest resource snapshot from the agent; None if agent is unreachable or not configured.
    pub metrics: Mutex<Option<InstanceMetrics>>,
}

impl Instance {
    pub fn new(cfg: InstanceConfig) -> Self {
        let agent_url = cfg.agent_port.and_then(|port| {
            let mut u = url::Url::parse(&cfg.url).ok()?;
            u.set_port(Some(port)).ok()?;
            u.set_path("/metrics");
            Some(u.to_string())
        });

        Self {
            name: cfg.name,
            url: cfg.url,
            api_key: cfg.api_key,
            agent_url,
            models: RwLock::new(vec![]),
            active_requests: AtomicUsize::new(0),
            total_requests: AtomicUsize::new(0),
            metrics: Mutex::new(None),
        }
    }
}

/// Shared state injected into every axum handler.
pub struct AppState {
    pub instances: Vec<Arc<Instance>>,
    pub client: Client,
    pub routing: RoutingConfig,
    /// Shared counter for round-robin strategy.
    pub rr_counter: AtomicUsize,
    /// Optional usage logger for CSV-based metrics logging.
    pub usage_logger: Option<Arc<UsageLogger>>,
    /// Whether to log on each request (start/complete events).
    pub log_on_request: bool,
}
