use super::{ElevatedJob, ElevatedOutcome, encode_utf16le, explain_msi_code};

#[test]
fn encodes_utf16le_for_powershell() {
    assert_eq!(encode_utf16le("A"), "QQA=");
}

#[test]
fn round_trips_job_and_outcome_json() {
    let job = ElevatedJob {
        program: Some("msiexec".to_owned()),
        args: vec!["/x".to_owned(), "{X}".to_owned()],
        msi: true,
        registry_key: Some(r"HKLM\Software\Vendor\App".to_owned()),
        paths: vec![r"C:\Program Files\App".to_owned()],
    };
    let text = serde_json::to_string(&job).expect("job serializes");
    let parsed: ElevatedJob = serde_json::from_str(&text).expect("job parses");
    assert_eq!(parsed.program.as_deref(), Some("msiexec"));
    let outcome: ElevatedOutcome =
        serde_json::from_str(r#"{"success":true,"code":0}"#).expect("outcome parses");
    assert!(outcome.success);
    assert_eq!(outcome.code, Some(0));
}

#[test]
fn explains_common_msi_codes() {
    assert!(explain_msi_code(1605).is_some_and(|text| text.contains("not registered")));
    assert!(explain_msi_code(9999).is_none());
}

#[cfg(windows)]
fn run_script_direct(name: &str, job: &ElevatedJob) -> ElevatedOutcome {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "chipacabra-elevate-test-{name}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temp dir creates");
    let job_path = dir.join("job.json");
    let result_path = dir.join("result.json");
    std::fs::write(&job_path, serde_json::to_vec(job).expect("job serializes"))
        .expect("job writes");
    let script = super::SCRIPT
        .replace("__JOB__", &super::ps_literal(&job_path))
        .replace("__RESULT__", &super::ps_literal(&result_path));
    let encoded = encode_utf16le(&script);
    crate::providers::process::run_command(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ],
        std::time::Duration::from_secs(30),
    )
    .expect("powershell runs");
    let text = std::fs::read_to_string(&result_path).expect("result writes");
    let outcome: ElevatedOutcome = serde_json::from_str(&text).expect("result parses");
    let _ = std::fs::remove_dir_all(&dir);
    outcome
}

#[cfg(windows)]
#[test]
fn elevated_script_ignores_stderr_when_uninstaller_succeeds() {
    let job = ElevatedJob {
        program: Some("cmd.exe".to_owned()),
        args: vec![
            "/d".to_owned(),
            "/c".to_owned(),
            "echo oops 1>&2 & exit /b 0".to_owned(),
        ],
        ..ElevatedJob::default()
    };
    let outcome = run_script_direct("stderr-zero", &job);
    assert!(
        outcome.success,
        "stderr with exit code 0 must succeed: {outcome:?}"
    );
    assert_eq!(outcome.code, Some(0));
    assert_eq!(outcome.error, "");
}

#[cfg(windows)]
#[test]
fn elevated_script_succeeds_when_registry_key_is_already_gone() {
    let job = ElevatedJob {
        program: Some("cmd.exe".to_owned()),
        args: vec!["/d".to_owned(), "/c".to_owned(), "exit /b 0".to_owned()],
        registry_key: Some(r"HKLM\SOFTWARE\chipacabra-missing-registry-key-for-test".to_owned()),
        ..ElevatedJob::default()
    };
    let outcome = run_script_direct("missing-registry-key", &job);
    assert!(
        outcome.success,
        "a missing registry key after uninstall must not fail the job: {outcome:?}"
    );
    assert_eq!(outcome.code, Some(0));
    assert_eq!(outcome.error, "");
    assert_eq!(outcome.removed_registry_keys, Vec::<String>::new());
}

#[cfg(windows)]
#[test]
fn elevated_script_reports_nonzero_exit_code_and_output() {
    let job = ElevatedJob {
        program: Some("cmd.exe".to_owned()),
        args: vec![
            "/d".to_owned(),
            "/c".to_owned(),
            "echo boom 1>&2 & exit /b 5".to_owned(),
        ],
        ..ElevatedJob::default()
    };
    let outcome = run_script_direct("stderr-error", &job);
    assert!(!outcome.success);
    assert_eq!(outcome.code, Some(5));
    assert!(outcome.error.contains("exit code 5"));
    assert!(outcome.error.contains("boom"));
}
