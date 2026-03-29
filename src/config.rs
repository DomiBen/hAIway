use serde::Deserialize;

#[derive(Deserialize)]
pub struct Config {
    pub server: ServerConfig,
    pub instances: Vec<InstanceConfig>,
    #[serde(default)]
    pub routing: RoutingConfig,
    #[serde(default)]
    pub monitoring: MonitoringConfig,
    #[serde(default)]
    pub usage_logging: UsageLoggingConfig,
}

#[derive(Deserialize)]
pub struct ServerConfig {
    pub port: u16,
}

#[derive(Deserialize)]
pub struct InstanceConfig {
    pub name: String,
    pub url: String,
    pub api_key: Option<String>,
    /// Port the tobahn-agent is listening on for this instance.
    /// If absent, no metrics are collected for this instance.
    pub agent_port: Option<u16>,
}

#[derive(Deserialize, Default, Clone)]
pub struct RoutingConfig {
    /// Global strategy chosen by the operator.
    #[serde(default)]
    pub default_strategy: RoutingStrategy,
    /// Configuration for the DynamoLLM strategy. Only used when `default_strategy = "dynamo_llm"`.
    #[serde(default)]
    pub dynamo: DynamoConfig,
    /// Configuration for the LoadBalanced strategy. Only used when `default_strategy = "load_balanced"`.
    #[serde(default)]
    pub load_balanced: LoadBalancedConfig,
}

#[derive(Deserialize, Clone)]
pub struct DynamoConfig {
    /// Requests with fewer combined tokens than this are classified as Short.
    #[serde(default = "default_short_threshold")]
    pub short_threshold: usize,
    /// Requests with more combined tokens than this are classified as Long.
    #[serde(default = "default_long_threshold")]
    pub long_threshold: usize,
    /// Whether to factor RAM capacity/availability into the fitness score.
    /// When false, routing is based only on active_requests and CPU load.
    #[serde(default = "default_use_ram")]
    pub use_ram: bool,
}

#[derive(Deserialize, Clone)]
pub struct LoadBalancedConfig {
    /// Which load average to use for balancing: "1m", "5m", or "15m".
    #[serde(default = "default_load_window")]
    pub load_window: LoadWindow,
}

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum LoadWindow {
    /// Use 1-minute load average (most responsive to recent changes).
    #[serde(rename = "1m")]
    OneMinute,
    /// Use 5-minute load average (balanced between responsiveness and stability).
    #[serde(rename = "5m")]
    FiveMinutes,
    /// Use 15-minute load average (most stable, shows long-term trends).
    #[serde(rename = "15m")]
    FifteenMinutes,
}

fn default_load_window() -> LoadWindow {
    LoadWindow::OneMinute
}

impl Default for LoadBalancedConfig {
    fn default() -> Self {
        Self {
            load_window: default_load_window(),
        }
    }
}

fn default_use_ram() -> bool {
    true
}

fn default_short_threshold() -> usize {
    500
}

fn default_long_threshold() -> usize {
    4000
}

impl Default for DynamoConfig {
    fn default() -> Self {
        Self {
            short_threshold: default_short_threshold(),
            long_threshold: default_long_threshold(),
            use_ram: default_use_ram(),
        }
    }
}

#[derive(Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoutingStrategy {
    /// Route to the instance with the fewest active requests.
    #[default]
    LeastConn,
    /// Rotate through instances in a round-robin fashion.
    RoundRobin,
    /// DynamoLLM-inspired: classify requests by size, score instances by live metrics.
    DynamoLlm,
    /// Load-balanced: route to the instance with the lowest system load average.
    LoadBalanced,
}

#[derive(Deserialize, Clone)]
pub struct MonitoringConfig {
    /// How often (in seconds) the gateway polls each instance's agent.
    #[serde(default = "default_poll_interval")]
    pub poll_interval_secs: u64,
}

fn default_poll_interval() -> u64 {
    10
}

impl Default for MonitoringConfig {
    fn default() -> Self {
        Self {
            poll_interval_secs: default_poll_interval(),
        }
    }
}

#[derive(Deserialize, Clone)]
pub struct UsageLoggingConfig {
    /// Whether usage logging is enabled.
    #[serde(default)]
    pub enabled: bool,
    /// Directory where usage log CSV files will be written.
    #[serde(default = "default_log_dir")]
    pub log_dir: String,
    /// Interval (in seconds) for periodic metric snapshots.
    #[serde(default = "default_snapshot_interval")]
    pub snapshot_interval_secs: u64,
    /// Whether to log on each request (start and complete events).
    #[serde(default = "default_log_on_request")]
    pub log_on_request: bool,
}

fn default_log_dir() -> String {
    "logs/usage".to_string()
}

fn default_snapshot_interval() -> u64 {
    30
}

fn default_log_on_request() -> bool {
    true
}

impl Default for UsageLoggingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            log_dir: default_log_dir(),
            snapshot_interval_secs: default_snapshot_interval(),
            log_on_request: default_log_on_request(),
        }
    }
}
