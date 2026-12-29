//! Production process assembly and lifecycle supervision.

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::Router;
use tokio::{net::TcpListener, time::timeout};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use uuid::Uuid;

use crate::{
    AppResult,
    api::{build_health_router, build_router},
    application::{
        accounts::AccountRuntime, speech::SpeechService, state::AppState, sync_hub::SyncHub,
    },
    config::{MigrationSettings, Settings},
    infrastructure::{
        accounts::AccountsAdapter, deepgram::DeepgramClient, giphy::GiphyClient,
        postgres::PostgresStore,
    },
    shutdown::{self, Lifecycle},
    worker::{SpeechWorker, TingDeliveryWorker},
};

/// Constructs one fully validated application dependency graph.
///
/// PostgreSQL readiness is checked before the state is returned. Schema
/// migrations remain an explicit deployment step owned by `dm-migrate`.
///
/// # Errors
///
/// Returns a redacted application error when an adapter cannot be constructed,
/// PostgreSQL cannot be reached, or its readiness query fails.
pub async fn build_app_state(settings: Settings) -> AppResult<AppState> {
    let obsolete = Settings::obsolete_variables_present();
    if !obsolete.is_empty() {
        tracing::warn!(
            variables = ?obsolete,
            "these obsolete variables are set but DM no longer reads them; remove them"
        );
    }
    // rustls is built with both ring and aws-lc-rs here, so it cannot pick a process default
    // by itself; pin ring for every TLS client (PostgreSQL, Silicon Accounts, Ting).
    let _ = rustls::crypto::ring::default_provider().install_default();
    let identity = Arc::new(AccountsAdapter::new(&settings.accounts)?);
    let gifs = Arc::new(GiphyClient::new(&settings.providers)?);
    let speech = SpeechService::new(
        DeepgramClient::new(&settings.speech)?
            .map(|client| Arc::new(client) as Arc<dyn crate::application::ports::SpeechProvider>),
    );
    if !speech.enabled() {
        tracing::info!(
            "speech is off (DM_DEEPGRAM_API_KEY is not set): speech and transcription answer 503 speech_not_configured"
        );
    }
    let store = PostgresStore::connect(&settings.database).await?;
    store.readiness().await?;
    identity.share_between_copies(store.clone());
    Ok(AppState {
        instance_id: new_instance_id(),
        settings: Arc::new(settings),
        store,
        identity,
        accounts: AccountRuntime::default(),
        contract_usage: Arc::default(),
        mail: Arc::default(),
        sync: SyncHub::default(),
        gifs,
        speech,
        lifecycle: Lifecycle::default(),
    })
}

/// Runs the HTTP API until it exits or receives a process shutdown signal.
///
/// # Errors
///
/// Returns an error when dependencies cannot become ready, the listener cannot
/// bind, or Axum stops unexpectedly.
pub async fn run_api(settings: Settings) -> anyhow::Result<()> {
    let bind_address = settings.server.bind_addr;
    let state = build_app_state(settings).await?;
    let router = build_router(state.clone());
    let listener = bind(bind_address).await?;
    let bound_address = listener.local_addr().unwrap_or(bind_address);
    tracing::info!(
        instance_id = %state.instance_id,
        %bound_address,
        "DM API is ready"
    );
    Box::pin(supervise(state, Some((listener, router)), true)).await
}

/// Runs the durable delivery worker until completion or graceful shutdown.
///
/// # Errors
///
/// Returns an error when dependencies cannot become ready or the worker stops
/// with a durable-delivery failure.
pub async fn run_worker(settings: Settings) -> anyhow::Result<()> {
    let health_address = settings.server.worker_health_addr;
    let state = build_app_state(settings).await?;
    let health = match health_address {
        Some(address) => Some((bind(address).await?, build_health_router(state.clone()))),
        None => None,
    };
    tracing::info!(instance_id = %state.instance_id, "DM delivery worker is ready");
    Box::pin(supervise(state, health, false)).await
}

async fn bind(address: SocketAddr) -> anyhow::Result<TcpListener> {
    TcpListener::bind(address).await.map_err(|error| {
        tracing::error!(
            failure = "listener_bind",
            error_kind = ?error.kind(),
            "DM failed to start"
        );
        anyhow::anyhow!("DM could not listen on its address")
    })
}

/// Serves HTTP (when `http` is given) and runs the background work until a shutdown signal,
/// then finishes what was begun within the one shutdown deadline: `/readyz` says 503 for
/// `drain` while requests are still taken, the port closes, and running requests, sends and
/// renders end. The API also wakes sync requests and sends the queued mail (`api`).
async fn supervise(
    state: AppState,
    http: Option<(TcpListener, Router)>,
    api: bool,
) -> anyhow::Result<()> {
    let lifecycle = state.lifecycle.clone();
    let stopping = lifecycle.stopping.clone();
    let deadline = state.settings.server.shutdown_timeout;
    let drain = state.settings.server.drain;
    // Ends what the last request or send still needs: listeners, wakeups, Ting's connection.
    let finished = CancellationToken::new();
    let port_closed = CancellationToken::new();

    let background = TaskTracker::new();
    background.spawn({
        let (store, finished) = (state.store.clone(), finished.clone());
        async move {
            finished
                .run_until_cancelled(store.run_shared_listener())
                .await;
        }
    });
    if api {
        background.spawn(
            state
                .sync
                .clone()
                .run(state.store.clone(), finished.clone()),
        );
    }

    let work = TaskTracker::new();
    let mut delivery = work.spawn({
        let worker = build_ting_worker(&state, finished.clone());
        let stopping = stopping.clone();
        async move { Box::pin(worker.run(stopping)).await }
    });
    if api {
        work.spawn(crate::reporting::run(state.clone(), stopping.clone()));
    }
    // Speech never holds up delivery, and a speech failure never stops the process.
    work.spawn({
        let worker = SpeechWorker::new(state.clone());
        let stopping = stopping.clone();
        async move {
            if let Err(error) = worker.run(stopping).await {
                tracing::error!(code = error.code(), "speech worker stopped");
            }
        }
    });
    let server = async {
        if let Some((listener, router)) = http {
            map_server_result(
                axum::serve(listener, router)
                    .with_graceful_shutdown(port_closed.clone().cancelled_owned())
                    .await,
            )
        } else {
            port_closed.cancelled().await;
            Ok(())
        }
    };
    tokio::pin!(server);

    let mut serving = true;
    // Nothing but the signal ends a healthy process.
    let failure = tokio::select! {
        result = &mut server => {
            serving = false;
            Some(result.err().unwrap_or_else(|| anyhow::anyhow!("DM server stopped unexpectedly")))
        },
        result = &mut delivery => Some(match result {
            Ok(Err(error)) => error.into(),
            Ok(Ok(())) => anyhow::anyhow!("DM delivery worker stopped unexpectedly"),
            Err(error) => error.into(),
        }),
        () = shutdown::signal() => None,
    };

    lifecycle.stop(deadline);
    let finish = async {
        if serving && timeout(drain, &mut server).await.is_ok() {
            serving = false;
        }
        port_closed.cancel();
        work.close();
        tokio::join!(
            async {
                if serving {
                    // Logged where it is made; the process is ending anyway.
                    let _ = (&mut server).await;
                }
            },
            work.wait()
        );
        lifecycle.tasks.close();
        lifecycle.tasks.wait().await;
    };
    if timeout(deadline, finish).await.is_err() {
        tracing::warn!(
            deadline_seconds = deadline.as_secs(),
            "graceful-shutdown deadline elapsed"
        );
    }
    finished.cancel();
    background.close();
    // Only closing sockets is left.
    let _ = timeout(Duration::from_millis(500), background.wait()).await;
    failure.map_or(Ok(()), Err)
}

/// Applies embedded database migrations and closes the migration pool.
///
/// # Errors
///
/// Returns a redacted database or migration error.
pub async fn run_migrations(settings: MigrationSettings) -> AppResult<()> {
    tracing::info!("DM database migration started");
    PostgresStore::migrate_from_settings(&settings).await?;
    tracing::info!("DM database migration completed");
    Ok(())
}

fn new_instance_id() -> Arc<str> {
    Arc::from(Uuid::now_v7().to_string())
}

fn map_server_result(result: std::io::Result<()>) -> anyhow::Result<()> {
    result.map_err(|error| {
        tracing::error!(
            failure = "server_runtime",
            error_kind = ?error.kind(),
            "DM API stopped unexpectedly"
        );
        anyhow::anyhow!("DM API server stopped unexpectedly")
    })
}

/// Builds the Ting worker: a publisher over a prewarmed socket when DM has a Ting to send to,
/// otherwise a worker that marks handoffs discarded. Never owns recipient-facing sockets.
pub(crate) fn build_ting_worker(
    state: &AppState,
    cancellation: CancellationToken,
) -> TingDeliveryWorker {
    use crate::infrastructure::{ting::TingSocket, ting_publisher::ProofTingPublisher};
    let publisher = state.settings.ting.base_url.clone().map(|base_url| {
        let socket = TingSocket::start(base_url, &state.settings.ting, cancellation);
        Arc::new(ProofTingPublisher::new(
            state.identity.clone(),
            socket,
            state.settings.ting.app_id.clone(),
        )) as crate::infrastructure::ting::SharedTingPublisher
    });
    TingDeliveryWorker::new(state.clone(), publisher)
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::{map_server_result, new_instance_id};

    #[test]
    fn instance_ids_are_uuid_v7() {
        assert!(Uuid::parse_str(&new_instance_id()).is_ok_and(|id| id.get_version_num() == 7));
    }

    #[test]
    fn listener_errors_are_redacted_at_the_process_boundary() {
        let result = map_server_result(Err(std::io::Error::other(
            "postgres://user:password@example.invalid/database",
        )));
        assert!(result.is_err_and(|error| !error.to_string().contains("password")));
    }
}
