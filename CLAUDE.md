# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```bash
cargo build               # build both binaries
cargo run                 # run the gateway (default-run = "ai-tobahn")
cargo run --bin tobahn-agent [port]   # run the metrics sidecar (default port: 9100)
cargo check               # fast type-check without producing binaries
cargo clippy              # lint
```

## Architecture

Two binaries in one Cargo workspace:

- **`ai-tobahn`** (`src/main.rs`) — the gateway/load balancer
- **`tobahn-agent`** (`src/bin/agent.rs`) — a tiny sidecar that runs on each Mac and exposes `GET /metrics` (CPU%, free RAM, total RAM), refreshed every 2 s

### Gateway request lifecycle

```
HTTP request
  → proxy_handler          (src/proxy.rs)
  → router::pick_instance  (src/router.rs)   ← selects best instance
  → upstream LM Studio / Ollama              ← streams response back
```

`pick_instance` works as follows:
1. Parse `model` from the JSON body
2. Match against `[[routing.rules]]` (first substring match wins) → resolve strategy
3. Filter instances to those that have the model loaded (`inst.models`)
4. Apply strategy (`least_conn` or `round_robin`) to the candidate set
5. If no candidate has the model loaded → fall back to all instances (model will be loaded on demand by the upstream)

`active_requests: AtomicUsize` on each `Instance` is incremented before and decremented after the upstream call — this is what `least_conn` sorts on.

### Background monitoring

`monitor::spawn` (src/monitor.rs) polls each instance's `tobahn-agent` every `poll_interval_secs` and stores the result in `inst.metrics: Mutex<Option<InstanceMetrics>>`. Instances without `agent_port` in config are silently skipped. Metrics are not yet used in routing — they exist for future TUI display.

### Configuration (`config.toml`)

- `[[instances]]` — `name`, `url`, `api_key`, optional `agent_port`
- `[routing]` — `default_strategy` + ordered `[[routing.rules]]` (first matching `model_pattern` wins)
- `[monitoring]` — `poll_interval_secs`

### Key state types

- `Instance` (src/state.rs) — per-backend runtime state: URL, models (RwLock), active_requests (AtomicUsize), metrics (Mutex)
- `AppState` (src/state.rs) — injected into every Axum handler; holds all instances, the shared reqwest Client, routing config, and the round-robin counter (AtomicUsize)
- `InstanceMetrics` (src/state.rs) — deserialized from the agent; same shape as what the agent serializes

### Planned next: TUI dashboard

Display all instances with their live metrics (from `inst.metrics`), active request counts, and loaded models. See `features.md` for the full roadmap.
