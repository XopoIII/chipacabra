//! Operation logs written to a file for every updating session.

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use crate::cache;

/// Appends timestamped lines to one log file under the chipacabra cache directory.
#[derive(Debug)]
pub struct OperationLog {
    path: PathBuf,
    file: File,
    started: Instant,
}

impl OperationLog {
    /// Creates a new log file in `<cache>/chipacabra/logs`.
    ///
    /// # Errors
    /// Returns the I/O error when the logs directory or file cannot be created.
    pub fn create() -> std::io::Result<Self> {
        Self::in_dir(&logs_dir())
    }

    /// Creates a log file inside `dir`.
    fn in_dir(dir: &Path) -> std::io::Result<Self> {
        std::fs::create_dir_all(dir)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let path = dir.join(format!("operations-{stamp}-{}.log", std::process::id()));
        let file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(&path)?;
        Ok(Self {
            path,
            file,
            started: Instant::now(),
        })
    }

    /// Path of the log file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Appends one line, prefixed with elapsed seconds, and flushes it.
    pub fn record(&mut self, message: &str) {
        let elapsed = self.started.elapsed().as_secs();
        let _ = writeln!(self.file, "[{elapsed:>4}s] {message}");
        let _ = self.file.flush();
    }
}

/// Directory holding operation logs.
pub fn logs_dir() -> PathBuf {
    cache::cache_dir().join("logs")
}

#[cfg(test)]
mod tests {
    use super::OperationLog;

    #[test]
    fn records_timestamped_lines_to_a_file() {
        let dir = std::env::temp_dir().join(format!("chipacabra-log-{}", std::process::id()));
        let mut log = OperationLog::in_dir(&dir).expect("log file creates");
        log.record("start Example");
        log.record("done Example");

        let path = log.path().to_path_buf();
        let text = std::fs::read_to_string(&path).expect("log file reads");
        std::fs::remove_dir_all(dir).expect("temp dir cleans up");

        assert!(text.contains("start Example"));
        assert!(text.contains("done Example"));
        assert_eq!(text.lines().count(), 2);
        assert!(path.starts_with(std::env::temp_dir()));
    }
}
