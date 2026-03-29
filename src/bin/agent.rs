/// tobahn-agent — tiny metrics sidecar to run on each Mac.
///
/// Exposes GET /metrics as JSON with system metrics including CPU, RAM, GPU, and load average.
///
/// Usage:  tobahn-agent [port] [refresh_interval_secs]
///         (default port: 9100, default refresh interval: 10 seconds)
///
/// Examples:
///   tobahn-agent              # port 9100, refresh every 10s
///   tobahn-agent 9101         # port 9101, refresh every 10s
///   tobahn-agent 9101 5       # port 9101, refresh every 5s
use axum::{extract::State, response::Json, routing::get, Router};
use regex::Regex;
use serde::Serialize;
use std::process::Command;
use std::sync::{Arc, Mutex};
use sysinfo::System;
use tokio::time::{interval, Duration};

#[derive(Serialize, Clone)]
struct Metrics {
    cpu_pct: f32,
    ram_free_mb: u64,
    ram_total_mb: u64,
    gpu_utilization_pct: f32,
    gpu_model_name: String,
    load_average_1m: f32,
    load_average_5m: f32,
    load_average_15m: f32,
}

type SharedMetrics = Arc<Mutex<Metrics>>;

/// Execute ioreg command with given arguments and return stdout.
fn run_ioreg(args: &[&str]) -> Result<String, String> {
    let output = Command::new("ioreg")
        .args(args)
        .output()
        .map_err(|e| format!("Failed to execute ioreg: {}", e))?;

    if !output.status.success() {
        return Err(format!(
            "ioreg exited with status {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    String::from_utf8(output.stdout)
        .map_err(|e| format!("Failed to parse ioreg output as UTF-8: {}", e))
}

/// Get GPU model name from ioreg. Cached at startup since it's static.
fn get_gpu_model_name() -> Result<String, String> {
    let output = run_ioreg(&["-r", "-d1", "-c", "IOAccelerator"])?;

    // Look for: "model" = "Apple M1 Pro"
    let re = Regex::new(r#""model"\s*=\s*"([^"]+)""#)
        .map_err(|e| format!("Failed to compile regex: {}", e))?;

    if let Some(cap) = re.captures(&output) {
        Ok(cap[1].to_string())
    } else {
        Err("Could not parse GPU model name from ioreg output. Pattern '\"model\" = \"...\"' not found.".to_string())
    }
}

/// Get current GPU device utilization percentage from ioreg.
/// The utilization is found inside the "PerformanceStatistics" dictionary.
fn get_gpu_utilization() -> Result<f32, String> {
    let output = run_ioreg(&["-r", "-d1", "-c", "IOAccelerator"])?;

    // Look for: "Device Utilization %" = 5 (inside PerformanceStatistics)
    let re = Regex::new(r#""Device Utilization %"\s*=\s*(\d+)"#)
        .map_err(|e| format!("Failed to compile regex: {}", e))?;

    if let Some(cap) = re.captures(&output) {
        cap[1]
            .parse::<f32>()
            .map_err(|e| format!("Failed to parse GPU utilization value: {}", e))
    } else {
        Err("Could not parse GPU utilization from ioreg output. Pattern '\"Device Utilization %\" = <number>' not found.".to_string())
    }
}

async fn metrics_handler(State(m): State<SharedMetrics>) -> Json<Metrics> {
    Json(m.lock().unwrap().clone())
}

#[tokio::main]
async fn main() {
    // Parse CLI arguments
    let port: u16 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(9100);

    let refresh_interval_secs: u64 = std::env::args()
        .nth(2)
        .and_then(|s| s.parse().ok())
        .unwrap_or(10);

    // Validate refresh interval bounds
    if refresh_interval_secs < 1 || refresh_interval_secs > 300 {
        panic!(
            "FATAL: Refresh interval must be between 1-300 seconds, got {}",
            refresh_interval_secs
        );
    }

    println!("Validating metric collection capabilities...");

    // Test GPU model name collection (static, cached later)
    let gpu_model = get_gpu_model_name().expect(
        "FATAL: Cannot read GPU model name. Is this running on macOS with ioreg available?",
    );
    println!("  GPU Model: {}", gpu_model);

    // Test GPU utilization collection
    let gpu_util_initial = get_gpu_utilization()
        .expect("FATAL: Cannot read GPU utilization. ioreg output format may have changed.");
    println!("  GPU Utilization: {}%", gpu_util_initial);

    // Test load average (via sysinfo)
    let mut sys_test = System::new();
    let load_avg_test = System::load_average();
    println!(
        "  Load Average: {:.2}, {:.2}, {:.2}",
        load_avg_test.one, load_avg_test.five, load_avg_test.fifteen
    );

    // Test CPU and RAM (existing functionality)
    sys_test.refresh_cpu_usage();
    sys_test.refresh_memory();
    // Note: On macOS, available_memory() may return 0. We calculate free as total - used.
    let ram_total = sys_test.total_memory() / 1024 / 1024;
    let ram_used = sys_test.used_memory() / 1024 / 1024;
    let ram_free = ram_total.saturating_sub(ram_used);
    println!(
        "  RAM: {} MB free / {} MB total",
        ram_free,
        ram_total
    );

    println!("All metrics validated successfully!");
    println!();

    // Initialize shared metrics with validated values
    let shared = Arc::new(Mutex::new(Metrics {
        cpu_pct: 0.0, // CPU requires two readings, will be populated on first tick
        ram_free_mb: ram_free,
        ram_total_mb: ram_total,
        gpu_utilization_pct: gpu_util_initial,
        gpu_model_name: gpu_model.clone(),
        load_average_1m: load_avg_test.one as f32,
        load_average_5m: load_avg_test.five as f32,
        load_average_15m: load_avg_test.fifteen as f32,
    }));

    // Spawn background refresh task
    let shared_bg = Arc::clone(&shared);
    tokio::spawn(async move {
        let mut sys = System::new();
        // First CPU reading (establishes baseline)
        sys.refresh_cpu_usage();

        let mut ticker = interval(Duration::from_secs(refresh_interval_secs));
        loop {
            ticker.tick().await;

            // Refresh sysinfo metrics
            sys.refresh_memory();
            sys.refresh_cpu_usage();
            let load_avg = System::load_average();

            // Get GPU utilization via spawn_blocking (ioreg is synchronous)
            let gpu_util = tokio::task::spawn_blocking(|| {
                get_gpu_utilization().unwrap_or(0.0) // Fallback to 0 if fails during runtime
            })
            .await
            .unwrap_or(0.0);

            // Update shared metrics
            // Note: On macOS, available_memory() may return 0. Calculate free as total - used.
            let ram_total_mb = sys.total_memory() / 1024 / 1024;
            let ram_used_mb = sys.used_memory() / 1024 / 1024;
            let ram_free_mb = ram_total_mb.saturating_sub(ram_used_mb);
            
            *shared_bg.lock().unwrap() = Metrics {
                cpu_pct: sys.global_cpu_usage(),
                ram_free_mb,
                ram_total_mb,
                gpu_utilization_pct: gpu_util,
                gpu_model_name: gpu_model.clone(),
                load_average_1m: load_avg.one as f32,
                load_average_5m: load_avg.five as f32,
                load_average_15m: load_avg.fifteen as f32,
            };
        }
    });

    // Start HTTP server
    let app = Router::new()
        .route("/metrics", get(metrics_handler))
        .with_state(shared);

    let addr = format!("0.0.0.0:{}", port);
    println!(
        "tobahn-agent listening on http://{} (refresh interval: {}s)",
        addr, refresh_interval_secs
    );
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}
