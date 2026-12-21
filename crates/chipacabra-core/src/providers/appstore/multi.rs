//! Batched installation API for App Store updates.

use crate::model::AppUpdate;
use crate::providers::ProviderError;

use super::{AppStore, batch, current_user, ensure_mas};

/// Progress event emitted while installing a batch of App Store updates.
#[derive(Debug)]
pub enum AppStoreEvent {
    /// The update at `index` started installing.
    Started(usize),
    /// The update at `index` finished with a result.
    Finished(usize, Result<(), ProviderError>),
}

impl AppStore {
    /// Installs several App Store updates with one administrator prompt.
    ///
    /// The callback receives start and finish events for each update index.
    ///
    /// # Errors
    /// Returns [`ProviderError`] when the batch cannot be prepared or the
    /// privileged script cannot start. Per-update failures arrive through the
    /// callback instead.
    pub fn install_many<F>(
        &self,
        updates: &[AppUpdate],
        mut on_event: F,
    ) -> Result<(), ProviderError>
    where
        F: FnMut(AppStoreEvent),
    {
        if updates.is_empty() {
            return Ok(());
        }
        let mut jobs = Vec::with_capacity(updates.len());
        for update in updates {
            let Some(id) = update
                .package
                .parse::<u64>()
                .ok()
                .or(update.app.meta.adam_id)
            else {
                return Err(ProviderError::Unavailable(format!(
                    "appstore {}: missing ADAM id",
                    update.app.name
                )));
            };
            let Some(bundle) = update.app.meta.bundle_path.as_ref() else {
                return Err(ProviderError::Unavailable(format!(
                    "appstore {}: missing application bundle path",
                    update.app.name
                )));
            };
            jobs.push(batch::Job {
                adam_id: id,
                name: update.app.name.clone(),
                bundle: bundle.clone(),
                available: update.available.clone(),
            });
        }
        let mas = ensure_mas()?;
        let (uid, gid, user, home) = current_user()?;
        batch::run(&jobs, &mas, &uid, &gid, &user, &home, |event| match event {
            batch::Event::Started(index) => on_event(AppStoreEvent::Started(index)),
            batch::Event::Finished(index, result) => {
                on_event(AppStoreEvent::Finished(index, result));
            }
        })
    }
}
