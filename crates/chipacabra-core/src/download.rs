//! Streaming HTTP downloads with transfer-rate reporting.

use std::io::Read as _;
use std::time::{Duration, Instant};

use crate::progress::{DownloadSample, SpeedTracker};

/// How often progress callbacks are emitted while downloading.
const REPORT_INTERVAL: Duration = Duration::from_millis(150);

/// Size of one streaming read.
const CHUNK: usize = 64 * 1024;

/// Reads `body` into memory, reporting transfer samples while chunks arrive.
///
/// `limit` bounds the response size; zero or negative values are treated as
/// one byte to keep the limit check meaningful.
///
/// # Errors
/// Returns the read/limit error description when the body cannot be read.
pub fn read_body_with_progress(
    body: &mut ureq::Body,
    limit: u64,
    on_progress: &mut dyn FnMut(DownloadSample),
) -> Result<Vec<u8>, String> {
    let total = body.content_length();
    let mut reader = body.with_config().limit(limit.max(1)).reader();
    let mut bytes = vec![0u8; CHUNK];
    let mut output = Vec::new();
    let started = Instant::now();
    let mut tracker = SpeedTracker::new(Duration::from_secs(2));
    let mut last_report = Instant::now();
    loop {
        let read = reader.read(&mut bytes).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        output.extend_from_slice(&bytes[..read]);
        let downloaded = output.len() as u64;
        let rate = tracker.record(started.elapsed(), downloaded);
        if last_report.elapsed() >= REPORT_INTERVAL {
            on_progress(DownloadSample {
                downloaded,
                total,
                bytes_per_second: rate,
            });
            last_report = Instant::now();
        }
    }
    let downloaded = output.len() as u64;
    let rate = tracker.record(started.elapsed(), downloaded);
    on_progress(DownloadSample {
        downloaded,
        total,
        bytes_per_second: rate,
    });
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::read_body_with_progress;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::thread;

    #[test]
    fn reads_body_and_reports_total() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
        let address = listener.local_addr().expect("address");
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request = [0u8; 1024];
            let _ = stream.read(&mut request);
            let body = b"hello world";
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).expect("head");
            stream.write_all(body).expect("body");
        });
        let agent = ureq::Agent::new_with_config(ureq::Agent::config_builder().build());
        let mut response = agent
            .get(&format!("http://{address}/file"))
            .call()
            .expect("request");
        let mut samples = Vec::new();
        let bytes = read_body_with_progress(response.body_mut(), 1024, &mut |sample| {
            samples.push(sample);
        })
        .expect("download");
        server.join().expect("server");
        assert_eq!(bytes, b"hello world");
        let last = samples.last().expect("sample");
        assert_eq!(last.downloaded, 11);
        assert_eq!(last.total, Some(11));
    }
}
