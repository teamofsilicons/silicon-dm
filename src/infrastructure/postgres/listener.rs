//! Keep each LISTEN session live independently of the query pool and worker schedules.

use std::{future::pending, sync::Mutex, time::Duration};

use sqlx::postgres::PgListener;
use tokio::time::{Instant, MissedTickBehavior, interval_at, sleep, timeout};

use super::{
    PostgresStore, delivery::DELIVERY_NOTIFICATION_CHANNEL, speech::SPEECH_NOTIFICATION_CHANNEL,
};

const PROBE_INTERVAL: Duration = Duration::from_secs(5);
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const INITIAL_RETRY: Duration = Duration::from_millis(250);
const MAX_RETRY: Duration = Duration::from_secs(5);
const ALERT_AFTER: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug)]
pub(crate) enum Listener {
    Sync,
    Ting,
    Speech,
}

impl Listener {
    fn channel(self) -> &'static str {
        match self {
            Self::Sync | Self::Ting => DELIVERY_NOTIFICATION_CHANNEL,
            Self::Speech => SPEECH_NOTIFICATION_CHANNEL,
        }
    }
}

#[derive(Default)]
pub(super) struct Health(Mutex<[Option<Instant>; 3]>);

impl Health {
    fn set(&self, role: Listener, success: Option<Instant>) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)[role as usize] = success;
    }
}

impl PostgresStore {
    /// Keep this separate from readiness. Even if every listener is down, DM can serve
    /// requests and scan durable queues. A stalled task also ages out of the healthy state.
    pub(crate) fn listener_status(&self) -> String {
        if self.pool.options().get_max_connections() < 2 {
            return "polling".to_owned();
        }
        let last = *self
            .listener_health
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let status = |role: Listener| {
            if last[role as usize].is_some_and(|t| t.elapsed() <= PROBE_INTERVAL + PROBE_TIMEOUT) {
                "ok"
            } else {
                "degraded"
            }
        };
        format!(
            "sync={}, ting={}, speech={}",
            status(Listener::Sync),
            status(Listener::Ting),
            status(Listener::Speech)
        )
    }

    /// A new subscription is itself a wakeup (None). Notifications committed in the gap
    /// are gone, so the caller must consult durable state once LISTEN has taken effect.
    pub(crate) async fn listen(&self, role: Listener, mut wake: impl FnMut(Option<&str>)) {
        let mut retry = INITIAL_RETRY;
        let mut down_since = None;
        let mut alerted = false;
        loop {
            // The pool's acquisition timeout alone does not bound the LISTEN command.
            let opening = timeout(
                self.pool.options().get_acquire_timeout(),
                self.dedicated_listener(role.channel()),
            );
            let reason = match opening.await {
                Ok(Ok(Some(mut listener))) => {
                    // Surface disconnects instead of transparently losing notifications.
                    listener.eager_reconnect(false);
                    self.listener_health.set(role, Some(Instant::now()));
                    if down_since.take().is_some() {
                        tracing::info!(?role, "PostgreSQL listener restored");
                    }
                    alerted = false;
                    retry = INITIAL_RETRY;
                    wake(None);
                    self.receive(role, &mut listener, &mut wake).await
                }
                Ok(Ok(None)) => return pending().await,
                Ok(Err(_)) => "subscribe_failed",
                Err(_) => "subscribe_timeout",
            };
            self.listener_health.set(role, None);
            let since = down_since.get_or_insert_with(|| {
                tracing::warn!(
                    ?role,
                    reason,
                    "PostgreSQL listener unavailable, polling continues while reconnecting"
                );
                Instant::now()
            });
            if !alerted && since.elapsed() >= ALERT_AFTER {
                tracing::error!(
                    ?role,
                    reason,
                    "PostgreSQL listener unavailable for 30 seconds, check database connectivity"
                );
                alerted = true;
            }
            sleep(retry).await;
            retry = (retry * 2).min(MAX_RETRY);
        }
    }

    async fn receive(
        &self,
        role: Listener,
        listener: &mut PgListener,
        wake: &mut impl FnMut(Option<&str>),
    ) -> &'static str {
        let mut probe = interval_at(Instant::now() + PROBE_INTERVAL, PROBE_INTERVAL);
        probe.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                biased;
                _ = probe.tick() => {
                    // A quiet channel is normal. Check the subscription on this exact socket.
                    // SQLx buffers notifications arriving during the query for try_recv.
                    let check = sqlx::query_scalar::<_, bool>(
                        "SELECT EXISTS (SELECT 1 FROM pg_listening_channels() AS c(name) WHERE name = $1)"
                    ).bind(role.channel()).fetch_one(&mut *listener);
                    match timeout(PROBE_TIMEOUT, check).await {
                        Ok(Ok(true)) => self.listener_health.set(role, Some(Instant::now())),
                        Ok(Ok(false)) => return "subscription_lost",
                        Ok(Err(_)) => return "probe_failed",
                        Err(_) => return "probe_timeout",
                    }
                }
                received = listener.try_recv() => match received {
                    Ok(Some(notification)) => wake(Some(notification.payload())),
                    Ok(None) | Err(_) => return "disconnected",
                },
            }
        }
    }
}
