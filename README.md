# hAIway – LLM Load Balancer

![hAIway logo](img/hAIway.png)

A lightweight load balancing gateway for distributing OpenAI-compatible API requests across multiple local LLM instances (Mac Studios running LM Studio or Ollama).

## Key Features

- **Multiple Routing Strategies** – Least connections, round-robin, load-balanced, and DynamoLLM (request-size-aware) routing
- **Model-Aware Routing** – Automatically routes requests to instances that have the requested model loaded
- **Resource Monitoring** – Collects CPU, RAM, GPU, and load averages via a lightweight sidecar agent
- **Usage Logging** – CSV-based metrics logging with daily rotation for request tracking and analysis
- **Terminal Dashboard** – Live TUI with per-instance CPU, RAM, GPU, load averages, active requests and loaded models

## Architecture

```
                           ┌─────────────────┐
                           │  hAIway-agent   │  (metrics sidecar)
                           └────────┬────────┘
                                    │
Client ──► hAIway (gateway) ────────┼────► LM Studio / Ollama
                                    │
                           ┌────────┴────────┐
                           │  hAIway-agent   │
                           └─────────────────┘
```

Two binaries:
- **`haiway`** – The gateway/load balancer (proxies OpenAI-compatible requests) with a built-in terminal dashboard (`q` quit, `m` toggle models, `a` all models, `1`–`9` instance details, `Esc` back)
- **`haiway-agent`** – A tiny sidecar that exposes `/metrics` (CPU%, RAM, GPU, load averages; GPU metrics require macOS)

## Quick Start

1. Configure your LLM endpoints in `config.toml`
2. Start `haiway-agent` on each Mac (optional, for metrics)
3. Run `cargo run` to start the gateway
4. Send OpenAI-compatible requests to `http://localhost:8080`

## Running Locally
From the project root, use two terminals:

Start hAIway gateway:
`cargo run`

Start the metrics/usage agent:
`cargo run --bin haiway-agent`

Gateway logs go to `logs/haiway.log` (the terminal belongs to the dashboard).

Optional agent args:

Custom port: `cargo run --bin haiway-agent 9101`
Custom port + refresh interval (seconds): `cargo run --bin haiway-agent 9101 5`

### Example Configuration

```toml
[server]
port = 8080

[[instances]]
name = "mac-studio-1"
url = "http://192.168.1.10:1234"
api_key = "lm-studio"
agent_port = 9100  # optional: enables metrics collection

[routing]
default_strategy = "load_balanced"  # or: least_conn, round_robin, dynamo_llm

[monitoring]
poll_interval_secs = 10
```

## Routing Strategies

| Strategy | Description |
|----------|-------------|
| `least_conn` | Routes to instance with fewest active requests |
| `round_robin` | Rotates through instances in sequence |
| `load_balanced` | Routes to instance with lowest system load average |
| `dynamo_llm` | Classifies requests by size and scores instances by metrics |

---

See [features.md](features.md) for detailed roadmap and planned enhancements.
