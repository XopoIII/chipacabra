//! Stopping a running update batch.

use std::path::{Path, PathBuf};

use chipacabra_core::journal::ActiveBatch;

/// Requests cancellation of the active install batch.
///
/// The in-process flag stops commands in this GUI process immediately. For an
/// elevated helper running in a separate process, a flag file in the helper's
/// job directory is written and watched by its heartbeat thread.
#[tauri::command]
pub(crate) fn cancel_install() -> Result<bool, String> {
    let Some(journal) = ActiveBatch::load() else {
        chipacabra_core::cancel::request();
        return Ok(false);
    };
    if journal.kind != "install" {
        return Ok(false);
    }
    let Some(path) = cancel_flag_path(&journal) else {
        // A local in-process install has no helper flag file.
        chipacabra_core::cancel::request();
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
        journal.job_path = Some(r"C:\tmp\job.json".to_owned());
        assert_eq!(
            cancel_flag_path(&journal),
            Some(std::path::PathBuf::from(r"C:\tmp\cancel.flag"))
        );
        journal.cancel_path = Some(r"C:\tmp\custom.flag".to_owned());
        assert_eq!(
            cancel_flag_path(&journal),
            Some(std::path::PathBuf::from(r"C:\tmp\custom.flag"))
        );
    }
}
