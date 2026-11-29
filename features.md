# LLM Load Balancing & Intelligent Routing

## Architecture Overview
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

---

## Implemented Features

### 1. Endpoint Management
- Store LLM endpoints in TOML configuration (`config.toml`)
- Support for API keys per instance
- Multiple instance registration with named identifiers

### 2. Model Discovery & Inventory
- Fetch available models from each instance at startup (via `/v1/models`)
- Model-aware routing: requests are directed to instances that have the requested model loaded
- Fallback to all instances when no instance has the model (for on-demand loading)

### 3. Resource Monitoring
- **hAIway-agent sidecar** collects and exposes:
  - CPU utilization percentage
  - RAM (free and total)
  - GPU utilization and model name
  - Load averages (1m, 5m, 15m)
- Configurable polling interval via `poll_interval_secs`
- Instances without `agent_port` are silently skipped

### 4. Request Routing
- OpenAI-compatible API proxy (all `/v1/*` endpoints)
- Active request tracking per instance (`active_requests` counter)
- Four routing strategies available:

| Strategy | Description |
|----------|-------------|
| `least_conn` | Routes to instance with fewest active requests |
| `round_robin` | Cycles through instances in sequence |
| `load_balanced` | Routes to instance with lowest system load average (configurable window: 1m, 5m, 15m) |
| `dynamo_llm` | Classifies requests by estimated token count (short/medium/long) and scores instances using RAM, CPU, load, and active requests |

### 5. Usage Logging
- CSV-based metrics logging with daily file rotation (`metrics-YYYY-MM-DD.csv`)
- Configurable via `[usage_logging]` section
- Event types: `request_start`, `request_complete`, `periodic_snapshot`
- Logs: instance name, request ID, path, routing strategy, active/total requests, and all metrics

---

### 6. Terminal UI Dashboard
- Live overview of all instances: CPU, RAM, GPU, load averages, active requests
- Loaded-model lists (all instances or per instance)
- Keyboard navigation (`m`, `a`, `1`–`9`, `j`/`k`, `Esc`, `q`)

---

## Planned Features

### Dashboard Extensions
- Show backlog of pending requests per instance
- Visualize usage patterns over time

### Advanced Routing Enhancements
- **Performance History:** Track response times and optimize based on historical data
- **Priority Scheduling:** Support request prioritization or queue management
- **Weighted Routing:** Assign weights to instances based on capacity

### Cloud LLM Integration
- Route requests to cloud-based LLM services (e.g., OpenAI API) as fallback
- Trigger conditions:
  - All local instances at capacity
  - Model not available on any local instance
  - Emergency/high-priority requests
- Cost controls and usage limits for cloud services

### Multi-Provider Support
- Extend beyond OpenAI-compatible APIs to other LLM providers
- Unified API interface for heterogeneous backends
- Provider-agnostic request handling and response normalization

### Advanced Monitoring & Analytics
- Detailed performance metrics per instance, model, and endpoint
- Cost tracking and optimization recommendations
- Usage patterns and trend analysis
- Alerting for instance health issues

### JIT Model Loading
- Detect available resources before loading models on-demand
- Coordinate model loading across instances to optimize cluster utilization
