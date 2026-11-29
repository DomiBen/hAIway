# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Commands

```bash
cargo build               # build both binaries
cargo run                 # run the gateway + TUI (default-run = "haiway")
cargo run --bin haiway-agent [port] [refresh_secs]   # metrics sidecar (defaults: 9100, 10 s; refresh must be 1-300)
cargo check               # fast type-check without producing binaries
cargo clippy              # lint
```

`config.toml` is read from the current working directory at startup. There are no tests yet.

## Architecture

Two binaries in one Cargo package:

- **`haiway`** (`src/main.rs`) — the gateway/load balancer with a terminal dashboard
- **`haiway-agent`** (`src/bin/agent.rs`) — sidecar that runs on each Mac and serves `GET /metrics`: CPU%, free/total RAM, GPU utilization + model name, load averages (1m/5m/15m). GPU data comes from `ioreg`, so the agent is macOS-only in practice. Default port 9100.

### Startup (src/main.rs)

1. Init file logging (`logs/haiway.log`) — nothing is printed to the terminal because the TUI owns it
2. Parse `config.toml`, build `Instance`s
3. Fetch `/v1/models` from every instance concurrently (offline instances just get an empty model list)
4. Optionally init `UsageLogger`, spawn monitor + periodic snapshot tasks
5. Axum server runs in a background task (`0.0.0.0:<server.port>`); the TUI runs in the foreground via `spawn_blocking`. Quitting the TUI (`q`) ends the process.

Routes: `GET /v1/models` → `models::models_handler` (own handler); everything else → `proxy::proxy_handler` (fallback).

### Gateway request lifecycle

```
HTTP request
  → proxy_handler                      (src/proxy.rs)   reads body (max 10 MB)
  → router::pick_instance_with_info    (src/router.rs)  returns instance + RoutingInfo (strategy, classification)
  → upstream LM Studio / Ollama                         response streamed back
```

`pick_instance_with_info`:
1. Parse `model` from the JSON body
2. Filter instances to those that list the model in `inst.models`
3. If none match → fall back to all instances (upstream loads the model on demand)
4. Apply the single global `routing.default_strategy`:
   - `least_conn` — fewest `active_requests` (default)
   - `round_robin` — shared `rr_counter`
   - `load_balanced` — lowest load average of the configured `load_window` (1m/5m/15m); instances without metrics are penalised; falls back to `least_conn` if no metrics at all
   - `dynamo_llm` — estimates tokens (`messages[].content` chars / 4 + `max_tokens`, default 256), classifies Short/Medium/Long via `short_threshold`/`long_threshold`, then scores instances on RAM (optional via `use_ram`), CPU, load and active requests; falls back to `least_conn`

`proxy_handler` increments `active_requests` and `total_requests` before the upstream call and decrements `active_requests` afterwards. Note the decrement happens when the response *headers* arrive and the stream is handed off, not when streaming finishes.

There are no per-model routing rules any more — strategy is global.

### Background tasks

- `monitor::spawn` (src/monitor.rs) polls each instance's agent every `poll_interval_secs` and stores the result in `inst.metrics: Mutex<Option<InstanceMetrics>>`. Instances without `agent_port` are skipped; a failed poll resets metrics to `None`. Metrics ARE used for routing (`load_balanced`, `dynamo_llm`) and for the TUI.
- `UsageLogger` (src/usage_logger.rs) writes CSV to `<log_dir>/metrics-YYYY-MM-DD.csv` with daily rotation. Events: `request_start`, `request_complete` (if `log_on_request`), `periodic_snapshot` (every `snapshot_interval_secs`, 0 disables).

### TUI (src/tui.rs, ratatui + crossterm)

Views: Overview (instances with CPU/RAM/GPU/load/active-request bars; `m` toggles model list), All models (`a`), per-instance model detail (`1`–`9`). Scroll with ↑/↓ or `j`/`k`, `Esc` back, `q` quit. Redraws every 250 ms.

### Configuration (`config.toml`)

- `[server]` — `port`
- `[[instances]]` — `name`, `url`, `api_key`, optional `agent_port` (agent is assumed to run on the same host as `url`)
- `[routing]` — `default_strategy`, plus `[routing.dynamo]` (`short_threshold`, `long_threshold`, `use_ram`) and `[routing.load_balanced]` (`load_window`)
- `[monitoring]` — `poll_interval_secs`
- `[usage_logging]` — `enabled`, `log_dir`, `snapshot_interval_secs`, `log_on_request`

### Key state types (src/state.rs)

- `Instance` — URL, api key, `agent_url`, `models` (RwLock), `active_requests` / `total_requests` (AtomicUsize), `metrics` (Mutex)
- `AppState` — injected into every handler; holds instances, shared reqwest `Client`, `RoutingConfig`, `rr_counter`, optional `usage_logger`, `log_on_request`
- `InstanceMetrics` — deserialized from the agent; must match the agent's `Metrics` JSON

## Roadmap

See `features.md`: performance history, priority scheduling / queueing, weighted routing, cloud LLM fallback, multi-provider support, analytics.
