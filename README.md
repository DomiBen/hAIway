# AI Tobahn – LLM Load Balancer

A lightweight load balancing gateway for distributing OpenAI-compatible API requests across multiple local LLM instances (Mac Studios).

## Key Features

- **Intelligent Routing** – Direct requests to the least busy, suitable instance
- **Model Discovery** – Automatically map available models across your cluster
- **Resource Monitoring** – Track CPU, memory, and VRAM availability
- **Terminal Dashboard** – Real-time overview of endpoints, queues, and usage
- **Cloud Fallback** – Optional cloud LLM integration for overflow scenarios

## Architecture

```
Client → Load Balancer → [Mac Studio 1, 2, 3, ...]
```

## Quick Start

1. Configure your LLM endpoints in JSON
2. The gateway discovers available models
3. Send OpenAI-compatible requests to the load balancer
4. Requests are routed to the optimal instance

---

See [features.md](features.md) for detailed roadmap and upcoming enhancements.
