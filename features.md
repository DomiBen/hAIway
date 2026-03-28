# LLM Load Balancing & Intelligent Routing

## Architecture Overview
```
Client → Load Balancer / Gateway → [Mac Studio 1, Mac Studio 2, Mac Studio 3, ...]
```

## Core Features (MVP)

### 1. Endpoint Management
- Store LLM endpoints in JSON configuration
- Manage API keys securely (initially OpenAI, expandable interface for future providers)
- Support multiple endpoint discovery and registration

### 2. Model Discovery & Inventory
- Fetch available models from each instance
- Maintain mapping of which models are available on which instances
- Track model versions and capabilities

### 3. Resource Monitoring
- Check available resources (CPU, memory, VRAM) for Just-In-Time (JIT) model loading
- Monitor instance health and availability
- Detect capacity for dynamic model loading requests

### 4. Request Reception & Routing
- Receive OpenAI-compatible API requests (expand interface for future providers)
- Implement lightweight routing algorithm to direct requests to the least busy, suitable instance
- Support model-specific and load-based routing strategies

### 5. Terminal UI Dashboard
- Display all available endpoints and their status
- Show backlog of pending requests per instance
- Visualize usage patterns over time
- Polished, informative interface design

---

## Routing Strategies

### Phase 1: Least Connections (Current Priority)
- **Why:** LLM requests have highly variable duration, making traditional round-robin ineffective
- Route incoming requests to the instance with the fewest pending requests
- Ensures balanced utilization across the cluster

### Phase 2: Intelligent Routing Enhancements (Future)
- **Model-Specific Routing:** Direct requests to instances hosting the required model
- **Load-Based Optimization:** Consider CPU, memory, and VRAM utilization alongside connection count
- **Performance History:** Track response times and optimize based on historical data
- **Priority Scheduling:** Support request prioritization or queue management

---

## Future Enhancements

### Cloud LLM Integration
- Option to route requests to cloud-based LLM services (e.g., OpenAI Cloud) when needed
- Use cloud services as fallback for extreme cases:
  - All local instances at capacity
  - Model not available on any local instance
  - Emergency/high-priority requests requiring immediate response
- Implement cost controls and usage limits for cloud services

### Multi-Provider Support
- Extend beyond OpenAI to support other LLM providers
- Unified API interface for heterogeneous LLM backends
- Provider-agnostic request handling and response normalization

### Advanced Monitoring & Analytics
- Detailed performance metrics per instance, model, and endpoint
- Cost tracking and optimization recommendations
- Usage patterns and trend analysis