//! Tells the clients of a workspace when its watcher sees a configuration file
//! of a project change, so they can load the configuration again instead of
//! keeping their own copy of it.

use crate::projects::ProjectKey;
use parking_lot::Mutex;
use rustc_hash::FxHashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

type Hook = Arc<dyn Fn(ProjectKey) + Send + Sync>;

/// The hooks that clients registered with
/// [WorkspaceServer::on_configuration_change].
///
/// [WorkspaceServer::on_configuration_change]: super::WorkspaceServer::on_configuration_change
#[derive(Default)]
pub(crate) struct ConfigurationHooks {
    next_id: AtomicU64,
    hooks: Mutex<FxHashMap<u64, Hook>>,
}

impl ConfigurationHooks {
    /// Registers `hook` until the returned handle drops.
    pub(crate) fn register(
        self: &Arc<Self>,
        hook: impl Fn(ProjectKey) + Send + Sync + 'static,
    ) -> ConfigurationHook {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        self.hooks.lock().insert(id, Arc::new(hook));
        ConfigurationHook {
            hooks: self.clone(),
            id,
        }
    }

    /// Calls every registered hook with `project_key`.
    pub(crate) fn notify(&self, project_key: ProjectKey) {
        // The hooks run without the lock, so that a hook can drop its own
        // handle, or another one.
        let hooks: Vec<_> = self.hooks.lock().values().cloned().collect();
        for hook in hooks {
            hook(project_key);
        }
    }
}

/// Keeps a hook registered with [WorkspaceServer::on_configuration_change].
/// Dropping it unregisters the hook.
///
/// [WorkspaceServer::on_configuration_change]: super::WorkspaceServer::on_configuration_change
#[must_use = "dropping the handle unregisters the hook"]
pub struct ConfigurationHook {
    hooks: Arc<ConfigurationHooks>,
    id: u64,
}

impl Drop for ConfigurationHook {
    fn drop(&mut self) {
        self.hooks.hooks.lock().remove(&self.id);
    }
}
