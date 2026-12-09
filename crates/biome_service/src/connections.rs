//! Counts the daemon's client connections, whatever protocol they speak, so
//! that a daemon started for its clients stops when the last of them leaves.

use parking_lot::Mutex;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;

/// Decides when the daemon stops, from the connections its clients open.
///
/// Each protocol server takes a [TrackedConnection] for every connection it
/// accepts. When the daemon was started with `stop_on_disconnect`, the tracker
/// notifies [Self::cancellation] once no connection is left, provided at least
/// one of them initialised.
pub struct ConnectionTracker {
    connections: Mutex<Connections>,
    stop_on_disconnect: bool,
    cancellation: Arc<Notify>,
}

#[derive(Default)]
struct Connections {
    open: usize,
    /// Whether any connection completed its protocol's initialisation. A
    /// client that only probes the socket never initialises, and must not stop
    /// a daemon that another client is about to use.
    any_initialized: bool,
}

impl ConnectionTracker {
    pub fn new(stop_on_disconnect: bool) -> Self {
        Self {
            connections: Mutex::default(),
            stop_on_disconnect,
            cancellation: Arc::default(),
        }
    }

    /// Counts a new connection until the returned handle disconnects or drops.
    pub fn connect(self: &Arc<Self>) -> TrackedConnection {
        self.connections.lock().open += 1;
        TrackedConnection {
            tracker: self.clone(),
            is_disconnected: AtomicBool::new(false),
        }
    }

    /// Returns the signal that tells the daemon to stop.
    pub fn cancellation(&self) -> Arc<Notify> {
        self.cancellation.clone()
    }
}

/// One connection counted by a [ConnectionTracker].
pub struct TrackedConnection {
    tracker: Arc<ConnectionTracker>,
    is_disconnected: AtomicBool,
}

impl TrackedConnection {
    /// Records that the client completed its protocol's initialisation.
    pub fn mark_initialized(&self) {
        self.tracker.connections.lock().any_initialized = true;
    }

    /// Stops counting this connection. Calls after the first do nothing.
    pub fn disconnect(&self) {
        if self.is_disconnected.swap(true, Ordering::AcqRel) {
            return;
        }

        let mut connections = self.tracker.connections.lock();
        connections.open -= 1;

        if self.tracker.stop_on_disconnect && connections.open == 0 && connections.any_initialized {
            self.tracker.cancellation.notify_one();
        }
    }
}

impl Drop for TrackedConnection {
    fn drop(&mut self) {
        self.disconnect();
    }
}

#[cfg(test)]
#[path = "connections.tests.rs"]
mod tests;
