/// tobahn-agent — tiny metrics sidecar to run on each Mac.
///
/// Exposes GET /metrics as JSON:
///   { "cpu_pct": 34.2, "ram_free_mb": 8192, "ram_total_mb": 32768 }
///
/// Usage:  tobahn-agent [port]   (default port: 9100)
use axum::{extract::State, response::Json, routing::get, Router};
use serde::Serialize;
use sysinfo::System;
use std::sync::{Arc, Mutex};
use tokio::time::{interval, Duration};

#[derive(Serialize, Clone)]
struct Metrics {
    cpu_pct: f32,
    ram_free_mb: u64,
    ram_total_mb: u64,
}

type SharedMetrics = Arc<Mutex<Metrics>>;

async fn metrics_handler(State(m): State<SharedMetrics>) -> Json<Metrics> {
    Json(m.lock().unwrap().clone())
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(9100);

    // Initial sample — CPU usage requires two readings with a pause between them,
    // so seed with zero and let the background task produce the first real value.
    let shared = Arc::new(Mutex::new(Metrics {
        cpu_pct: 0.0,
        ram_free_mb: 0,
        ram_total_mb: 0,
    }));

    let shared_bg = Arc::clone(&shared);
    tokio::spawn(async move {
        let mut sys = System::new();
        // First CPU reading (establishes baseline)
        sys.refresh_cpu_usage();
        let mut ticker = interval(Duration::from_secs(2));
        loop {
            ticker.tick().await;
            sys.refresh_memory();
            sys.refresh_cpu_usage();
            *shared_bg.lock().unwrap() = Metrics {
                cpu_pct: sys.global_cpu_usage(),
                ram_free_mb: sys.available_memory() / 1024 / 1024,
                ram_total_mb: sys.total_memory() / 1024 / 1024,
            };
        }
    });

    let app = Router::new()
        .route("/metrics", get(metrics_handler))
        .with_state(shared);

    let addr = format!("0.0.0.0:{}", port);
    println!("tobahn-agent listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
