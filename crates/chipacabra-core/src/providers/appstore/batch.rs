//! Runs several App Store updates under one administrator prompt.
//!
//! The root runner invokes the single-app script sequentially and records a
//! small `started`/`done` protocol in an events directory. The parent polls
//! those files so the GUI still receives per-app progress and results.

use std::fs::{self, DirBuilder, OpenOptions};
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::privilege::run_admin_command;
use crate::providers::ProviderError;

use super::install::{SCRIPT, TIMEOUT, download_root, shell_quote, verify_installed_version};

/// Poll interval while waiting for the root runner.
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Script run once as root; it calls `install.sh` for each app in order.
const RUNNER: &str = r#"#!/bin/sh
set -u
if [ "$#" -lt 8 ]; then
    echo "batch runner arguments are incomplete" >&2
    exit 2
fi
events_dir="$1"
helper="$2"
download_root="$3"
mas="$4"
uid="$5"
gid="$6"
user="$7"
home="$8"
shift 8

index=0

# Stop any orphaned root runner left by an interrupted earlier batch.
self_pid=$$
ps -ax -o pid=,uid=,ppid=,args= 2>/dev/null | awk -v self="$self_pid" '
    {
        n++
        pid[n] = $1
        uid[n] = $2
        ppid[n] = $3
        line[n] = $0
        by_pid[$1] = n
    }
    END {
        current = self
        while (current in by_pid) {
            skip[current] = 1
            current = ppid[by_pid[current]]
        }
        for (i = 1; i <= n; i++) {
            if (!(pid[i] in skip) && uid[i] == 0 && line[i] ~ /chipacabra-appstore-batch-/) {
                marked[pid[i]] = 1
            }
        }
        changed = 1
        while (changed) {
            changed = 0
            for (i = 1; i <= n; i++) {
                if (!(pid[i] in skip) && !(pid[i] in marked) && (ppid[i] in marked)) {
                    marked[pid[i]] = 1
                    changed = 1
                }
            }
        }
        for (p in marked) print p
    }
' | while read -r stale_pid; do
    /bin/kill -9 "$stale_pid" 2>/dev/null || true
done

while [ "$#" -ge 2 ]; do
    adam_id="$1"
    bundle="$2"
    shift 2
    : > "$events_dir/$index.started"
    /bin/sh "$helper" "$adam_id" "$bundle" "$download_root" "$mas" \
        "$uid" "$gid" "$user" "$home" \
        >"$events_dir/$index.out" 2>"$events_dir/$index.err"
    code=$?
    printf '%s\n' "$code" > "$events_dir/$index.done.tmp"
    /bin/mv -f "$events_dir/$index.done.tmp" "$events_dir/$index.done"
    index=$((index + 1))
done
exit 0
"#;

/// One App Store update in a batch.
#[derive(Debug)]
pub(super) struct Job {
    pub(super) adam_id: u64,
    pub(super) name: String,
    pub(super) bundle: PathBuf,
    pub(super) available: String,
}

/// Progress of one item in a batch.
pub(super) enum Event {
    Started(usize),
    Finished(usize, Result<(), ProviderError>),
}

/// Temporary workspace removed when the batch finishes.
struct Workspace {
    dir: PathBuf,
}

impl Workspace {
    fn create() -> Result<Self, ProviderError> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "chipacabra-appstore-batch-{}-{nonce}",
            std::process::id()
        ));
        DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|error| unavailable(&format!("cannot create batch directory: {error}")))?;
        DirBuilder::new()
            .mode(0o700)
            .create(dir.join("events"))
            .map_err(|error| unavailable(&format!("cannot create events directory: {error}")))?;
        Ok(Self { dir })
    }

    fn helper(&self) -> PathBuf {
        self.dir.join("install-app.sh")
    }

    fn runner(&self) -> PathBuf {
        self.dir.join("run.sh")
    }

    fn events(&self) -> PathBuf {
        self.dir.join("events")
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Runs all jobs under one administrator authorisation.
pub(super) fn run<F>(
    jobs: &[Job],
    mas: &str,
    uid: &str,
    gid: &str,
    user: &str,
    home: &str,
    mut on_event: F,
) -> Result<(), ProviderError>
where
    F: FnMut(Event),
{
    if jobs.is_empty() {
        return Ok(());
    }
    let workspace = Workspace::create()?;
    write_private(&workspace.helper(), SCRIPT)?;
    write_private(&workspace.runner(), RUNNER)?;
    let events = workspace.events();
    let command_text = batch_command(&workspace, jobs, mas, uid, gid, user, home)?;
    let timeout = Duration::from_secs(
        TIMEOUT
            .as_secs()
            .saturating_mul(jobs.len().try_into().unwrap_or(u64::MAX)),
    );
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(run_admin_command(&command_text, timeout));
    });
    let outcome = wait_for_batch(jobs, &events, &receiver, &mut on_event);
    finish_unreported(jobs, &outcome.finished, &outcome.result, &mut on_event);
    Ok(())
}

/// Result of polling the root runner to completion.
struct BatchWait {
    finished: Vec<bool>,
    result: Result<Output, ProviderError>,
}

/// Builds the shell command that runs the batch as root.
fn batch_command(
    workspace: &Workspace,
    jobs: &[Job],
    mas: &str,
    uid: &str,
    gid: &str,
    user: &str,
    home: &str,
) -> Result<String, ProviderError> {
    let download = download_root()?;
    let mut args = vec![
        "/bin/sh".to_owned(),
        path_text(&workspace.runner())?,
        path_text(&workspace.events())?,
        path_text(&workspace.helper())?,
        path_text(&download)?,
        mas.to_owned(),
        uid.to_owned(),
        gid.to_owned(),
        user.to_owned(),
        home.to_owned(),
    ];
    for job in jobs {
        args.push(job.adam_id.to_string());
        args.push(path_text(&job.bundle)?);
    }
    Ok(args
        .iter()
        .map(|argument| shell_quote(argument))
        .collect::<Vec<_>>()
        .join(" "))
}

/// Polls status files while the worker thread runs the privileged command.
fn wait_for_batch<F>(
    jobs: &[Job],
    events: &Path,
    receiver: &Receiver<Result<Output, ProviderError>>,
    on_event: &mut F,
) -> BatchWait
where
    F: FnMut(Event),
{
    let mut started = vec![false; jobs.len()];
    let mut finished = vec![false; jobs.len()];
    loop {
        scan_events(jobs, events, &mut started, &mut finished, on_event);
        match receiver.try_recv() {
            Ok(result) => {
                scan_events(jobs, events, &mut started, &mut finished, on_event);
                return BatchWait { finished, result };
            }
            Err(TryRecvError::Disconnected) => {
                return BatchWait {
                    finished,
                    result: Err(unavailable("App Store batch worker stopped")),
                };
            }
            Err(TryRecvError::Empty) => {}
        }
        thread::sleep(POLL_INTERVAL);
    }
}

/// Reports errors for items the root runner did not finish.
fn finish_unreported<F>(
    jobs: &[Job],
    finished: &[bool],
    result: &Result<Output, ProviderError>,
    on_event: &mut F,
) where
    F: FnMut(Event),
{
    if finished.iter().all(|done| *done) {
        return;
    }
    let (output, timed_out) = match result {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let stderr = String::from_utf8_lossy(&output.stderr);
            let text = if stderr.trim().is_empty() {
                stdout.trim().to_owned()
            } else {
                stderr.trim().to_owned()
            };
            let text = if text.is_empty() {
                format!(
                    "App Store administrative script exited with {}",
                    output.status
                )
            } else {
                text
            };
            (text, false)
        }
        Err(ProviderError::Timeout) => (String::new(), true),
        Err(error) => (error.to_string(), false),
    };
    for (index, done) in finished.iter().enumerate() {
        if *done {
            continue;
        }
        let error = if timed_out {
            ProviderError::Timeout
        } else {
            ProviderError::CommandFailed {
                program: format!("appstore update {}", jobs[index].name),
                status: "administrator script failed".to_owned(),
                stderr: output.clone(),
            }
        };
        on_event(Event::Finished(index, Err(error)));
    }
}

/// Emits events for status files that appeared since the previous scan.
fn scan_events<F>(
    jobs: &[Job],
    events: &Path,
    started: &mut [bool],
    finished: &mut [bool],
    on_event: &mut F,
) where
    F: FnMut(Event),
{
    for (index, job) in jobs.iter().enumerate() {
        if !started[index] && events.join(format!("{index}.started")).exists() {
            started[index] = true;
            on_event(Event::Started(index));
        }
        if finished[index] {
            continue;
        }
        let done = events.join(format!("{index}.done"));
        let Ok(text) = fs::read_to_string(&done) else {
            continue;
        };
        let code = text.trim().parse::<i32>().unwrap_or(1);
        let result = if code == 0 {
            verify_installed_version(&job.bundle, &job.available)
        } else {
            let stderr = fs::read_to_string(events.join(format!("{index}.err")))
                .unwrap_or_default()
                .trim()
                .to_owned();
            let stderr = if stderr.is_empty() {
                format!("App Store update exited with status {code}")
            } else {
                stderr
            };
            Err(ProviderError::CommandFailed {
                program: format!("appstore update {}", job.name),
                status: format!("exit status: {code}"),
                stderr,
            })
        };
        finished[index] = true;
        on_event(Event::Finished(index, result));
    }
}

/// Writes a private script file.
fn write_private(path: &Path, contents: &str) -> Result<(), ProviderError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(path)
        .map_err(|error| unavailable(&format!("cannot create batch script: {error}")))?;
    file.write_all(contents.as_bytes())
        .map_err(|error| unavailable(&format!("cannot write batch script: {error}")))
}

/// Converts a path to UTF-8 for the shell command line.
fn path_text(path: &Path) -> Result<String, ProviderError> {
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| unavailable("App Store path is not UTF-8"))
}

/// Builds an unavailable-provider error.
fn unavailable(message: &str) -> ProviderError {
    ProviderError::Unavailable(message.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{Job, scan_events};
    use crate::providers::ProviderError;
    use std::fs;

    #[test]
    fn emits_started_and_finished_events_from_status_files() {
        let root =
            std::env::temp_dir().join(format!("chipacabra-appstore-events-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("events dir creates");
        let missing = root.join("Missing.app");
        let jobs = [Job {
            adam_id: 42,
            name: "Example".to_owned(),
            bundle: missing,
            available: "2.0".to_owned(),
        }];
        let mut started = [false];
        let mut finished = [false];
        fs::write(root.join("0.started"), "").expect("started marker writes");
        fs::write(root.join("0.done"), "1\n").expect("done marker writes");
        fs::write(root.join("0.err"), "installer failed\n").expect("stderr writes");
        let mut events = Vec::new();
        scan_events(
            &jobs,
            &root,
            &mut started,
            &mut finished,
            &mut |event| match event {
                super::Event::Started(index) => events.push(format!("started:{index}")),
                super::Event::Finished(index, result) => {
                    assert!(matches!(result, Err(ProviderError::CommandFailed { .. })));
                    events.push(format!("finished:{index}"));
                }
            },
        );
        assert!(started[0]);
        assert!(finished[0]);
        assert_eq!(events, ["started:0", "finished:0"]);
        fs::remove_dir_all(root).expect("events dir cleans up");
    }
}
