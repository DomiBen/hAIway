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
}

#[derive(Deserialize, Clone, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum RoutingStrategy {
    /// Route to the instance with the fewest active requests.
    #[default]
    LeastConn,
    /// Rotate through instances in a round-robin fashion.
    RoundRobin,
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
