//! Go tools installed with `go install`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use crate::model::AppUpdate;
use crate::providers::ProviderError;
use crate::version::AppVersion;

use super::command::{
    HTTP_TIMEOUT, QUERY_TIMEOUT, UPDATE_TIMEOUT, failed, find_program, get_text, run_optional,
    run_tool,
};
use super::{EcosystemCheck, InstalledPackage, OutdatedPackage};

/// Module path and version read from `go version -m`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoBuild {
    /// Main module path.
    pub(crate) module: String,
    /// Package path passed to `go install` (the module or a command under it).
    pub(crate) package_path: String,
    /// Installed module version.
    pub(crate) version: String,
}

/// Parses `go env GOBIN GOPATH` output into bin directories.
pub(crate) fn parse_bin_dirs(text: &str) -> Vec<PathBuf> {
    let mut lines = text.lines();
    let gobin = lines.next().unwrap_or("").trim();
    let gopath = lines.next().unwrap_or("").trim();
    let mut dirs = BTreeSet::new();
    if !gobin.is_empty() {
        dirs.insert(PathBuf::from(gobin));
    }
    for entry in std::env::split_paths(gopath) {
        if entry.as_os_str().is_empty() {
            continue;
        }
        dirs.insert(entry.join("bin"));
    }
    dirs.into_iter().collect()
}

/// Reads the Go tool's binary directories on the host.
pub(crate) fn bin_dirs() -> Vec<PathBuf> {
    let Ok(Some(output)) = run_optional("go", &["env", "GOBIN", "GOPATH"], QUERY_TIMEOUT) else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    parse_bin_dirs(&crate::text::decode_console(&output.stdout))
}

/// Parses the main `path` and `mod` lines from `go version -m <binary>`.
pub(crate) fn parse_build_info(text: &str) -> Option<GoBuild> {
    let mut module: Option<String> = None;
    let mut version: Option<String> = None;
    let mut package_path: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("path\t") {
            let candidate = rest.trim();
            if valid_module_path(candidate) {
                package_path = Some(candidate.to_owned());
            }
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("mod\t") else {
            continue;
        };
        let mut fields = rest.split('\t');
        let Some(module_name) = fields.next().map(str::trim) else {
            continue;
        };
        let Some(installed) = fields.next().map(str::trim) else {
            continue;
        };
        if module.is_none()
            && valid_module_path(module_name)
            && !installed.is_empty()
            && installed != "(devel)"
            && installed.starts_with('v')
        {
            module = Some(module_name.to_owned());
            version = Some(installed.to_owned());
        }
    }
    let module = module?;
    let version = version?;
    let package_path = package_path.unwrap_or_else(|| module.clone());
    Some(GoBuild {
        module,
        package_path,
        version,
    })
}

/// Whether a Go module path is safe to put into a proxy URL and install command.
pub(crate) fn valid_module_path(module: &str) -> bool {
    !module.is_empty()
        && module.len() <= 400
        && module.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-' | '~' | '/')
        })
        && module
            .split('/')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// Escapes uppercase letters for the Go module proxy path.
pub(crate) fn escape_module_path(module: &str) -> String {
    let mut escaped = String::with_capacity(module.len());
    for character in module.chars() {
        if character.is_ascii_uppercase() {
            escaped.push('!');
            escaped.push(character.to_ascii_lowercase());
        } else {
            escaped.push(character);
        }
    }
    escaped
}

/// Parses the `@latest` document from the Go module proxy.
pub(crate) fn parse_proxy_latest(text: &str) -> Result<Option<String>, serde_json::Error> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    Ok(value
        .get("Version")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|version| !version.is_empty())
        .map(str::to_owned))
}

/// One installed Go tool binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoTool {
    /// User-facing tool name.
    pub(crate) name: String,
    /// Main module path.
    pub(crate) module: String,
    /// Package path passed to `go install`.
    pub(crate) package_path: String,
    /// Installed module version.
    pub(crate) version: String,
    /// Binary path.
    pub(crate) path: PathBuf,
}

/// Lists installed Go tools with their module metadata.
fn tools() -> Vec<GoTool> {
    let program = find_program("go");
    let dirs = bin_dirs();
    let mut tools = Vec::new();
    let mut inspected = 0usize;
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut paths: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect();
        paths.sort();
        for path in paths {
            if inspected >= 200 {
                break;
            }
            inspected += 1;
            let Some(program) = program.as_ref() else {
                break;
            };
            let path_text = path.to_string_lossy().into_owned();
            let Ok(Some(output)) = run_tool(program, &["version", "-m", &path_text], QUERY_TIMEOUT)
            else {
                continue;
            };
            if !output.status.success() {
                continue;
            }
            let Some(build) = parse_build_info(&crate::text::decode_console(&output.stdout)) else {
                continue;
            };
            let name = tool_name(&path);
            tools.push(GoTool {
                name,
                module: build.module,
                package_path: build.package_path,
                version: build.version,
                path,
            });
        }
    }
    tools.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then(left.module.cmp(&right.module))
    });
    tools
}

/// User-facing tool name from a binary path.
pub(crate) fn tool_name(path: &Path) -> String {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("go-tool");
    #[cfg(windows)]
    return name
        .strip_suffix(".exe")
        .or_else(|| name.strip_suffix(".EXE"))
        .unwrap_or(name)
        .to_owned();
    #[cfg(not(windows))]
    name.to_owned()
}

/// Entry id shared by inventory and update rows for a Go tool.
fn tool_entry_id(tool: &GoTool) -> String {
    format!(
        "go:{}:{}",
        tool.module.to_lowercase(),
        tool.name.to_lowercase()
    )
}

/// Installed Go tools on the host.
pub(crate) fn installed() -> Vec<InstalledPackage> {
    installed_tools(tools())
}

/// Converts parsed Go tools into inventory rows.
pub(crate) fn installed_tools(tools: Vec<GoTool>) -> Vec<InstalledPackage> {
    tools
        .into_iter()
        .map(|tool| InstalledPackage {
            entry_id: tool_entry_id(&tool),
            name: tool.name,
            package: tool.package_path,
            version: Some(tool.version),
            target: None,
            location: tool.path.parent().map(Path::to_path_buf),
            executable: Some(tool.path),
        })
        .collect()
}

/// Checks Go tools against the module proxy.
pub(crate) fn check() -> EcosystemCheck {
    check_tools(tools())
}

/// Checks parsed Go tools against the module proxy.
pub(crate) fn check_tools(tools: Vec<GoTool>) -> EcosystemCheck {
    let mut found = EcosystemCheck::default();
    for tool in tools {
        let url = format!(
            "https://proxy.golang.org/{}/@latest",
            escape_module_path(&tool.module)
        );
        let body = match get_text(&url, HTTP_TIMEOUT) {
            Ok(body) => body,
            Err(error) if error.contains("HTTP 404") => continue,
            Err(error) => {
                found.errors.push(ProviderError::Unavailable(format!(
                    "proxy.golang.org {}: {error}",
                    tool.module
                )));
                break;
            }
        };
        let Ok(Some(available)) = parse_proxy_latest(&body) else {
            continue;
        };
        if AppVersion::parse(&tool.version) >= AppVersion::parse(&available) {
            continue;
        }
        found.updates.push(OutdatedPackage {
            entry_id: tool_entry_id(&tool),
            name: tool.name,
            package: tool.package_path,
            installed: Some(tool.version),
            available,
            target: None,
            location: tool.path.parent().map(Path::to_path_buf),
            executable: Some(tool.path),
        });
    }
    found
}

/// Reinstalls one Go tool at the latest module version.
pub(crate) fn update(update: &AppUpdate) -> Result<(), ProviderError> {
    let module = update.package.as_str();
    if !valid_module_path(module) {
        return Err(ProviderError::Unavailable(format!(
            "go: invalid module path {module:?}"
        )));
    }
    let program = find_program("go")
        .ok_or_else(|| ProviderError::Unavailable("go is not available".to_owned()))?;
    let spec = format!("{module}@latest");
    let Some(output) = run_tool(&program, &["install", &spec], UPDATE_TIMEOUT)? else {
        return Err(ProviderError::Unavailable("go is not available".to_owned()));
    };
    if output.status.success() {
        Ok(())
    } else {
        Err(failed("go install", &output))
    }
}

/// Removes the binary of one Go tool from a Go bin directory.
pub(crate) fn uninstall(update: &AppUpdate) -> Result<(), ProviderError> {
    let path = update
        .app
        .install
        .executable
        .as_deref()
        .ok_or_else(|| ProviderError::Unavailable("go: binary path is unknown".to_owned()))?;
    let dirs = bin_dirs();
    let allowed = path
        .parent()
        .is_some_and(|parent| dirs.iter().any(|dir| dir == parent));
    if !allowed || !path.is_file() {
        return Err(ProviderError::Unavailable(format!(
            "go: refusing to remove {}",
            path.display()
        )));
    }
    std::fs::remove_file(path).map_err(|error| {
        ProviderError::Unavailable(format!("go: cannot remove {}: {error}", path.display()))
    })
}

/// Command preview for removing one Go tool binary.
pub(crate) fn uninstall_preview(update: &AppUpdate) -> Option<String> {
    update
        .app
        .install
        .executable
        .as_ref()
        .map(|path| format!("rm -f {}", path.display()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{
        escape_module_path, parse_bin_dirs, parse_build_info, parse_proxy_latest, valid_module_path,
    };

    #[test]
    fn parses_go_build_info() {
        let text = "\
/app/bin/gopls: go1.23.4
\tpath\tgolang.org/x/tools/gopls
\tmod\tgolang.org/x/tools/gopls\tv0.16.2\th1:abc
\tdep\tgolang.org/x/tools\tv0.16.2\th1:def
";
        let build = parse_build_info(text).expect("build info");
        assert_eq!(build.module, "golang.org/x/tools/gopls");
        assert_eq!(build.package_path, "golang.org/x/tools/gopls");
        assert_eq!(build.version, "v0.16.2");
        let nested = parse_build_info(
            "/root/go/bin/staticcheck: go1.25.0\n\tpath\thonnef.co/go/tools/cmd/staticcheck\n\tmod\thonnef.co/go/tools\tv0.7.0\th1:x\n",
        )
        .expect("nested package");
        assert_eq!(nested.module, "honnef.co/go/tools");
        assert_eq!(nested.package_path, "honnef.co/go/tools/cmd/staticcheck");
        assert!(parse_build_info("/x: go1.22\n\tmod\texample.com/x\t(devel)\n").is_none());
    }

    #[test]
    fn escapes_and_validates_module_paths() {
        assert_eq!(
            escape_module_path("github.com/Azure/azure-sdk-for-go"),
            "github.com/!azure/azure-sdk-for-go"
        );
        assert_eq!(
            escape_module_path("golang.org/x/tools"),
            "golang.org/x/tools"
        );
        assert!(valid_module_path("github.com/owner/tool"));
        assert!(!valid_module_path("../escape"));
        assert!(!valid_module_path("bad path"));
        assert_eq!(
            parse_proxy_latest(r#"{"Version":"v0.17.0","Time":"2024-08-01T00:00:00Z"}"#)
                .expect("json")
                .as_deref(),
            Some("v0.17.0")
        );
        assert_eq!(
            parse_bin_dirs("/usr/local/go/bin\n/home/me/go\n"),
            vec![
                PathBuf::from("/home/me/go/bin"),
                PathBuf::from("/usr/local/go/bin")
            ]
        );
    }
}
