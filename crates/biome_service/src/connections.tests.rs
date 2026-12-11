use super::*;
use std::pin::pin;
use std::task::{Context, Waker};

fn is_cancelled(tracker: &ConnectionTracker) -> bool {
    let cancellation = tracker.cancellation();
    let notified = pin!(cancellation.notified());
    notified
        .poll(&mut Context::from_waker(Waker::noop()))
        .is_ready()
}

#[test]
fn the_last_initialized_connection_stops_the_daemon() {
    let tracker = Arc::new(ConnectionTracker::new(true));
    let first = tracker.connect();
    let second = tracker.connect();

    first.mark_initialized();
    first.disconnect();
    assert!(!is_cancelled(&tracker));

    second.disconnect();
    assert!(is_cancelled(&tracker));
}

#[test]
fn a_connection_that_never_initialized_does_not_stop_the_daemon() {
    let tracker = Arc::new(ConnectionTracker::new(true));
    let connection = tracker.connect();

    connection.disconnect();

    assert!(!is_cancelled(&tracker));
}

#[test]
fn a_persistent_daemon_does_not_stop() {
    let tracker = Arc::new(ConnectionTracker::new(false));
    let connection = tracker.connect();

    connection.mark_initialized();
    connection.disconnect();

    assert!(!is_cancelled(&tracker));
}

#[test]
fn dropping_a_connection_disconnects_it_once() {
    let tracker = Arc::new(ConnectionTracker::new(true));
    let first = tracker.connect();
    let second = tracker.connect();

    first.mark_initialized();
    first.disconnect();
    drop(first);
    assert!(!is_cancelled(&tracker));

    drop(second);
    assert!(is_cancelled(&tracker));
}
