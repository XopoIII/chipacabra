//! Go tools installed with `go install` inside WSL2 distributions.

use std::path::PathBuf;

use crate::ecosystems::command::shell_quote;
use crate::ecosystems::go as host_go;
use crate::ecosystems::{EcosystemCheck, InstalledPackage};
use crate::model::AppUpdate;
use crate::providers::ProviderError;

use super::super::exec::{CHECK_TIMEOUT, UPDATE_TIMEOUT};
use super::{failed, run_script, run_script_observed};

/// Shell script that prints metadata for every Go tool binary.
const TOOLS_SCRIPT: &str = r#"p=$(pick_bin go) || exit 127
gobin=$("$p" env GOBIN 2>/dev/null)
gopath=$("$p" env GOPATH 2>/dev/null)
add_dir() {
  dir="$1"
  [ -n "$dir" ] || return 0
  [ -d "$dir" ] || return 0
  for f in "$dir"/*; do
    [ -f "$f" ] || continue
    printf '===PATH %s\n' "$f"
    "$p" version -m "$f" 2>/dev/null || true
  done
}
if [ -n "$gobin" ]; then add_dir "$gobin"; fi
old_ifs="$IFS"
IFS=:
for gp in $gopath; do
  IFS="$old_ifs"
  add_dir "$gp/bin"
  IFS=:
done
IFS="$old_ifs"
"#;

/// Parses the marked output of the Go tools script.
pub(crate) fn parse_tools_output(text: &str) -> Vec<host_go::GoTool> {
    let mut records: Vec<(String, String)> = Vec::new();
    let mut current: Option<String> = None;
    let mut body = String::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("===PATH ") {
            if let Some(previous) = current.take() {
                records.push((previous, std::mem::take(&mut body)));
            }
            current = Some(rest.to_owned());
        } else if current.is_some() {
            body.push_str(line);
            body.push('\n');
        }
    }
    if let Some(previous) = current.take() {
        records.push((previous, body));
    }
    let mut tools = Vec::new();
    for (path_text, info) in records {
        if !path_text.starts_with('/') {
            continue;
        }
        let path = PathBuf::from(&path_text);
        let Some(build) = host_go::parse_build_info(&info) else {
            continue;
        };
        tools.push(host_go::GoTool {
            name: host_go::tool_name(&path),
            module: build.module,
            package_path: build.package_path,
            version: build.version,
            path,
        });
    }
    tools.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.module.cmp(&right.module))
            .then_with(|| left.path.cmp(&right.path))
    });
    tools.dedup_by(|later, earlier| {
        later.name == earlier.name && later.module == earlier.module && later.path == earlier.path
    });
    tools.truncate(200);
    tools
}

/// Lists installed Go tools inside `distro`.
fn tools(distro: &str) -> Result<Vec<host_go::GoTool>, ProviderError> {
    let Some(output) = run_script(distro, TOOLS_SCRIPT, CHECK_TIMEOUT)? else {
        return Ok(Vec::new());
    };
    if !output.status.success() && output.stdout.is_empty() {
        return Err(failed("go version -m", &output));
    }
    Ok(parse_tools_output(&crate::text::decode_console(
        &output.stdout,
    )))
}

/// Checks Go tools inside `distro` against the module proxy.
pub(crate) fn check(distro: &str) -> EcosystemCheck {
    match tools(distro) {
        Ok(tools) => host_go::check_tools(tools),
        Err(error) => EcosystemCheck {
            updates: Vec::new(),
            errors: vec![error],
        },
    }
}

/// Installed Go tools inside `distro`.
pub(crate) fn installed(distro: &str) -> Vec<InstalledPackage> {
    match tools(distro) {
        Ok(tools) => host_go::installed_tools(tools),
        Err(_) => Vec::new(),
    }
}

/// Reinstalls one Go tool at the latest module version, reporting progress.
pub(crate) fn update_with_progress(
    distro: &str,
    update: &AppUpdate,
    progress: crate::progress::ProgressSink<'_>,
) -> Result<(), ProviderError> {
    let module = update.package.as_str();
    if !host_go::valid_module_path(module) {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/go: invalid module path {module:?}"
        )));
    }
    let spec = format!("{module}@latest");
    let command = format!("\"$p\" install {}", shell_quote(&spec));
    let monitor = r#""${GOMODCACHE:-$HOME/go/pkg/mod}/cache/download""#;
    let body = format!(
        "p=$(pick_bin go) || exit 127\n{}",
        super::super::progress::monitored_script(monitor, &command)
    );
    let mut observer = super::super::progress::UpdateObserver::new(progress);
    let Some(output) = run_script_observed(distro, &body, UPDATE_TIMEOUT, &mut observer)? else {
        return Err(ProviderError::Unavailable(format!(
            "wsl {distro}/go: go is not available"
        )));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("go install", &output))
    }
}

/// Validates an absolute Linux binary path before removing it.
fn valid_linux_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 1024
        && path.starts_with('/')
        && !path
            .chars()
            .any(|character| matches!(character, '\0' | '\n' | '\r'))
}

/// Removes one Go tool binary inside `distro`.
pub(crate) fn uninstall(distro: &str, update: &AppUpdate) -> Result<(), ProviderError> {
    let path = update
        .app
        .install
        .executable
        .as_ref()
        .and_then(|path| path.to_str())
        .filter(|path| valid_linux_path(path))
        .ok_or_else(|| {
            ProviderError::Unavailable(format!(
                "wsl {distro}/go: binary path is unknown or invalid"
            ))
        })?;
    let body = format!("rm -f -- {}\n", shell_quote(path));
    let Some(output) = run_script(distro, &body, UPDATE_TIMEOUT)? else {
        return Ok(());
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("rm", &output))
    }
}

/// Command preview for one Go tool uninstall.
pub(crate) fn preview(update: &AppUpdate) -> Option<String> {
    update
        .app
        .install
        .executable
        .as_ref()
        .map(|path| format!("rm -f {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::parse_tools_output;

    #[test]
    fn parses_marked_go_tool_output() {
        let text = "\
===PATH /home/me/go/bin/gopls
/home/me/go/bin/gopls: go1.23.4
\tpath\tgolang.org/x/tools/gopls
\tmod\tgolang.org/x/tools/gopls\tv0.16.2\th1:abc
===PATH /home/me/go/bin/broken
/home/me/go/bin/broken: go1.23.4
";
        let tools = parse_tools_output(text);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "gopls");
        assert_eq!(tools[0].module, "golang.org/x/tools/gopls");
        assert_eq!(tools[0].package_path, "golang.org/x/tools/gopls");
        assert_eq!(tools[0].version, "v0.16.2");
    }

    #[test]
    fn keeps_nested_command_package_path() {
        let text = "\
===PATH /root/go/bin/staticcheck
/root/go/bin/staticcheck: go1.25.0
\tpath\thonnef.co/go/tools/cmd/staticcheck
\tmod\thonnef.co/go/tools\tv0.7.0\th1:abc
";
        let tools = parse_tools_output(text);
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].module, "honnef.co/go/tools");
        assert_eq!(tools[0].package_path, "honnef.co/go/tools/cmd/staticcheck");
    }
}
