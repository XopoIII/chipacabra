//! Pure planning for uninstall commands and leftover-name matching.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use super::UninstallError;
use crate::model::InstalledApp;
use crate::providers::process::split_args;

/// A command line that removes an application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPlan {
    /// Program to execute.
    pub program: String,
    /// Arguments passed to it.
    pub args: Vec<String>,
}

impl CommandPlan {
    /// Command line as shown in outcomes and logs.
    pub fn display(&self) -> String {
        if self.args.is_empty() {
            self.program.clone()
        } else {
            format!("{} {}", self.program, self.args.join(" "))
        }
    }
}

/// Builds the PowerShell command that removes an AppX/MSIX package for the
/// current user.
///
/// Single quotes in the family name are doubled so the pipeline stays inside
/// one PowerShell string literal.
pub fn appx_command(family: &str) -> String {
    let escaped = family.replace('\'', "''");
    format!(
        r#"powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command "Get-AppxPackage -PackageFamilyName '{escaped}' | Remove-AppxPackage""#
    )
}

/// Builds the uninstall command for an application, when it has one.
///
/// `QuietUninstallString` wins; an MSI product code becomes
/// `msiexec /x <code> /qn /norestart`; otherwise `UninstallString` is adapted
/// with silent flags for known installer families (Inno Setup, NSIS, MSI).
pub fn plan_command(app: &InstalledApp) -> Result<Option<CommandPlan>, UninstallError> {
    let Some(info) = &app.uninstall else {
        return Ok(None);
    };
    if let Some(quiet) = info.quiet_command.as_deref() {
        let plan = parse_command(quiet)?;
        return Ok(Some(adapt_command(plan, info.product_code.as_deref())));
    }
    if let Some(code) = info.product_code.as_deref() {
        return Ok(Some(msiexec_plan(code)));
    }
    if !info.command.trim().is_empty() {
        let plan = parse_command(&info.command)?;
        return Ok(Some(adapt_command(plan, None)));
    }
    Ok(None)
}

/// Parses a command line with Windows quoting rules.
fn parse_command(command: &str) -> Result<CommandPlan, UninstallError> {
    let mut parts = split_args(command).into_iter();
    let program = parts
        .next()
        .filter(|program| !program.trim().is_empty())
        .ok_or_else(|| UninstallError::InvalidCommand(command.to_owned()))?;
    Ok(CommandPlan {
        program,
        args: parts.collect(),
    })
}

/// The silent MSI removal command.
fn msiexec_plan(product_code: &str) -> CommandPlan {
    CommandPlan {
        program: "msiexec".to_owned(),
        args: vec![
            "/x".to_owned(),
            product_code.to_owned(),
            "/qn".to_owned(),
            "/norestart".to_owned(),
        ],
    }
}

/// Adapts a parsed command line to an unattended removal where possible.
fn adapt_command(mut plan: CommandPlan, product_code: Option<&str>) -> CommandPlan {
    let file_name = plan
        .program
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&plan.program)
        .to_ascii_lowercase();

    if file_name == "msiexec" || file_name == "msiexec.exe" {
        if let Some(code) = product_code
            .map(str::to_owned)
            .or_else(|| msi_product_code(&plan.args))
        {
            return msiexec_plan(&code);
        }
        let args = plan
            .args
            .iter()
            .map(|arg| {
                if arg.eq_ignore_ascii_case("/i") {
                    "/x".to_owned()
                } else {
                    arg.clone()
                }
            })
            .collect();
        plan.args = args;
        "msiexec".clone_into(&mut plan.program);
        push_flag(&mut plan.args, "/qn");
        push_flag(&mut plan.args, "/norestart");
        return plan;
    }

    if is_inno(&file_name) {
        for flag in ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"] {
            push_flag(&mut plan.args, flag);
        }
    } else if file_name.starts_with("uninstall") {
        push_flag(&mut plan.args, "/S");
    }
    plan
}

/// Extracts a product code from `msiexec /I{code}` or `/I {code}` arguments.
fn msi_product_code(args: &[String]) -> Option<String> {
    for (index, arg) in args.iter().enumerate() {
        let lower = arg.to_ascii_lowercase();
        let Some(rest) = lower
            .strip_prefix("/i")
            .or_else(|| lower.strip_prefix("/x"))
        else {
            continue;
        };
        let code = if rest.is_empty() {
            args.get(index + 1).map(String::as_str)?
        } else {
            &arg[2..]
        };
        let code = code.trim_matches('"').trim();
        if !code.is_empty() {
            return Some(code.to_owned());
        }
    }
    None
}

/// Appends a flag unless it is already present, ignoring case.
fn push_flag(args: &mut Vec<String>, flag: &str) {
    if !args.iter().any(|arg| arg.eq_ignore_ascii_case(flag)) {
        args.push(flag.to_owned());
    }
}

/// Inno Setup uninstallers are named `unins000.exe`, `unins001.exe`, ...
fn is_inno(file_name: &str) -> bool {
    file_name
        .strip_prefix("unins")
        .and_then(|rest| rest.strip_suffix(".exe"))
        .is_some_and(|digits| !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
}

/// Whether an install location is strictly inside one of the safe roots.
///
/// Roots themselves (for example `Program Files`) and paths elsewhere are
/// never removed, so a broken registry entry cannot delete unrelated data.
pub fn is_safe_install_location(path: &Path, roots: &[PathBuf]) -> bool {
    if path
        .components()
        .any(|component| matches!(component, Component::ParentDir))
        || path
            .to_string_lossy()
            .split(['/', '\\'])
            .any(|component| component == "..")
    {
        return false;
    }
    let path_text = normalize_path(path);
    if path_text.is_empty() {
        return false;
    }
    roots.iter().any(|root| {
        let root_text = normalize_path(root);
        !root_text.is_empty()
            && path_text.len() > root_text.len() + 1
            && path_text.starts_with(&root_text)
            && path_text[root_text.len()..].starts_with('/')
    })
}

/// Lowercases, normalizes separators and drops a trailing slash.
fn normalize_path(path: &Path) -> String {
    let mut text = path.to_string_lossy().replace('\\', "/").to_lowercase();
    while text.len() > 1 && text.ends_with('/') {
        text.pop();
    }
    text
}

/// Compact lowercase tokens used to recognize leftovers by name.
///
/// Includes the full compact name, the first word and the first two words, so
/// `7-Zip 26.02 (x64)` produces `7zip2602x64`, `7zip` and lets temp folders
/// like `7zip-setup.tmp` match while short names stay conservative.
pub fn name_candidates(app_name: &str) -> Vec<String> {
    let words: Vec<String> = app_name
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect();
    let mut candidates = BTreeSet::new();
    let full = compact(app_name);
    if full.len() >= 3 {
        candidates.insert(full);
    }
    if let Some(first) = words.first()
        && first.len() >= 3
        && first.chars().any(char::is_alphabetic)
    {
        candidates.insert(first.clone());
    }
    if let (Some(first), Some(second)) = (words.first(), words.get(1)) {
        let two = format!("{first}{second}");
        if two.len() >= 3 && two != *first && two != compact(app_name) {
            candidates.insert(two);
        }
    }
    candidates.into_iter().collect()
}

/// Whether a temp entry name belongs to an application.
pub fn temp_entry_matches(entry_name: &str, candidates: &[String]) -> bool {
    let entry = compact(entry_name);
    if entry.is_empty() {
        return false;
    }
    candidates.iter().any(|candidate| {
        entry == *candidate || (candidate.len() >= 4 && entry.starts_with(candidate.as_str()))
    })
}

/// Whether a shortcut file name belongs to an application.
pub fn shortcut_matches(file_name: &str, candidates: &[String]) -> bool {
    let stem = Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(file_name);
    let stem = compact(stem);
    candidates.contains(&stem)
}

/// Lowercase alphanumeric characters only.
fn compact(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests;
