use crate::state::Instance;
use chrono::{DateTime, Local, NaiveDate};
use csv::Writer;
use log::{error, info};
use std::fs::{self, File, OpenOptions};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// Event types for usage logging.
#[derive(Debug, Clone, Copy)]
pub enum EventType {
    RequestStart,
    RequestComplete,
    PeriodicSnapshot,
}

impl EventType {
    fn as_str(&self) -> &str {
        match self {
            EventType::RequestStart => "request_start",
            EventType::RequestComplete => "request_complete",
            EventType::PeriodicSnapshot => "periodic_snapshot",
        }
    }
}

/// A single log entry to be written to CSV.
#[derive(Debug)]
pub struct LogEntry {
    pub timestamp: DateTime<Local>,
    pub event_type: EventType,
    pub instance_name: String,
    pub request_id: Option<Uuid>,
    pub path: Option<String>,
    pub method: Option<String>,
    pub routing_strategy: Option<String>,
    pub routing_classification: Option<String>,
    pub active_requests: usize,
    pub total_requests: usize,
    pub cpu_pct: Option<f32>,
    pub ram_free_mb: Option<u64>,
    pub ram_total_mb: Option<u64>,
    pub gpu_utilization_pct: Option<f32>,
    pub gpu_model_name: Option<String>,
    pub load_avg_1m: Option<f32>,
    pub load_avg_5m: Option<f32>,
    pub load_avg_15m: Option<f32>,
}

struct CsvWriterState {
    writer: Writer<BufWriter<File>>,
    current_date: NaiveDate,
}

/// Manages CSV-based usage logging with date-based rotation.
pub struct UsageLogger {
    log_dir: PathBuf,
    state: Mutex<CsvWriterState>,
}

impl UsageLogger {
    /// Creates a new UsageLogger and initializes the CSV file for today.
    pub fn new<P: AsRef<Path>>(log_dir: P) -> Result<Arc<Self>, String> {
        let log_dir = log_dir.as_ref().to_path_buf();

        // Create the log directory if it doesn't exist
        fs::create_dir_all(&log_dir)
            .map_err(|e| format!("Failed to create log directory {:?}: {}", log_dir, e))?;

        let current_date = Local::now().date_naive();
        let writer = Self::create_writer(&log_dir, current_date)?;

        Ok(Arc::new(Self {
            log_dir,
            state: Mutex::new(CsvWriterState {
                writer,
                current_date,
            }),
        }))
    }

    /// Creates a CSV writer for the given date, including headers.
    fn create_writer(log_dir: &Path, date: NaiveDate) -> Result<Writer<BufWriter<File>>, String> {
        let filename = format!("metrics-{}.csv", date.format("%Y-%m-%d"));
        let file_path = log_dir.join(&filename);

        let file_exists = file_path.exists();

        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file_path)
            .map_err(|e| format!("Failed to open log file {:?}: {}", file_path, e))?;

        let mut writer = csv::WriterBuilder::new()
            .has_headers(!file_exists)
            .from_writer(BufWriter::new(file));

        // Write header if this is a new file
        if !file_exists {
            writer
                .write_record(&[
                    "timestamp",
                    "event_type",
                    "instance_name",
                    "request_id",
                    "path",
                    "method",
                    "routing_strategy",
                    "routing_classification",
                    "active_requests",
                    "total_requests",
                    "cpu_pct",
                    "ram_free_mb",
                    "ram_total_mb",
                    "gpu_utilization_pct",
                    "gpu_model_name",
                    "load_avg_1m",
                    "load_avg_5m",
                    "load_avg_15m",
                ])
                .map_err(|e| format!("Failed to write CSV header: {}", e))?;

            info!("Created new usage log file: {:?}", file_path);
        }

        Ok(writer)
    }

    /// Checks if date has changed and rotates the log file if necessary.
    fn check_rotation(&self, state: &mut CsvWriterState) -> Result<(), String> {
        let now_date = Local::now().date_naive();

        if now_date != state.current_date {
            // Flush and close the current writer
            state
                .writer
                .flush()
                .map_err(|e| format!("Failed to flush CSV writer before rotation: {}", e))?;

            // Create new writer for the new date
            state.writer = Self::create_writer(&self.log_dir, now_date)?;
            state.current_date = now_date;

            info!(
                "Rotated usage log to new date: {}",
                now_date.format("%Y-%m-%d")
            );
        }

        Ok(())
    }

    /// Writes a log entry to the CSV file.
    fn write_entry(&self, entry: LogEntry) {
        let mut state = match self.state.lock() {
            Ok(s) => s,
            Err(e) => {
                error!("Failed to acquire lock for usage logger: {}", e);
                return;
            }
        };

        // Check if we need to rotate to a new file
        if let Err(e) = self.check_rotation(&mut state) {
            error!("Failed to rotate usage log: {}", e);
            return;
        }

        // Write the record
        let result = state.writer.write_record(&[
            entry.timestamp.to_rfc3339(),
            entry.event_type.as_str().to_string(),
            entry.instance_name,
            entry.request_id.map_or(String::new(), |id| id.to_string()),
            entry.path.unwrap_or_default(),
            entry.method.unwrap_or_default(),
            entry.routing_strategy.unwrap_or_default(),
            entry.routing_classification.unwrap_or_default(),
            entry.active_requests.to_string(),
            entry.total_requests.to_string(),
            entry.cpu_pct.map_or(String::new(), |v| format!("{:.2}", v)),
            entry
                .ram_free_mb
                .map_or(String::new(), |v| format!("{:.2}", v)),
            entry
                .ram_total_mb
                .map_or(String::new(), |v| format!("{:.2}", v)),
            entry
                .gpu_utilization_pct
                .map_or(String::new(), |v| format!("{:.2}", v)),
            entry.gpu_model_name.unwrap_or_default(),
            entry
                .load_avg_1m
                .map_or(String::new(), |v| format!("{:.2}", v)),
            entry
                .load_avg_5m
                .map_or(String::new(), |v| format!("{:.2}", v)),
            entry
                .load_avg_15m
                .map_or(String::new(), |v| format!("{:.2}", v)),
        ]);

        if let Err(e) = result {
            error!("Failed to write usage log entry: {}", e);
            return;
        }

        // Flush periodically to ensure data is written
        if let Err(e) = state.writer.flush() {
            error!("Failed to flush usage log: {}", e);
        }
    }

    /// Logs a request start event.
    pub fn log_request_start(
        &self,
        request_id: Uuid,
        path: String,
        method: String,
        instance: &Instance,
        routing_strategy: String,
        routing_classification: Option<String>,
    ) {
        let metrics = instance.metrics.lock().ok().and_then(|m| m.clone());
        let total_requests = instance
            .total_requests
            .load(std::sync::atomic::Ordering::Relaxed);

        self.write_entry(LogEntry {
            timestamp: Local::now(),
            event_type: EventType::RequestStart,
            instance_name: instance.name.clone(),
            request_id: Some(request_id),
            path: Some(path),
            method: Some(method),
            routing_strategy: Some(routing_strategy),
            routing_classification,
            active_requests: instance
                .active_requests
                .load(std::sync::atomic::Ordering::Relaxed),
            total_requests,
            cpu_pct: metrics.as_ref().map(|m| m.cpu_pct),
            ram_free_mb: metrics.as_ref().map(|m| m.ram_free_mb),
            ram_total_mb: metrics.as_ref().map(|m| m.ram_total_mb),
            gpu_utilization_pct: metrics.as_ref().map(|m| m.gpu_utilization_pct),
            gpu_model_name: metrics.as_ref().map(|m| m.gpu_model_name.clone()),
            load_avg_1m: metrics.as_ref().map(|m| m.load_average_1m),
            load_avg_5m: metrics.as_ref().map(|m| m.load_average_5m),
            load_avg_15m: metrics.as_ref().map(|m| m.load_average_15m),
        });
    }

    /// Logs a request complete event.
    pub fn log_request_complete(&self, request_id: Uuid, instance: &Instance) {
        let metrics = instance.metrics.lock().ok().and_then(|m| m.clone());
        let total_requests = instance
            .total_requests
            .load(std::sync::atomic::Ordering::Relaxed);

        self.write_entry(LogEntry {
            timestamp: Local::now(),
            event_type: EventType::RequestComplete,
            instance_name: instance.name.clone(),
            request_id: Some(request_id),
            path: None,
            method: None,
            routing_strategy: None,
            routing_classification: None,
            active_requests: instance
                .active_requests
                .load(std::sync::atomic::Ordering::Relaxed),
            total_requests,
            cpu_pct: metrics.as_ref().map(|m| m.cpu_pct),
            ram_free_mb: metrics.as_ref().map(|m| m.ram_free_mb),
            ram_total_mb: metrics.as_ref().map(|m| m.ram_total_mb),
            gpu_utilization_pct: metrics.as_ref().map(|m| m.gpu_utilization_pct),
            gpu_model_name: metrics.as_ref().map(|m| m.gpu_model_name.clone()),
            load_avg_1m: metrics.as_ref().map(|m| m.load_average_1m),
            load_avg_5m: metrics.as_ref().map(|m| m.load_average_5m),
            load_avg_15m: metrics.as_ref().map(|m| m.load_average_15m),
        });
    }

    /// Logs a periodic snapshot for all instances.
    pub fn log_periodic_snapshot(&self, instances: &[Arc<Instance>]) {
        for instance in instances {
            let metrics = instance.metrics.lock().ok().and_then(|m| m.clone());
            let total_requests = instance
                .total_requests
                .load(std::sync::atomic::Ordering::Relaxed);

            self.write_entry(LogEntry {
                timestamp: Local::now(),
                event_type: EventType::PeriodicSnapshot,
                instance_name: instance.name.clone(),
                request_id: None,
                path: None,
                method: None,
                routing_strategy: None,
                routing_classification: None,
                active_requests: instance
                    .active_requests
                    .load(std::sync::atomic::Ordering::Relaxed),
                total_requests,
                cpu_pct: metrics.as_ref().map(|m| m.cpu_pct),
                ram_free_mb: metrics.as_ref().map(|m| m.ram_free_mb),
                ram_total_mb: metrics.as_ref().map(|m| m.ram_total_mb),
                gpu_utilization_pct: metrics.as_ref().map(|m| m.gpu_utilization_pct),
                gpu_model_name: metrics.as_ref().map(|m| m.gpu_model_name.clone()),
                load_avg_1m: metrics.as_ref().map(|m| m.load_average_1m),
                load_avg_5m: metrics.as_ref().map(|m| m.load_average_5m),
                load_avg_15m: metrics.as_ref().map(|m| m.load_average_15m),
            });
        }
    }
}
