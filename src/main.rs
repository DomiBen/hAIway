mod config;
mod logging;
mod models;
mod monitor;
mod proxy;
mod router;
mod state;
mod tui;
mod types;

use axum::{routing::{any, get}, Router};
use log::{info, warn};
use reqwest::Client;
use state::{AppState, Instance};
use std::{fs, sync::{atomic::AtomicUsize, Arc}};

#[tokio::main]
async fn main() {
    logging::init().expect("Could not initialize file logging");

    let config_str = fs::read_to_string("config.toml")
        .expect("Could not read config.toml");
    let config: config::Config = toml::from_str(&config_str)
        .expect("Could not parse config.toml");

    let client = Client::new();

    let instances: Vec<Arc<Instance>> = config
        .instances
        .into_iter()
        .map(|cfg| Arc::new(Instance::new(cfg)))
        .collect();

    // Query all instances concurrently for their available models
    info!("Discovering models from {} instance(s)...", instances.len());
    let tasks: Vec<_> = instances
        .iter()
        .map(|inst| {
            let inst = Arc::clone(inst);
            let client = client.clone();
            tokio::spawn(async move {
                let fetched = models::fetch_models_from(&client, &inst).await;
                let ids: Vec<&str> = fetched.iter().map(|m| m.id.as_str()).collect();
                if ids.is_empty() {
                    warn!(
                        "{} ({}) -> no models found (instance may be offline)",
                        inst.name,
                        inst.url
                    );
                } else {
                    info!("{} ({}) -> [{}]", inst.name, inst.url, ids.join(", "));
                }
                *inst.models.write().await = fetched;
            })
        })
        .collect();

    for task in tasks {
        let _ = task.await;
    }

    let state = Arc::new(AppState {
        instances,
        client,
        routing: config.routing,
        rr_counter: AtomicUsize::new(0),
    });

    monitor::spawn(Arc::clone(&state), config.monitoring.poll_interval_secs);

    let app = Router::new()
        .route("/v1/models", get(models::models_handler))
        .fallback(any(proxy::proxy_handler))
        .with_state(Arc::clone(&state));

    let addr = format!("0.0.0.0:{}", config.server.port);
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();

    // Run Axum in the background; TUI owns the terminal in the foreground.
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });

    tokio::task::spawn_blocking(move || {
        tui::run(state).expect("TUI error");
    })
    .await
    .unwrap();
}
