use simplelog::{ConfigBuilder, LevelFilter, WriteLogger};
use std::{
    fs::{self, OpenOptions},
    io,
};

const LOG_DIR: &str = "logs";
const LOG_FILE: &str = "logs/ai-tobahn.log";

/// Initialize process-wide file logging.
///
/// All gateway logs are written to `logs/ai-tobahn.log` so the TUI output
/// stays clean while the app is running in the terminal.
pub fn init() -> io::Result<()> {
    fs::create_dir_all(LOG_DIR)?;

    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(LOG_FILE)?;

    let config = ConfigBuilder::new().set_time_format_rfc3339().build();

    WriteLogger::init(LevelFilter::Info, config, file)
        .map_err(|e| io::Error::other(format!("Failed to initialize logger: {e}")))
}
