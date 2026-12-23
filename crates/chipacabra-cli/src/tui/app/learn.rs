//! Non-blocking update source picker with GitHub release preview for unmanaged apps.

use chipacabra_core::matching;
use chipacabra_core::model::InstalledApp;
use chipacabra_core::ops::PackageCandidate;
use chipacabra_core::providers::github::RepoPreview;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::model::Section;
use crate::tui::worker;

/// Whether a successful `learn` action pushes the profile to Gist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GistPush {
    /// Push after writing the rule.
    Enabled,
    /// Do not touch Gist (used by isolated tests).
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "selected only by isolated tests")
    )]
    Disabled,
}

/// Interactive source selection state for an unmanaged application.
#[derive(Debug)]
pub(in crate::tui) enum LearnState {
    /// Background search in progress.
    Searching {
        /// Application name.
        app_name: String,
    },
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
    /// Background release preview in progress.
    Previewing {
        /// Application name.
        app_name: String,
        /// Repository being previewed.
        repo: String,
    },
    /// Verified release preview with compatible asset picker.
    Preview {
        /// Application name.
        app_name: String,
        /// Repository preview returned by GitHub.
        preview: Box<RepoPreview>,
        /// Selected asset index (`0` = auto, `1..=N` = specific asset).
        asset_cursor: usize,
        /// Validation or save error, when any.
        error: Option<String>,
    },
    /// Optional custom asset substring for a selected GitHub repository.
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
    /// Starts a non-blocking GitHub and package-manager search for the highlighted unmanaged app.
    pub(super) fn learn_current_unmanaged(&mut self) {
        let Some(row) = self.apps_visible().get(self.cursor()).cloned() else {
            return;
        };
        if row.managed() {
            self.set_status("this application already has an update source");
            return;
        }
        let app_name = row.app.name.clone();
        self.learn = Some(LearnState::Searching {
            app_name: app_name.clone(),
        });
        self.set_status(format!("searching update sources for {app_name}..."));
        if self.workers_enabled() {
            worker::spawn_learn_search(
                self.profile.clone(),
                self.results.unmanaged.clone(),
                app_name,
                self.tx.clone(),
            );
        }
    }

    /// Applies the completed background search for Find Source.
    pub(super) fn on_learn_searched(
        &mut self,
        app_name: String,
        matches: Result<Vec<matching::RepoMatch>, String>,
        packages: Vec<PackageCandidate>,
    ) {
        let matches = match matches {
            Ok(list) => list,
            Err(error) => {
                self.learn = Some(LearnState::Manual {
                    app_name,
                    input: String::new(),
                    error: Some(error),
                });
                return;
            }
        };
        if matches.is_empty() && packages.is_empty() {
            self.set_status(format!(
                "{app_name}: no candidates; paste a repository URL or owner/repo"
            ));
            self.learn = Some(LearnState::Manual {
                app_name,
                input: String::new(),
                error: None,
            });
        } else {
            self.set_status(format!(
                "choose a source for {app_name}: Enter previews/adds, a asset, u manual URL"
            ));
            self.learn = Some(LearnState::Candidates {
                app_name,
                matches,
                packages,
                cursor: 0,
            });
        }
    }

    /// Applies the completed background repository preview.
    pub(super) fn on_learn_previewed(
        &mut self,
        app_name: String,
        repo: String,
        preview: Result<RepoPreview, String>,
    ) {
        match preview {
            Ok(preview) => {
                self.learn = Some(LearnState::Preview {
                    app_name,
                    preview: Box::new(preview),
                    asset_cursor: 0,
                    error: None,
                });
            }
            Err(error) => {
                self.learn = Some(LearnState::Manual {
                    app_name,
                    input: repo,
                    error: Some(error),
                });
            }
        }
    }

    pub(super) fn on_learn_key(&mut self, key: KeyEvent) {
        let Some(state) = self.learn.take() else {
            return;
        };
        let next = match state {
            LearnState::Searching { app_name } => {
                (!matches!(key.code, KeyCode::Esc | KeyCode::Char('q')))
                    .then_some(LearnState::Searching { app_name })
            }
            LearnState::Previewing { app_name, repo } => {
                (!matches!(key.code, KeyCode::Esc | KeyCode::Char('q')))
                    .then_some(LearnState::Previewing { app_name, repo })
            }
            LearnState::Candidates {
                app_name,
                matches,
                packages,
                cursor,
            } => self.on_candidates_key(key, app_name, matches, packages, cursor),
            LearnState::Preview {
                app_name,
                preview,
                asset_cursor,
                error,
            } => self.on_preview_key(key, app_name, preview, asset_cursor, error),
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
                if let Some(matched) = matches.get(cursor) {
                    let repo = matched.candidate.full_name.clone();
                    if self.workers_enabled() {
                        worker::spawn_learn_preview(
                            app_name.clone(),
                            repo.clone(),
                            self.tx.clone(),
                        );
                        return Some(LearnState::Previewing { app_name, repo });
                    }
                    let app = self.unmanaged_app_by_name(&app_name);
                    if self.try_learn(&app, Some(&repo), None) {
                        return None;
                    }
                } else if let Some(package) = packages.get(cursor.saturating_sub(matches.len())) {
                    let app = self.unmanaged_app_by_name(&app_name);
                    if self.try_learn_package(&app, package) {
                        return None;
                    }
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

    fn on_preview_key(
        &mut self,
        key: KeyEvent,
        app_name: String,
        preview: Box<RepoPreview>,
        mut asset_cursor: usize,
        mut error: Option<String>,
    ) -> Option<LearnState> {
        let total = preview.compatible_assets.len() + 1;
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.set_status("source preview cancelled");
                return None;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                asset_cursor = asset_cursor.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                asset_cursor = (asset_cursor + 1).min(total.saturating_sub(1));
            }
            KeyCode::Char('a') => {
                return Some(LearnState::Asset {
                    app_name,
                    repo: preview.full_name,
                    input: String::new(),
                    error: None,
                });
            }
            KeyCode::Char('o') => {
                if let Some(url) = &preview.html_url {
                    let _ = chipacabra_app::settings::open_browser(url);
                }
            }
            KeyCode::Enter => {
                let asset = if asset_cursor == 0 {
                    None
                } else {
                    preview
                        .compatible_assets
                        .get(asset_cursor - 1)
                        .map(String::as_str)
                };
                let app = self.unmanaged_app_by_name(&app_name);
                if self.try_learn(&app, Some(&preview.full_name), asset) {
                    return None;
                }
                error = Some(self.status().to_owned());
            }
            _ => {}
        }
        Some(LearnState::Preview {
            app_name,
            preview,
            asset_cursor,
            error,
        })
    }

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
                if repo.is_empty() {
                    error = Some("enter a GitHub URL or owner/repo".to_owned());
                } else if self.workers_enabled() {
                    worker::spawn_learn_preview(app_name.clone(), repo.clone(), self.tx.clone());
                    return Some(LearnState::Previewing { app_name, repo });
                } else {
                    let app = self.unmanaged_app_by_name(&app_name);
                    if self.try_learn(&app, Some(&repo), None) {
                        return None;
                    }
                    error = Some(self.status().to_owned());
                }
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

    /// Whether learning a source should push the profile to the configured Gist.
    fn gist_push_enabled(&self) -> bool {
        self.gist_push == GistPush::Enabled
    }

    /// Writes a GitHub rule and starts a new check on success.
    fn try_learn(&mut self, app: &InstalledApp, repo: Option<&str>, asset: Option<&str>) -> bool {
        match chipacabra_app::updates::learn_github(
            &self.profile_path,
            &app.name,
            repo,
            asset,
            None,
            self.gist_push_enabled(),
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
            self.gist_push_enabled(),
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
        self.filter.text.clear();
        self.filter.editing = false;
        self.start_check();
    }
}
