//! An app-owned tick stream for the page-owned subscription example.
//!
//! iced's current native feature set in this workspace (`thread-pool` backend)
//! does not expose `iced::time::every`, so the app supplies its own stream:
//! a small thread sends one tick per second through a futures channel and
//! exits as soon as the page subscription drops the receiver.

use std::time::Duration;

use futures::Stream;
use futures::channel::mpsc;

/// One monotonically increasing tick per second.
///
/// The channel closes and the thread exits when the subscription's receiver is
/// dropped, which happens when the page that returned the subscription
/// unmounts.
pub fn seconds() -> impl Stream<Item = u64> + Send + 'static {
    let (tx, rx) = mpsc::unbounded::<u64>();
    std::thread::spawn(move || {
        let mut tick = 0u64;
        loop {
            std::thread::sleep(Duration::from_secs(1));
            tick += 1;
            if tx.unbounded_send(tick).is_err() {
                break;
            }
        }
    });
    rx
}
