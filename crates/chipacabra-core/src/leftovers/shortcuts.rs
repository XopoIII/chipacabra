//! Broken Windows `.lnk` shortcuts.

use super::{Leftover, LeftoverOutcome};

/// Returns broken shortcuts on Windows; empty elsewhere.
pub(crate) fn scan() -> Vec<Leftover> {
    #[cfg(windows)]
    {
        scan_windows()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Deletes one broken shortcut by id.
pub(crate) fn clean(id: &str) -> Result<LeftoverOutcome, String> {
    let item = scan()
        .into_iter()
        .find(|item| item.id == id)
        .ok_or_else(|| "leftover was not found; refresh the list".to_owned())?;
    let Some(path) = item.path else {
        return Err("leftover has no path".to_owned());
    };
    let result = if super::quarantine_remove(&item.name, &path).is_ok() {
        Ok(())
    } else {
        std::fs::remove_file(&path)
    };
    match result {
        Ok(()) => Ok(LeftoverOutcome {
            name: item.name,
            removed_paths: vec![path],
            removed_registry_keys: Vec::new(),
            removed_packages: Vec::new(),
            notes: Vec::new(),
            warnings: Vec::new(),
        }),
        Err(error) => Err(format!("cannot remove {}: {error}", path.display())),
    }
}

/// Lists `.lnk` files and their resolved targets through the Windows Shell.
#[cfg(windows)]
const SCRIPT: &str = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$dirs = @(
  (Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'),
  (Join-Path $env:PROGRAMDATA 'Microsoft\Windows\Start Menu\Programs'),
  (Join-Path $env:USERPROFILE 'Desktop'),
  (Join-Path $env:PUBLIC 'Desktop')
)
$shell = New-Object -ComObject WScript.Shell
foreach ($dir in $dirs) {
  if (-not (Test-Path -LiteralPath $dir)) { continue }
  Get-ChildItem -LiteralPath $dir -Recurse -Filter *.lnk -ErrorAction SilentlyContinue | ForEach-Object {
    try {
      $target = $shell.CreateShortcut($_.FullName).TargetPath
      if ($target) { Write-Output ($_.FullName + "`t" + $target) }
    } catch {}
  }
}
"#;

/// Queries PowerShell for shortcuts and keeps those with a missing target.
#[cfg(windows)]
fn scan_windows() -> Vec<Leftover> {
    use std::time::Duration;

    let output = crate::providers::process::run_command(
        "powershell.exe",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            SCRIPT,
        ],
        Duration::from_secs(30),
    );
    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    parse_shortcuts(&decode_output(&output.stdout))
}

/// Parses `shortcut<TAB>target` rows and keeps targets that no longer exist.
#[cfg(any(windows, test))]
fn parse_shortcuts(text: &str) -> Vec<Leftover> {
    use std::path::{Path, PathBuf};

    use super::LeftoverKind;

    let mut items = Vec::new();
    for line in text.lines() {
        let Some((path, target)) = line.split_once('\t') else {
            continue;
        };
        let path = path.trim();
        let target = target.trim();
        if path.is_empty() || target.is_empty() {
            continue;
        }
        let lower_target = target.to_ascii_lowercase();
        if lower_target.starts_with("shell:") || lower_target.starts_with("::{") {
            continue;
        }
        if Path::new(target).exists() {
            continue;
        }
        let path_buf = PathBuf::from(path);
        let name = path_buf
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(path)
            .to_owned();
        let detail = format!("{path} → {target} (target missing)");
        let reason = format!("The shortcut points to a missing target: {target}");
        items.push(Leftover {
            id: format!("shortcut:{}", path.to_lowercase()),
            kind: LeftoverKind::BrokenShortcut,
            name,
            detail: detail.clone(),
            path: Some(path_buf),
            reason: reason.clone(),
            size_bytes: std::fs::symlink_metadata(path).map_or(0, |meta| meta.len()),
            risk: super::LeftoverRisk::Safe,
            detail_message: Some(
                crate::i18n::TextMessage::new("leftover.detail.shortcut", detail)
                    .with_param("path", path)
                    .with_param("target", target),
            ),
            reason_message: Some(
                crate::i18n::TextMessage::new("leftover.reason.shortcut", reason)
                    .with_param("target", target),
            ),
        });
    }
    items.sort_by(|left, right| left.id.cmp(&right.id));
    items
}

/// Decodes PowerShell output, handling UTF-16LE with or without a BOM.
#[cfg(any(windows, test))]
fn decode_output(bytes: &[u8]) -> String {
    let utf16 =
        bytes.starts_with(&[0xFF, 0xFE]) || (bytes.len() >= 4 && bytes[1] == 0 && bytes[3] == 0);
    if utf16 {
        let start = if bytes.starts_with(&[0xFF, 0xFE]) {
            2
        } else {
            0
        };
        let units: Vec<u16> = bytes[start..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|chunk| u16::from_le_bytes(*chunk))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    crate::text::decode_console(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{decode_output, parse_shortcuts};

    #[test]
    fn keeps_only_shortcuts_whose_target_is_missing() {
        let pid = std::process::id();
        let dir = std::env::temp_dir();
        let missing_target = dir.join(format!("chipacabra-missing-target-{pid}.exe"));
        let missing_link = dir.join(format!("Gone-{pid}.lnk"));
        let ok_link = dir.join(format!("Ok-{pid}.lnk"));
        let shell_link = dir.join(format!("Shell-{pid}.lnk"));
        let empty_link = dir.join(format!("Empty-{pid}.lnk"));
        let existing = env!("CARGO_MANIFEST_DIR");
        let text = format!(
            "{}\t{}\n{}\t{}\n{}\tshell:AppsFolder\\\\foo\n{}\t\nbroken\n",
            missing_link.display(),
            missing_target.display(),
            ok_link.display(),
            existing,
            shell_link.display(),
            empty_link.display(),
        );
        let items = parse_shortcuts(&text);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, format!("Gone-{pid}"));
        assert_eq!(
            items[0].id,
            format!(
                "shortcut:{}",
                missing_link.display().to_string().to_lowercase()
            )
        );
        assert!(items[0].detail.contains("target missing"));
        assert_eq!(items[0].path.as_deref(), Some(missing_link.as_path()));
    }

    #[test]
    fn decodes_utf8_and_utf16le_output() {
        assert_eq!(decode_output("a\tb".as_bytes()), "a\tb");
        let mut utf16 = vec![0xFF, 0xFE];
        for unit in "ok".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_output(&utf16), "ok");
        let mut bare = Vec::new();
        for unit in "hi".encode_utf16() {
            bare.extend_from_slice(&unit.to_le_bytes());
        }
        assert_eq!(decode_output(&bare), "hi");
    }
}
