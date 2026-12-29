//! Keep each LISTEN session live independently of the query pool and worker schedules.
//!
//! By default every role has a session of its own. A copy that may use few connections shares
//! one session between all of them (`DM_DATABASE_SHARED_LISTENER`).

use std::{
    future::pending,
    sync::{Arc, Mutex},
    time::Duration,
};

use sqlx::postgres::PgListener;
use tokio::sync::broadcast;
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

/// A notification (its channel and payload), or `None`: the session is new, so anything may
/// have been missed.
type Wakeup<'a> = Option<(&'a str, &'a str)>;

/// The one session's notifications, for every role in this process.
pub(super) type SharedWakeups = broadcast::Sender<Option<(Arc<str>, Arc<str>)>>;

impl Listener {
    const ALL: [Self; 3] = [Self::Sync, Self::Ting, Self::Speech];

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
    fn set(&self, roles: &[Listener], success: Option<Instant>) {
        let mut last = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for role in roles {
            last[*role as usize] = success;
        }
    }

    fn heard_lately(last: Option<Instant>) -> bool {
        last.is_some_and(|at| at.elapsed() <= PROBE_INTERVAL + PROBE_TIMEOUT)
    }

    /// Whether any session heard from PostgreSQL within its last probe.
    pub(super) fn any(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .any(|last| Self::heard_lately(*last))
    }
}

/// The channels these roles listen on, each once.
fn channels(roles: &[Listener]) -> Vec<&'static str> {
    let mut channels: Vec<_> = roles.iter().map(|role| role.channel()).collect();
    channels.sort_unstable();
    channels.dedup();
    channels
}

impl PostgresStore {
    pub(crate) fn sync_listening(&self) -> bool {
        let last = self
            .listener_health
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Health::heard_lately(last[Listener::Sync as usize])
    }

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
            if Health::heard_lately(last[role as usize]) {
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
        let Some(shared) = &self.shared_wakeups else {
            return self
                .hold_session(&[role], |wakeup| wake(wakeup.map(|(_, payload)| payload)))
                .await;
        };
        let mut wakeups = shared.subscribe();
        wake(None);
        loop {
            match wakeups.recv().await {
                Ok(Some((channel, payload))) => {
                    if &*channel == role.channel() {
                        wake(Some(&payload));
                    }
                }
                Ok(None) | Err(broadcast::error::RecvError::Lagged(_)) => wake(None),
                Err(broadcast::error::RecvError::Closed) => return pending().await,
            }
        }
    }

    /// Holds the one session that [`Self::listen`] shares. Returns at once when each role has
    /// its own.
    pub(crate) async fn run_shared_listener(&self) {
        let Some(shared) = &self.shared_wakeups else {
            return;
        };
        self.hold_session(&Listener::ALL, |wakeup| {
            // No receiver only means that nobody waits right now.
            let _ = shared
                .send(wakeup.map(|(channel, payload)| (Arc::from(channel), Arc::from(payload))));
        })
        .await;
    }

    async fn hold_session(&self, roles: &[Listener], mut wake: impl FnMut(Wakeup<'_>)) {
        let channels = channels(roles);
        let mut retry = INITIAL_RETRY;
        let mut down_since = None;
        let mut alerted = false;
        loop {
            // The pool's acquisition timeout alone does not bound the LISTEN command.
            let opening = timeout(
                self.pool.options().get_acquire_timeout(),
                self.dedicated_listener(&channels),
            );
            let reason = match opening.await {
                Ok(Ok(Some(mut listener))) => {
                    // Surface disconnects instead of transparently losing notifications.
                    listener.eager_reconnect(false);
                    self.listener_health.set(roles, Some(Instant::now()));
                    if down_since.take().is_some() {
                        tracing::info!(?roles, "PostgreSQL listener restored");
                    }
                    alerted = false;
                    retry = INITIAL_RETRY;
                    wake(None);
                    self.receive(roles, &channels, &mut listener, &mut wake)
                        .await
                }
                Ok(Ok(None)) => return pending().await,
                Ok(Err(_)) => "subscribe_failed",
                Err(_) => "subscribe_timeout",
            };
            self.listener_health.set(roles, None);
            let since = down_since.get_or_insert_with(|| {
                tracing::warn!(
                    ?roles,
                    reason,
                    "PostgreSQL listener unavailable, polling continues while reconnecting"
                );
                Instant::now()
            });
            if !alerted && since.elapsed() >= ALERT_AFTER {
                tracing::error!(
                    ?roles,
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
        roles: &[Listener],
        channels: &[&'static str],
        listener: &mut PgListener,
        wake: &mut impl FnMut(Wakeup<'_>),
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
                        "SELECT $1::text[] <@ ARRAY(SELECT name FROM pg_listening_channels() AS c(name))"
                    ).bind(channels).fetch_one(&mut *listener);
                    match timeout(PROBE_TIMEOUT, check).await {
                        Ok(Ok(true)) => self.listener_health.set(roles, Some(Instant::now())),
                        Ok(Ok(false)) => return "subscription_lost",
                        Ok(Err(_)) => return "probe_failed",
                        Err(_) => return "probe_timeout",
                    }
                }
                received = listener.try_recv() => match received {
                    Ok(Some(notification)) => {
                        wake(Some((notification.channel(), notification.payload())));
                    }
                    Ok(None) | Err(_) => return "disconnected",
                },
            }
        }
    }
}
