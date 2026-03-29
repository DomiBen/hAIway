use serde::Deserialize;

#[derive(Deserialize)]
pub struct Config {
    pub server: ServerConfig,
    pub instances: Vec<InstanceConfig>,
    #[serde(default)]
    pub routing: RoutingConfig,
    #[serde(default)]
    pub monitoring: MonitoringConfig,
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
        Self { poll_interval_secs: default_poll_interval() }
    }
}
