//! Stopping a running update batch.

use std::path::{Path, PathBuf};

use chipacabra_core::journal::ActiveBatch;

/// Requests cancellation of the active install batch.
///
/// The in-process flag stops commands in this GUI process immediately. For an
/// elevated helper running in a separate process, a flag file in the helper's
/// job directory is written and watched by its heartbeat thread.
#[tauri::command]
pub(crate) fn cancel_install(state: tauri::State<'_, crate::AppState>) -> Result<bool, String> {
    let cancelled = state.operations.cancel_kind("install");
    if !cancelled {
        chipacabra_core::cancel::request();
    }
    request_helper_cancel()
}

/// Writes the elevated helper's cancellation flag when one is active.
pub(crate) fn request_helper_cancel() -> Result<bool, String> {
    let Some(journal) = ActiveBatch::load() else {
        return Ok(false);
    };
    if journal.kind != "install" || !journal.is_helper_active() {
        return Ok(false);
    }
    let Some(path) = cancel_flag_path(&journal) else {
        return Ok(false);
    };
    // Do not set the process-wide flag here: the GUI's own waiter command
    // must stay alive while the elevated helper handles the flag file.
    std::fs::write(&path, b"cancel\n")
        .map_err(|error| format!("cannot write cancel flag: {error}"))?;
    Ok(true)
}

/// Resolves the helper cancellation file for a journal snapshot.
fn cancel_flag_path(journal: &ActiveBatch) -> Option<PathBuf> {
    if let Some(path) = journal.cancel_path.as_deref()
        && !path.trim().is_empty()
    {
        return Some(PathBuf::from(path));
    }
    journal
        .job_path
        .as_deref()
        .filter(|path| !path.trim().is_empty())
        .map(|job_path| Path::new(job_path).with_file_name("cancel.flag"))
}

#[cfg(test)]
mod tests {
    use super::cancel_flag_path;
    use chipacabra_core::journal::ActiveBatch;

    #[test]
    fn derives_the_cancel_flag_from_the_journal() {
        let mut journal = ActiveBatch::new("install", None, 1);
        assert!(cancel_flag_path(&journal).is_none());
        let dir = std::env::temp_dir();
        let job = dir.join("job.json");
        journal.job_path = Some(job.to_string_lossy().into_owned());
        assert_eq!(cancel_flag_path(&journal), Some(dir.join("cancel.flag")));
        journal.cancel_path = Some(dir.join("custom.flag").to_string_lossy().into_owned());
        assert_eq!(cancel_flag_path(&journal), Some(dir.join("custom.flag")));
    }
}
