//! Command output summaries and failure diagnostics.

use std::process::Output;

use super::OUTPUT_LIMIT;

/// Counts `Removing:` lines reported by Homebrew cleanup.
pub(super) fn count_removed_lines(output: &Output) -> u64 {
    let text = format!(
        "{}\n{}",
        crate::text::decode_console(&output.stdout),
        crate::text::decode_console(&output.stderr)
    );
    text.lines()
        .filter(|line| line.trim_start().starts_with("Removing:"))
        .count()
        .try_into()
        .unwrap_or(u64::MAX)
}

/// Joins stdout and stderr, keeping the tail within the output limit.
pub(super) fn output_summary(output: &Output) -> String {
    let stdout = crate::text::decode_console(&output.stdout);
    let stderr = crate::text::decode_console(&output.stderr);
    let mut text = String::new();
    let stdout = stdout.trim();
    let stderr = stderr.trim();
    if !stdout.is_empty() {
        text.push_str(stdout);
    }
    if !stderr.is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(stderr);
    }
    truncate_tail(&text, OUTPUT_LIMIT)
}

/// Builds a concise error message for the UI, preferring stderr.
pub(super) fn concise_failure_text(output: &Output) -> String {
    let stderr = crate::text::decode_console(&output.stderr);
    let stderr_lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if !stderr_lines.is_empty() {
        let start = stderr_lines.len().saturating_sub(8);
        return truncate_tail(&stderr_lines[start..].join("\n"), 1200);
    }
    let stdout = crate::text::decode_console(&output.stdout);
    let meaningful: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with("Removing:")
                && !line.starts_with("==>")
                && !line.starts_with("Disabling:")
        })
        .collect();
    if !meaningful.is_empty() {
        let start = meaningful.len().saturating_sub(8);
        return truncate_tail(&meaningful[start..].join("\n"), 1200);
    }
    let last: Vec<&str> = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    let start = last.len().saturating_sub(4);
    truncate_tail(&last[start..].join("\n"), 600)
}

/// Keeps at most `limit` characters from the end of `text`.
pub(super) fn truncate_tail(text: &str, limit: usize) -> String {
    let count = text.chars().count();
    if count <= limit {
        return text.to_owned();
    }
    let skip = count.saturating_sub(limit);
    let tail: String = text.chars().skip(skip).collect();
    format!("…{tail}")
}
