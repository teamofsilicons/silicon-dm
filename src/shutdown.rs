//! Graceful process shutdown: the signal, and what a process still finishes after it.

use std::time::Duration;

use tokio::time::{Instant, sleep, sleep_until};
use tokio_util::{sync::CancellationToken, task::TaskTracker};

/// Kept at the end of the shutdown deadline for giving back leases of work that did not
/// finish, so that another copy continues with it at once.
const GIVE_BACK: Duration = Duration::from_secs(2);

/// How far this process is with stopping, and its work that no request waits for.
#[derive(Clone, Default)]
pub struct Lifecycle {
    /// Cancelled at the shutdown signal: `/readyz` says 503, waiting sync requests are
    /// answered so that clients ask another copy, and no new background work begins.
    pub stopping: CancellationToken,
    /// Cancelled when time is up: work still running ends now and gives its leases back.
    pub out_of_time: CancellationToken,
    /// Work begun for a request that must not end with it (a paid render, an enrolment).
    /// A stopping process waits for it.
    pub tasks: TaskTracker,
}

impl Lifecycle {
    /// Begins to stop, with `within` for everything that is still to be finished.
    pub(crate) fn stop(&self, within: Duration) {
        self.stopping.cancel();
        let out_of_time = self.out_of_time.clone();
        let end = Instant::now() + within.saturating_sub(GIVE_BACK);
        tokio::spawn(async move {
            sleep_until(end).await;
            out_of_time.cancel();
        });
    }

    /// Runs a pass of background work. After `cancellation` a pass that is running still
    /// finishes (its mail is sent, its audio paid for), unless time runs out: then `None`.
    pub(crate) async fn finish<T>(
        &self,
        cancellation: &CancellationToken,
        pass: impl Future<Output = T>,
    ) -> Option<T> {
        if cancellation.is_cancelled() {
            return None;
        }
        self.out_of_time.run_until_cancelled(pass).await
    }

    /// Lets a request that arrives at a stopping process wait a moment, so that a client that
    /// asks again and again until it reaches another copy does not do so without a pause.
    pub(crate) async fn pace(&self, deadline: Instant) {
        let pause = Duration::from_secs(1).min(deadline.saturating_duration_since(Instant::now()));
        sleep(pause).await;
    }
}

/// Waits for Ctrl-C or a Unix termination signal.
pub async fn signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(?error, "failed to install Ctrl-C handler");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(?error, "failed to install termination handler");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutdown signal received");
}
