//! Cache and old-package cleanup inside WSL2 distributions.

use std::collections::BTreeMap;
use std::process::{Command, Output};
use std::time::Duration;

use crate::providers::ProviderError;
use crate::providers::process::{ProcessEvent, run_observed};

use super::distros::wsl2_distros;
use super::ecosystems;
use super::exec::{run_wsl, script_command};

/// Timeout for probing cleanup sources without blocking the Cleanup tab.
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for one WSL cleanup command.
const ACTION_TIMEOUT: Duration = Duration::from_mins(15);

/// Detected cleanup sources and their approximate sizes in one distribution.
#[derive(Debug, Default)]
pub(crate) struct WslCleanupProbe {
    /// Detected package managers (`apt`, `dnf`, `pacman`, `zypper`).
    pub(crate) managers: Vec<&'static str>,
    /// Detected user ecosystem tools (`npm`, `pip`, `cargo`, `gem`, `go`).
    pub(crate) tools: Vec<&'static str>,
    /// Approximate reclaimable bytes keyed by action suffix.
    pub(crate) sizes: BTreeMap<&'static str, u64>,
}

/// Root probe printing available package managers and OS cache sizes.
const ROOT_PROBE: &str = r#"for m in apt-get dnf pacman zypper; do
  command -v "$m" >/dev/null 2>&1 && printf 'manager %s\n' "$m"
done
size_line() {
  [ -e "$2" ] || return 0
  n=$(du -sk "$2" 2>/dev/null | awk '{print $1}')
  [ -n "$n" ] && printf 'size %s %s\n' "$1" "$n"
}
size_line apt.cache /var/cache/apt/archives
size_line dnf.cache /var/cache/dnf
size_line pacman.cache /var/cache/pacman/pkg
size_line zypper.cache /var/cache/zypp/packages
exit 0
"#;

/// User probe printing available ecosystem tools and user cache sizes.
const USER_PROBE: &str = r#"for tool in npm cargo gem go uv pnpm; do
  p=$(pick_bin "$tool") && printf 'tool %s\n' "$tool"
done
if [ -d "$NVM_DIR/versions/node" ]; then printf 'tool npm\n'; fi
if [ -d "${NVM_DIR:-$HOME/.nvm}/.cache" ]; then printf 'tool nvm\n'; fi
if [ -d "$HOME/.cache/uv" ]; then printf 'tool uv\n'; fi
if [ -d "$HOME/.local/share/pnpm/store" ] || [ -d "$HOME/.cache/pnpm" ]; then printf 'tool pnpm\n'; fi
p=$(pick_global_python) && printf 'tool pip\n'
size_line() {
  [ -e "$2" ] || return 0
  n=$(du -sk "$2" 2>/dev/null | awk '{print $1}')
  [ -n "$n" ] && printf 'size %s %s\n' "$1" "$n"
}
size_sum() {
  key="$1"
  shift
  total=0
  for path in "$@"; do
    [ -e "$path" ] || continue
    n=$(du -sk "$path" 2>/dev/null | awk '{print $1}')
    [ -n "$n" ] && total=$((total + n))
  done
  [ "$total" -gt 0 ] && printf 'size %s %s\n' "$key" "$total"
}
size_line npm.cache "$HOME/.npm/_cacache"
size_line npm.npx "$HOME/.npm/_npx"
size_line npm.logs "$HOME/.npm/_logs"
size_line pip.cache "$HOME/.cache/pip"
size_line nvm.cache "${NVM_DIR:-$HOME/.nvm}/.cache"
size_line uv.cache "$HOME/.cache/uv"
size_sum pnpm.store "$HOME/.local/share/pnpm/store" "$HOME/.cache/pnpm"
size_line goimports.cache "$HOME/.cache/goimports"
cargo_home="${CARGO_HOME:-$HOME/.cargo}"
size_sum cargo.cache "$cargo_home/registry/cache" "$cargo_home/registry/src"
size_sum cargo.git "$cargo_home/git/checkouts" "$cargo_home/git/db"
size_sum gem.cache "$HOME/.gem/ruby"/*/cache "$HOME/.gem/specs"
size_line go.cache "$HOME/.cache/go-build"
size_line go.modcache "${GOMODCACHE:-$HOME/go/pkg/mod}"
exit 0
"#;

/// One cleanup command executed inside a distribution.
struct ActionSpec {
    root: bool,
    script: &'static str,
    preview: &'static str,
}

/// Returns the command specification for one action suffix.
#[expect(
    clippy::too_many_lines,
    reason = "one flat table of WSL cleanup command specifications"
)]
fn action_spec(key: &str) -> Option<ActionSpec> {
    let spec = match key {
        "apt.cache" => ActionSpec {
            root: true,
            script: "exec apt-get clean",
            preview: "apt-get clean",
        },
        "apt.autoremove" => ActionSpec {
            root: true,
            script: "DEBIAN_FRONTEND=noninteractive apt-get -y autoremove --purge",
            preview: "apt-get -y autoremove --purge",
        },
        "dnf.cache" => ActionSpec {
            root: true,
            script: "exec dnf clean all",
            preview: "dnf clean all",
        },
        "dnf.autoremove" => ActionSpec {
            root: true,
            script: "exec dnf -y autoremove",
            preview: "dnf -y autoremove",
        },
        "pacman.cache" => ActionSpec {
            root: true,
            script: "exec pacman -Sc --noconfirm",
            preview: "pacman -Sc --noconfirm",
        },
        "zypper.cache" => ActionSpec {
            root: true,
            script: "exec zypper --non-interactive clean --all",
            preview: "zypper --non-interactive clean --all",
        },
        "npm.cache" => ActionSpec {
            root: false,
            script: "p=$(pick_bin npm)\n\
                     if [ -z \"$p\" ]; then\n\
                       for d in \"$NVM_DIR\"/versions/node/v*/bin/npm; do\n\
                         [ -x \"$d\" ] && p=\"$d\"\n\
                       done\n\
                     fi\n\
                     [ -n \"$p\" ] || exit 127\n\
                     exec \"$p\" cache clean --force\n",
            preview: "npm cache clean --force",
        },
        "npm.npx" => ActionSpec {
            root: false,
            script: "rm -rf -- \"$HOME/.npm/_npx\"\n",
            preview: "rm -rf ~/.npm/_npx",
        },
        "npm.logs" => ActionSpec {
            root: false,
            script: "rm -rf -- \"$HOME/.npm/_logs\"\n",
            preview: "rm -rf ~/.npm/_logs",
        },
        "nvm.cache" => ActionSpec {
            root: false,
            script: "rm -rf -- \"${NVM_DIR:-$HOME/.nvm}/.cache\"\n",
            preview: "rm -rf ~/.nvm/.cache",
        },
        "uv.cache" => ActionSpec {
            root: false,
            script: "if p=$(pick_bin uv); then\n\
                     exec \"$p\" cache clean\n\
                     fi\n\
                     rm -rf -- \"$HOME/.cache/uv\"\n",
            preview: "uv cache clean",
        },
        "pnpm.store" => ActionSpec {
            root: false,
            script: "if p=$(pick_bin pnpm); then\n\
                     exec \"$p\" store prune\n\
                     fi\n\
                     rm -rf -- \"$HOME/.local/share/pnpm/store\" \"$HOME/.cache/pnpm\"\n",
            preview: "pnpm store prune",
        },
        "goimports.cache" => ActionSpec {
            root: false,
            script: "rm -rf -- \"$HOME/.cache/goimports\"\n",
            preview: "rm -rf ~/.cache/goimports",
        },
        "pip.cache" => ActionSpec {
            root: false,
            script: "p=$(pick_global_python) || exit 127\nexec \"$p\" -m pip cache purge\n",
            preview: "python3 -m pip cache purge",
        },
        "cargo.cache" => ActionSpec {
            root: false,
            script: "home=\"${CARGO_HOME:-$HOME/.cargo}\"\n\
                     rm -rf -- \"$home/registry/cache\" \"$home/registry/src\"\n",
            preview: "rm -rf ~/.cargo/registry/cache ~/.cargo/registry/src",
        },
        "cargo.git" => ActionSpec {
            root: false,
            script: "home=\"${CARGO_HOME:-$HOME/.cargo}\"\n\
                     rm -rf -- \"$home/git/checkouts\" \"$home/git/db\"\n",
            preview: "rm -rf ~/.cargo/git/checkouts ~/.cargo/git/db",
        },
        "gem.cleanup" => ActionSpec {
            root: false,
            script: "p=$(pick_bin gem) || exit 127\nexec \"$p\" cleanup\n",
            preview: "gem cleanup",
        },
        "gem.cache" => ActionSpec {
            root: false,
            script: "for d in \"$HOME/.gem/ruby\"/*/cache; do\n\
                     [ -d \"$d\" ] && rm -rf -- \"$d\"\n\
                     done\n\
                     rm -rf -- \"$HOME/.gem/specs\"\n",
            preview: "rm -rf ~/.gem/ruby/*/cache ~/.gem/specs",
        },
        "go.cache" => ActionSpec {
            root: false,
            script: "p=$(pick_bin go) || exit 127\nexec \"$p\" clean -cache\n",
            preview: "go clean -cache",
        },
        "go.modcache" => ActionSpec {
            root: false,
            script: "p=$(pick_bin go) || exit 127\nexec \"$p\" clean -modcache\n",
            preview: "go clean -modcache",
        },
        _ => return None,
    };
    Some(spec)
}

/// Lists registered WSL2 distributions.
pub(crate) fn distros() -> Vec<String> {
    wsl2_distros()
}

/// Probes cleanup sources and their sizes inside `distro`.
pub(crate) fn probe(distro: &str) -> WslCleanupProbe {
    let mut found = WslCleanupProbe::default();
    if let Ok(output) = run_wsl(distro, &[], "sh", &["-c", ROOT_PROBE], PROBE_TIMEOUT) {
        parse_probe_output(&crate::text::decode_console(&output.stdout), &mut found);
    }
    if let Ok(Some(output)) = ecosystems::run_script(distro, USER_PROBE, PROBE_TIMEOUT) {
        parse_probe_output(&crate::text::decode_console(&output.stdout), &mut found);
    }
    found.managers.sort_unstable();
    found.managers.dedup();
    found.tools.sort_unstable();
    found.tools.dedup();
    found
}

/// Parses manager, tool and size lines from a probe script.
fn parse_probe_output(text: &str, found: &mut WslCleanupProbe) {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(kind) = parts.next() else {
            continue;
        };
        let Some(value) = parts.next() else {
            continue;
        };
        match kind {
            "manager" => {
                if let Some(manager) = known_manager(value) {
                    found.managers.push(manager);
                }
            }
            "tool" => {
                if let Some(tool) = known_tool(value) {
                    found.tools.push(tool);
                }
            }
            "size" => {
                let Some(kilobytes) = parts.next().and_then(|raw| raw.parse::<u64>().ok()) else {
                    continue;
                };
                if let Some(key) = known_size_key(value) {
                    let bytes = kilobytes.saturating_mul(1024);
                    found.sizes.insert(key, bytes);
                }
            }
            _ => {}
        }
    }
}

/// Maps a probe manager name to its stable action prefix.
fn known_manager(value: &str) -> Option<&'static str> {
    match value {
        "apt-get" => Some("apt"),
        "dnf" => Some("dnf"),
        "pacman" => Some("pacman"),
        "zypper" => Some("zypper"),
        _ => None,
    }
}

/// Maps a probe tool name to its stable action prefix.
fn known_tool(value: &str) -> Option<&'static str> {
    match value {
        "npm" => Some("npm"),
        "nvm" => Some("nvm"),
        "pip" => Some("pip"),
        "cargo" => Some("cargo"),
        "gem" => Some("gem"),
        "go" => Some("go"),
        "uv" => Some("uv"),
        "pnpm" => Some("pnpm"),
        _ => None,
    }
}

/// Maps a probe size key to its static action suffix.
fn known_size_key(value: &str) -> Option<&'static str> {
    const KEYS: [&str; 17] = [
        "apt.cache",
        "dnf.cache",
        "pacman.cache",
        "zypper.cache",
        "npm.cache",
        "npm.npx",
        "npm.logs",
        "pip.cache",
        "nvm.cache",
        "uv.cache",
        "pnpm.store",
        "goimports.cache",
        "cargo.cache",
        "cargo.git",
        "gem.cache",
        "go.cache",
        "go.modcache",
    ];
    KEYS.into_iter().find(|key| *key == value)
}

/// Returns a preview of the command for `distro` and action suffix.
pub(crate) fn preview(distro: &str, key: &str) -> Option<String> {
    let spec = action_spec(key)?;
    Some(format!("wsl.exe -d {distro} -- {}", spec.preview))
}

/// Returns the current approximate size of one cleanup target.
pub(crate) fn size(distro: &str, key: &str) -> Option<u64> {
    probe(distro).sizes.get(key).copied()
}

/// Builds the command for one action inside `distro`.
fn action_command(distro: &str, key: &str) -> Option<Command> {
    let spec = action_spec(key)?;
    if spec.root {
        Some(script_command(distro, Some("root"), spec.script))
    } else {
        Some(ecosystems::user_script_command(distro, spec.script))
    }
}

/// Runs one WSL cleanup action, streaming output lines to `on_line`.
pub(crate) fn run_action(
    distro: &str,
    key: &str,
    on_line: &mut dyn FnMut(&str),
) -> Result<Option<Output>, ProviderError> {
    let Some(command) = action_command(distro, key) else {
        return Ok(None);
    };
    let mut line_buffer = String::new();
    let output = run_observed(command, ACTION_TIMEOUT, |event| {
        if let ProcessEvent::Output { bytes } = event {
            let text = String::from_utf8_lossy(bytes);
            line_buffer.push_str(&text);
            while let Some(index) = line_buffer.find(['\n', '\r']) {
                let line = line_buffer[..index].trim().to_owned();
                line_buffer.drain(..=index);
                if !line.is_empty() {
                    on_line(&line);
                }
            }
            if line_buffer.len() > 8192 {
                on_line(line_buffer.trim());
                line_buffer.clear();
            }
        }
    })?;
    let tail = line_buffer.trim();
    if !tail.is_empty() {
        on_line(tail);
    }
    Ok(Some(output))
}

#[cfg(test)]
mod tests {
    use super::{WslCleanupProbe, known_size_key, parse_probe_output, preview};

    #[test]
    fn parses_probe_output_and_sizes() {
        let mut probe = WslCleanupProbe::default();
        parse_probe_output(
            "manager apt-get\nmanager pacman\ntool pip\ntool npm\ntool uv\ntool pnpm\nsize apt.cache 2048\nsize uv.cache 1024\nsize pnpm.store 512\nsize unknown 5\n",
            &mut probe,
        );
        assert_eq!(probe.managers, ["apt", "pacman"]);
        assert_eq!(probe.tools, ["pip", "npm", "uv", "pnpm"]);
        assert_eq!(probe.sizes.get("apt.cache"), Some(&2_097_152));
        assert_eq!(probe.sizes.get("uv.cache"), Some(&1_048_576));
        assert_eq!(probe.sizes.get("pnpm.store"), Some(&524_288));
        assert_eq!(known_size_key("unknown"), None);
    }

    #[test]
    fn previews_wsl_commands_with_the_distribution() {
        assert_eq!(
            preview("Ubuntu", "apt.cache").as_deref(),
            Some("wsl.exe -d Ubuntu -- apt-get clean")
        );
        assert_eq!(
            preview("Ubuntu", "uv.cache").as_deref(),
            Some("wsl.exe -d Ubuntu -- uv cache clean")
        );
        assert_eq!(
            preview("Ubuntu", "pnpm.store").as_deref(),
            Some("wsl.exe -d Ubuntu -- pnpm store prune")
        );
        assert_eq!(preview("Ubuntu", "missing"), None);
    }
}
