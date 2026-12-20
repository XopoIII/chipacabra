use super::{parse_run_values, plist_program, run_executable, task_command, task_executable};

#[test]
fn reads_launchd_program_arguments() {
    let xml = br#"<?xml version="1.0" encoding="UTF-8"?>
    <plist version="1.0"><dict>
      <key>Label</key><string>com.example.agent</string>
      <key>ProgramArguments</key>
      <array><string>/Applications/Gone.app/Contents/MacOS/run</string></array>
    </dict></plist>"#;
    let (label, program) = plist_program(xml).expect("plist parses");
    assert_eq!(label.as_deref(), Some("com.example.agent"));
    assert_eq!(
        program,
        std::path::PathBuf::from("/Applications/Gone.app/Contents/MacOS/run")
    );
    assert!(plist_program(b"not a plist").is_none());
}

#[test]
fn reads_task_commands_and_expands_variables() {
    let xml = r#"<Task><Actions><Exec><Command>"C:\Program\Gone.exe" --silent</Command></Exec></Actions></Task>"#;
    let command = task_command(xml).expect("command");
    let exe = task_executable(&command, &|name| {
        (name.eq_ignore_ascii_case("ProgramFiles")).then(|| "C:\\Program".to_owned())
    })
    .expect("executable");
    assert_eq!(exe, std::path::PathBuf::from("C:\\Program\\Gone.exe"));
    let variable = task_executable("%PROGRAMFILES%\\Gone.exe", &|name| {
        (name.eq_ignore_ascii_case("ProgramFiles")).then(|| "C:\\Program".to_owned())
    })
    .expect("expanded executable");
    assert_eq!(variable, std::path::PathBuf::from("C:\\Program\\Gone.exe"));
}

#[test]
fn parses_run_values_and_executables() {
    let text = "\
HKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Run
GoneApp    REG_SZ    \"C:\\Program Files\\Gone\\gone.exe\" --minimized
EnvApp     REG_EXPAND_SZ    %LOCALAPPDATA%\\App\\app.exe
Number     REG_DWORD    0x1
";
    let values = parse_run_values(text);
    assert_eq!(values.len(), 2);
    assert_eq!(values[0].0, "GoneApp");
    assert_eq!(
        run_executable(&values[0].1),
        Some(std::path::PathBuf::from(
            "C:\\Program Files\\Gone\\gone.exe"
        ))
    );
    assert!(run_executable("\"C:\\A B\\x.exe\" /x").is_some());
    assert!(run_executable("%LOCALAPPDATA%\\app.exe").is_none());
    assert!(run_executable("notepad.exe").is_none());
}
