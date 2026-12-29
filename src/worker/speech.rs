//! Durable pre-rendering of spoken messages, and keeping the speech cache within its limits.
//!
//! A spoken message queues its rendering in the transaction that accepts it. This worker
//! renders queued messages through the speech provider (a few at a time), stores the audio in
//! the cache and announces the message to its conversation, so clients refresh it and find
//! its duration and waveform. Failures retry with backoff; after five attempts the message is
//! marked `failed` (listening still tries again on demand). Without a speech provider the
//! queue waits untouched.

use std::time::Duration;

use time::OffsetDateTime;
use tokio::sync::Notify;
use tokio::time::{Instant, MissedTickBehavior, interval_at, sleep_until};
use tokio_util::sync::CancellationToken;

use crate::{
    AppError, AppResult,
    application::{
        speech::{RENDER_LEASE, render},
        state::AppState,
    },
    infrastructure::postgres::{Listener, MAX_RENDER_ATTEMPTS, RenderClaim, RenderOutcome},
};

/// Renders running at once in one process.
const CONCURRENT_RENDERS: i64 = 4;
/// The longest time without a look at the queue; it looks sooner when something is due.
const POLL_INTERVAL: Duration = Duration::from_secs(60);
/// After a pass that failed on the database.
const RETRY_INTERVAL: Duration = Duration::from_secs(2);
const MAINTENANCE_INTERVAL: Duration = Duration::from_secs(600);
/// Waits before the second to fifth attempt.
const RETRY_DELAYS: [i64; 4] = [5, 30, 120, 600];

/// Renders queued spoken messages and evicts old audio.
pub struct SpeechWorker {
    state: AppState,
}

impl SpeechWorker {
    /// A worker over the application's store and speech provider.
    #[must_use]
    pub fn new(state: AppState) -> Self {
        Self { state }
    }

    /// Runs until shutdown.
    ///
    /// # Errors
    /// Durable-storage failures.
    pub async fn run(&self, cancellation: CancellationToken) -> AppResult<()> {
        // Keep the listener running during a long pass. A wakeup is a hint to scan the
        // queue, so several can share one permit and never accumulate a backlog in memory.
        let wake = Notify::new();
        tokio::select! {
            () = self.state.store.listen(Listener::Speech, |_| wake.notify_one()) => Ok(()),
            result = self.poll(&wake, cancellation) => result,
        }
    }

    async fn poll(&self, wake: &Notify, cancellation: CancellationToken) -> AppResult<()> {
        let mut look = Instant::now();
        let mut maintenance = interval_at(Instant::now(), MAINTENANCE_INTERVAL);
        maintenance.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            let maintain = tokio::select! {
                biased;
                () = cancellation.cancelled() => return Ok(()),
                _ = maintenance.tick() => true,
                () = sleep_until(look) => false,
                () = wake.notified() => false,
            };
            let result = if maintain {
                let Some(result) = cancellation
                    .run_until_cancelled(self.maintain_in_turn())
                    .await
                else {
                    return Ok(());
                };
                result
            } else {
                // A render that is under way is paid for: it ends and is kept. `render_one`
                // gives up by itself when time runs out.
                if cancellation.is_cancelled() {
                    return Ok(());
                }
                match self.pass().await {
                    Ok(next) => {
                        look = next;
                        Ok(())
                    }
                    Err(error) => {
                        look = Instant::now() + RETRY_INTERVAL;
                        Err(error)
                    }
                }
            };
            if let Err(error) = result {
                // A database hiccup must not stop speech for good; the next tick retries.
                tracing::warn!(code = error.code(), "speech worker pass failed; retrying");
            }
        }
    }

    /// One pass, and when to look again.
    async fn pass(&self) -> AppResult<Instant> {
        let processed = self.process_once().await?;
        let due = if self.state.speech.enabled() {
            self.state.store.next_speech_due().await?
        } else {
            None
        };
        Ok(super::next_look(processed, due, POLL_INTERVAL))
    }

    /// Renders the queued messages that are due (a few at a time). Returns how many were
    /// processed.
    ///
    /// # Errors
    /// Durable-storage failures.
    pub async fn process_once(&self) -> AppResult<usize> {
        if !self.state.speech.enabled() {
            return Ok(0);
        }
        let mut processed = 0;
        loop {
            if self.state.lifecycle.stopping.is_cancelled() {
                return Ok(processed);
            }
            let claims = self
                .state
                .store
                .claim_speech_renders(CONCURRENT_RENDERS, RENDER_LEASE)
                .await?;
            if claims.is_empty() {
                return Ok(processed);
            }
            processed += claims.len();
            let results =
                futures::future::join_all(claims.into_iter().map(|claim| self.render_one(claim)))
                    .await;
            for result in results {
                result?;
            }
        }
    }

    /// Renders one spoken message, keeping its claim meanwhile: another process takes it over
    /// only when this one is gone.
    async fn render_one(&self, claim: RenderClaim) -> AppResult<()> {
        let keeping = self.state.store.keep_speech_lease(
            claim.message_id,
            &claim.cache_key,
            claim.lease_id,
            RENDER_LEASE,
        );
        tokio::select! {
            rendered = Box::pin(self.render_claimed(&claim)) => rendered,
            never = keeping => match never {},
        }
    }

    async fn render_claimed(&self, claim: &RenderClaim) -> AppResult<()> {
        let store = &self.state.store;
        if store.message_deleted(claim.message_id).await? {
            return store
                .finish_speech_render(
                    claim,
                    RenderOutcome::Failed {
                        error: "message_deleted",
                    },
                )
                .await;
        }
        // The sender paid when it sent the message; the worker waits its turn to render.
        let rendered = render(
            &self.state,
            None,
            claim.cache_key,
            &claim.script,
            &claim.voice_id,
            &claim.model,
            None,
        );
        let Some(rendered) = self
            .state
            .lifecycle
            .out_of_time
            .run_until_cancelled(rendered)
            .await
        else {
            // This process ends before the render does: another copy takes it at once.
            return store
                .release_speech_lease(claim.message_id, &claim.cache_key, claim.lease_id)
                .await;
        };
        let outcome = match rendered {
            Ok(rendered) => RenderOutcome::Ready(rendered.meta),
            Err(error) => {
                let code = error.code();
                tracing::warn!(message_id = %claim.message_id, code, attempts = claim.attempts + 1,
                    "rendering a spoken message failed");
                outcome_of_failure(&error, claim.attempts)
            }
        };
        store.finish_speech_render(claim, outcome).await
    }

    /// Maintenance once every ten minutes for the whole service, however many copies run.
    async fn maintain_in_turn(&self) -> AppResult<()> {
        let store = &self.state.store;
        if store
            .turn_is_ours("speech-maintenance", MAINTENANCE_INTERVAL)
            .await?
        {
            self.maintain_once().await?;
        }
        Ok(())
    }

    /// Evicts audio beyond the cache's size or age and drops expired usage windows.
    ///
    /// # Errors
    /// Durable-storage failures.
    pub async fn maintain_once(&self) -> AppResult<u64> {
        let speech = &self.state.settings.speech;
        let evicted = self
            .state
            .store
            .evict_speech_audio(speech.cache_max_bytes, speech.cache_ttl)
            .await?;
        let pruned = self.state.store.prune_speech_usage().await?;
        if evicted > 0 || pruned > 0 {
            tracing::info!(
                evicted_renderings = evicted,
                pruned_usage_windows = pruned,
                "speech cache maintenance completed"
            );
        }
        Ok(evicted)
    }
}

/// A failure the provider will refuse again fails at once; anything else retries with
/// backoff until the fifth attempt.
fn outcome_of_failure(error: &AppError, attempts: i32) -> RenderOutcome {
    let code = error.code();
    if code == "speech_rejected" || attempts + 1 >= MAX_RENDER_ATTEMPTS {
        return RenderOutcome::Failed { error: code };
    }
    let delay = RETRY_DELAYS[usize::try_from(attempts)
        .unwrap_or(0)
        .min(RETRY_DELAYS.len() - 1)];
    RenderOutcome::Retry {
        error: code,
        next_attempt_at: OffsetDateTime::now_utc() + time::Duration::seconds(delay),
    }
}

#[cfg(test)]
mod tests {
    use super::outcome_of_failure;
    use crate::{AppError, infrastructure::postgres::RenderOutcome};

    #[test]
    fn refusals_fail_at_once_and_other_failures_retry_five_times() {
        let refused = AppError::refused(
            http::StatusCode::UNPROCESSABLE_ENTITY,
            "speech_rejected",
            "no",
        );
        assert!(matches!(
            outcome_of_failure(&refused, 0),
            RenderOutcome::Failed {
                error: "speech_rejected"
            }
        ));
        let unavailable = AppError::refused(
            http::StatusCode::SERVICE_UNAVAILABLE,
            "speech_unavailable",
            "later",
        );
        for attempts in 0..4 {
            assert!(
                matches!(
                    outcome_of_failure(&unavailable, attempts),
                    RenderOutcome::Retry { .. }
                ),
                "attempt {attempts}"
            );
        }
        assert!(matches!(
            outcome_of_failure(&unavailable, 4),
            RenderOutcome::Failed {
                error: "speech_unavailable"
            }
        ));
    }
}
