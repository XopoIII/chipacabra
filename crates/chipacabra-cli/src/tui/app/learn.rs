//! GitHub source picker state and actions for unmanaged applications.

use chipacabra_core::matching;
use chipacabra_core::model::InstalledApp;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::App;
use crate::tui::model::{Action, Phase};

/// Whether a successful `learn` action pushes the profile to Gist.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GistPush {
    /// Push after writing the rule.
    Enabled,
    /// Do not touch Gist (used by isolated tests).
    Disabled,
}

/// Interactive GitHub source selection for an unmanaged application.
#[derive(Debug)]
pub(in crate::tui) enum LearnState {
    /// Ranked candidates with a highlighted row.
    Candidates {
        app_name: String,
        matches: Vec<matching::RepoMatch>,
        cursor: usize,
    },
    /// Manual repository URL or `owner/repo` input.
    Manual {
        app_name: String,
        input: String,
        error: Option<String>,
    },
}

impl App {
    /// Searches GitHub for the highlighted unmanaged app and adds a rule.
    ///
    /// A confident match is accepted immediately; otherwise the candidate list
    /// or a manual URL prompt is shown.
    pub(super) fn learn_current_unmanaged(&mut self) -> Action {
        let Some(app) = self.unmanaged.get(self.unmanaged_cursor).cloned() else {
            return Action::None;
        };
        match chipacabra_core::ops::search_github(
            &self.profile,
            std::slice::from_ref(&app),
            &app.name,
        ) {
            Ok(matches) => {
                if let Some(best) = matching::pick(&matches) {
                    let repo = best.candidate.full_name.clone();
                    return self.finish_learn(&app, Some(&repo));
                }
                if matches.is_empty() {
                    self.set_status(format!(
                        "{}: no GitHub candidates; paste a repository URL or owner/repo",
                        app.name
                    ));
                    self.learn = Some(LearnState::Manual {
                        app_name: app.name,
                        input: String::new(),
                        error: None,
                    });
                } else {
                    self.set_status(format!(
                        "choose a GitHub repository for {}: Enter adds, u pastes URL",
                        app.name
                    ));
                    self.learn = Some(LearnState::Candidates {
                        app_name: app.name,
                        matches,
                        cursor: 0,
                    });
                }
                Action::None
            }
            Err(error) => {
                self.set_status(format!("{}: {error}", app.name));
                Action::None
            }
        }
    }

    /// Handles keys while the GitHub source picker is open.
    pub(super) fn on_learn_key(&mut self, key: KeyEvent) -> Action {
        let Some(mut state) = self.learn.take() else {
            return Action::None;
        };
        match &mut state {
            LearnState::Candidates {
                app_name,
                matches,
                cursor,
            } => match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    self.set_status("source search cancelled");
                    return Action::None;
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    *cursor = cursor.saturating_sub(1);
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    *cursor = (*cursor + 1).min(matches.len().saturating_sub(1));
                }
                KeyCode::Char('u') => {
                    self.learn = Some(LearnState::Manual {
                        app_name: app_name.clone(),
                        input: String::new(),
                        error: None,
                    });
                    self.set_status("paste a GitHub URL or owner/repo");
                    return Action::None;
                }
                KeyCode::Enter => {
                    let Some(selected) = matches.get(*cursor).cloned() else {
                        self.set_status("no repository selected");
                        return Action::None;
                    };
                    let app = self.unmanaged_app_by_name(app_name);
                    let repo = selected.candidate.full_name.clone();
                    return self.finish_or_reopen(app, app_name.clone(), Some(&repo));
                }
                _ => {}
            },
            LearnState::Manual {
                app_name,
                input,
                error,
            } => match key.code {
                KeyCode::Esc => {
                    self.set_status("source search cancelled");
                    return Action::None;
                }
                KeyCode::Backspace => {
                    input.pop();
                    *error = None;
                }
                KeyCode::Char(character) => {
                    input.push(character);
                    *error = None;
                }
                KeyCode::Enter => {
                    let repo = input.trim().to_owned();
                    let app = self.unmanaged_app_by_name(app_name);
                    match self.try_learn(&app, Some(&repo)) {
                        Ok(action) => return action,
                        Err(message) => {
                            *error = Some(message.clone());
                            self.set_status(message);
                        }
                    }
                }
                _ => {}
            },
        }
        self.learn = Some(state);
        Action::None
    }

    /// Finds the scanned unmanaged application by name.
    pub(super) fn unmanaged_app_by_name(&self, name: &str) -> InstalledApp {
        self.unmanaged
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

    /// Learns an explicit repository or restores the manual prompt on error.
    pub(super) fn finish_or_reopen(
        &mut self,
        app: InstalledApp,
        app_name: String,
        repo: Option<&str>,
    ) -> Action {
        match self.try_learn(&app, repo) {
            Ok(action) => action,
            Err(message) => {
                self.set_status(message.clone());
                self.learn = Some(LearnState::Manual {
                    app_name,
                    input: repo.unwrap_or_default().to_owned(),
                    error: Some(message),
                });
                Action::None
            }
        }
    }

    /// Accepts a confident automatic match and refreshes.
    pub(super) fn finish_learn(&mut self, app: &InstalledApp, repo: Option<&str>) -> Action {
        match self.try_learn(app, repo) {
            Ok(action) => action,
            Err(message) => {
                self.set_status(message);
                Action::None
            }
        }
    }

    /// Writes the GitHub rule to the profile and asks for a refresh.
    pub(super) fn try_learn(
        &mut self,
        app: &InstalledApp,
        repo: Option<&str>,
    ) -> Result<Action, String> {
        let mut profile = self.profile.clone();
        let result = chipacabra_core::ops::learn_github(
            &mut profile,
            std::slice::from_ref(app),
            &app.name,
            repo,
            None,
            None,
        )
        .map_err(|error| format!("{}: {error}", app.name))?;
        profile
            .save(&self.profile_path)
            .map_err(|error| format!("cannot save profile: {error}"))?;
        self.profile = profile;
        #[cfg(not(test))]
        let _ = chipacabra_core::gist_sync::auto_sync(&self.profile_path);
        #[cfg(test)]
        if self.gist_push == GistPush::Enabled {
            let _ = chipacabra_core::gist_sync::auto_sync(&self.profile_path);
        }
        self.unmanaged_open = false;
        self.learn = None;
        self.phase = Phase::Checking;
        self.status = format!(
            "learned {} -> github {}; refreshing...",
            app.name, result.repo
        );
        Ok(Action::Refresh)
    }
}
