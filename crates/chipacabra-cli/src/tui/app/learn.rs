//! Update source picker state and actions for unmanaged applications.

use chipacabra_core::matching;
use chipacabra_core::model::InstalledApp;
use chipacabra_core::ops::PackageCandidate;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::model::Section;

/// Whether a successful `learn` action pushes the profile to Gist.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GistPush {
    /// Push after writing the rule.
    Enabled,
    /// Do not touch Gist (used by isolated tests).
    Disabled,
}

/// Interactive source selection for an unmanaged application.
#[derive(Debug)]
pub(in crate::tui) enum LearnState {
    /// Ranked GitHub and package-manager candidates.
    Candidates {
        /// Application name.
        app_name: String,
        /// Ranked repository candidates.
        matches: Vec<matching::RepoMatch>,
        /// Ranked package-manager candidates.
        packages: Vec<PackageCandidate>,
        /// Highlighted candidate index over repositories then packages.
        cursor: usize,
    },
    /// Optional asset substring for a selected GitHub repository.
    Asset {
        /// Application name.
        app_name: String,
        /// Selected repository (`owner/repo`).
        repo: String,
        /// Current asset input.
        input: String,
        /// Validation error to show under the input.
        error: Option<String>,
    },
    /// Manual repository URL or `owner/repo` input.
    Manual {
        /// Application name.
        app_name: String,
        /// Current input line.
        input: String,
        /// Validation error to show under the input.
        error: Option<String>,
    },
}

impl App {
    /// Searches GitHub and package managers for the highlighted unmanaged app.
    pub(super) fn learn_current_unmanaged(&mut self) {
        let Some(row) = self.apps_visible().get(self.cursor()).cloned() else {
            return;
        };
        if row.managed() {
            self.set_status("this application already has an update source");
            return;
        }
        let app = row.app;
        let apps = self.results.unmanaged.clone();
        let matches = match chipacabra_app::updates::search_github(&self.profile, &apps, &app.name)
        {
            Ok(matches) => matches,
            Err(error) => {
                self.set_status(format!("{}: {error}", app.name));
                return;
            }
        };
        let packages =
            chipacabra_app::updates::search_package_sources(&app.name).unwrap_or_default();
        if let Some(best) = matching::pick(&matches) {
            let repo = best.candidate.full_name.clone();
            self.finish_learn(&app, Some(&repo), None);
            return;
        }
        if matches.is_empty() && packages.is_empty() {
            self.set_status(format!(
                "{}: no candidates; paste a repository URL or owner/repo",
                app.name
            ));
            self.learn = Some(LearnState::Manual {
                app_name: app.name,
                input: String::new(),
                error: None,
            });
        } else {
            self.set_status(format!(
                "choose a source for {}: Enter adds, a sets asset, u pastes URL",
                app.name
            ));
            self.learn = Some(LearnState::Candidates {
                app_name: app.name,
                matches,
                packages,
                cursor: 0,
            });
        }
    }

    /// Handles keys while the source picker is open.
    pub(super) fn on_learn_key(&mut self, key: KeyEvent) {
        let Some(state) = self.learn.take() else {
            return;
        };
        let next = match state {
            LearnState::Candidates {
                app_name,
                matches,
                packages,
                cursor,
            } => self.on_candidates_key(key, app_name, matches, packages, cursor),
            LearnState::Asset {
                app_name,
                repo,
                input,
                error,
            } => self.on_asset_key(key, app_name, repo, input, error),
            LearnState::Manual {
                app_name,
                input,
                error,
            } => self.on_manual_key(key, app_name, input, error),
        };
        if let Some(state) = next {
            self.learn = Some(state);
        }
    }

    /// Handles keys in the ranked candidate list.
    fn on_candidates_key(
        &mut self,
        key: KeyEvent,
        app_name: String,
        matches: Vec<matching::RepoMatch>,
        packages: Vec<PackageCandidate>,
        mut cursor: usize,
    ) -> Option<LearnState> {
        let total = matches.len().saturating_add(packages.len());
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.set_status("source search cancelled");
                return None;
            }
            KeyCode::Up | KeyCode::Char('k') => cursor = cursor.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                cursor = (cursor + 1).min(total.saturating_sub(1));
            }
            KeyCode::Char('u') => {
                self.set_status("paste a GitHub URL or owner/repo");
                return Some(LearnState::Manual {
                    app_name,
                    input: String::new(),
                    error: None,
                });
            }
            KeyCode::Char('a') => {
                if let Some(selected) = matches.get(cursor) {
                    self.set_status("optional asset substring (empty = auto); Enter adds");
                    return Some(LearnState::Asset {
                        app_name,
                        repo: selected.candidate.full_name.clone(),
                        input: String::new(),
                        error: None,
                    });
                }
            }
            KeyCode::Enter => {
                let app = self.unmanaged_app_by_name(&app_name);
                let repo = matches
                    .get(cursor)
                    .map(|matched| matched.candidate.full_name.clone());
                if let Some(repo) = repo {
                    if self.try_learn(&app, Some(&repo), None) {
                        return None;
                    }
                } else if let Some(package) = packages.get(cursor.saturating_sub(matches.len()))
                    && self.try_learn_package(&app, package)
                {
                    return None;
                }
            }
            _ => {}
        }
        Some(LearnState::Candidates {
            app_name,
            matches,
            packages,
            cursor,
        })
    }

    /// Handles keys in the optional asset prompt.
    fn on_asset_key(
        &mut self,
        key: KeyEvent,
        app_name: String,
        repo: String,
        mut input: String,
        mut error: Option<String>,
    ) -> Option<LearnState> {
        match key.code {
            KeyCode::Esc => {
                self.set_status("source search cancelled");
                return None;
            }
            KeyCode::Backspace => {
                input.pop();
                error = None;
            }
            KeyCode::Char(character) => {
                input.push(character);
                error = None;
            }
            KeyCode::Enter => {
                let asset = input.trim();
                let asset = (!asset.is_empty()).then_some(asset.to_owned());
                let app = self.unmanaged_app_by_name(&app_name);
                if self.try_learn(&app, Some(&repo), asset.as_deref()) {
                    return None;
                }
                error = Some(self.status().to_owned());
            }
            _ => {}
        }
        Some(LearnState::Asset {
            app_name,
            repo,
            input,
            error,
        })
    }

    /// Handles keys in the manual repository prompt.
    fn on_manual_key(
        &mut self,
        key: KeyEvent,
        app_name: String,
        mut input: String,
        mut error: Option<String>,
    ) -> Option<LearnState> {
        match key.code {
            KeyCode::Esc => {
                self.set_status("source search cancelled");
                return None;
            }
            KeyCode::Backspace => {
                input.pop();
                error = None;
            }
            KeyCode::Char(character) => {
                input.push(character);
                error = None;
            }
            KeyCode::Enter => {
                let repo = input.trim().to_owned();
                let app = self.unmanaged_app_by_name(&app_name);
                if self.try_learn(&app, Some(&repo), None) {
                    return None;
                }
                error = Some(self.status().to_owned());
            }
            _ => {}
        }
        Some(LearnState::Manual {
            app_name,
            input,
            error,
        })
    }

    /// Finds the scanned unmanaged application by name.
    fn unmanaged_app_by_name(&self, name: &str) -> InstalledApp {
        self.results
            .unmanaged
            .iter()
            .find(|item| item.name == name)
            .cloned()
            .unwrap_or_else(|| InstalledApp {
                entry_id: chipacabra_core::model::EntryId::new("learn"),
                name: name.to_owned(),
                publisher: None,
                version: None,
                reported_versions: chipacabra_core::model::ReportedVersions::default(),
                source: chipacabra_core::model::InstallSource::PackageManager,
                install: chipacabra_core::model::InstallInfo::default(),
                uninstall: None,
                meta: chipacabra_core::model::AppMeta::default(),
            })
    }

    /// Accepts an automatic match and refreshes.
    fn finish_learn(&mut self, app: &InstalledApp, repo: Option<&str>, asset: Option<&str>) {
        let _ = self.try_learn(app, repo, asset);
    }

    /// Writes a GitHub rule and starts a new check on success.
    fn try_learn(&mut self, app: &InstalledApp, repo: Option<&str>, asset: Option<&str>) -> bool {
        match chipacabra_app::updates::learn_github(
            &self.profile_path,
            &app.name,
            repo,
            asset,
            None,
        ) {
            Ok(result) => {
                self.after_learn(&app.name, &format!("github {}", result.repo));
                true
            }
            Err(error) => {
                self.set_status(format!("{}: {error}", app.name));
                false
            }
        }
    }

    /// Writes a package-manager rule and starts a new check on success.
    fn try_learn_package(&mut self, app: &InstalledApp, package: &PackageCandidate) -> bool {
        match chipacabra_app::updates::learn_package(
            &self.profile_path,
            &app.name,
            &package.source,
            &package.id,
        ) {
            Ok(id) => {
                self.after_learn(&app.name, &format!("{} {}", package.source, id));
                true
            }
            Err(error) => {
                self.set_status(format!("{}: {error}", app.name));
                false
            }
        }
    }

    /// Reloads the profile and starts a new check after learning a source.
    fn after_learn(&mut self, name: &str, source: &str) {
        if let Ok(profile) = chipacabra_app::profile::load(&self.profile_path) {
            self.profile = profile;
        }
        self.learn = None;
        self.set_status(format!("learned {name} -> {source}; refreshing..."));
        self.section = Section::Updates;
        self.filter.clear();
        self.filter_editing = false;
        self.start_check();
    }
}
