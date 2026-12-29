//! Durable delivery and speech workers.

use std::time::Duration;

use tokio::time::Instant;

mod speech;
mod ting;

pub use speech::SpeechWorker;
pub use ting::TingDeliveryWorker;

/// When to look at a queue again: at once while it moves, otherwise when its next entry is due
/// (never more than once a second), and in any case after `longest`.
fn next_look(processed: usize, due: Option<Duration>, longest: Duration) -> Instant {
    let shortest = if processed > 0 {
        Duration::ZERO
    } else {
        longest.min(Duration::from_secs(1))
    };
    Instant::now() + due.unwrap_or(longest).clamp(shortest, longest)
}
