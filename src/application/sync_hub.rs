//! Wakes long-polling `/api/v1/sync` requests. One Postgres `LISTEN dm_delivery` per
//! process fans notifications out to waiting requests. A shared check of the durable
//! stream heads also covers a notification lost before a broken connection is detected.

use std::{sync::Arc, time::Duration};

use dashmap::DashMap;
use tokio::{
    sync::broadcast,
    time::{Instant, MissedTickBehavior, interval, timeout_at},
};
use tokio_util::sync::CancellationToken;

use crate::{
    domain::ActorRef,
    infrastructure::postgres::{Listener, PostgresStore},
};

/// Multiple devices at the same position need only one check. A request that goes
/// away while waiting must stop costing us reads, even on cancellation.
type Waiters = DashMap<(ActorRef, i64), usize>;

struct Waiting<'a> {
    waiters: &'a Waiters,
    key: (ActorRef, i64),
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.waiters.remove_if_mut(&self.key, |_, count| {
            *count -= 1;
            *count == 0
        });
    }
}

/// Fan-out of "something new for this account" signals. None signals every account.
#[derive(Clone)]
pub struct SyncHub {
    sender: broadcast::Sender<Option<Arc<str>>>,
    presence: broadcast::Sender<Arc<str>>,
    waiters: Arc<Waiters>,
}

impl Default for SyncHub {
    fn default() -> Self {
        let (sender, _) = broadcast::channel(4096);
        Self {
            sender,
            presence: broadcast::channel(4096).0,
            waiters: Arc::default(),
        }
    }
}

impl SyncHub {
    /// Starts listening before reading, so an intervening commit cannot be missed.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Option<Arc<str>>> {
        self.sender.subscribe()
    }

    pub(crate) fn presence_changes(&self) -> broadcast::Receiver<Arc<str>> {
        self.presence.subscribe()
    }

    /// Signals waiters of `account`.
    pub fn publish(&self, account: &str) {
        let _ = self.sender.send(Some(Arc::from(account)));
    }

    /// Return on a matching notification, a resubscription, lag or timeout. In all
    /// four cases the caller reads the feed again under the account's permissions.
    pub async fn wait_for(
        &self,
        mut receiver: broadcast::Receiver<Option<Arc<str>>>,
        actor: &ActorRef,
        position: i64,
        deadline: Instant,
    ) {
        let key = (actor.clone(), position);
        *self.waiters.entry(key.clone()).or_default() += 1;
        let _waiting = Waiting {
            waiters: &self.waiters,
            key,
        };
        while Instant::now() < deadline {
            match timeout_at(deadline, receiver.recv()).await {
                Ok(Ok(Some(id))) if &*id != actor.id.as_str() => {}
                _ => return,
            }
        }
    }

    /// Run the two sources independently. The fallback must keep running through
    /// reconnects, a hung probe, and on installations with no listener at all.
    pub async fn run(self, store: PostgresStore, cancellation: CancellationToken) {
        tokio::select! {
            () = cancellation.cancelled() => {},
            () = self.recheck(&store) => {},
            () = store.listen(Listener::Sync, |payload| {
                let Some(payload) = payload else {
                    let _ = self.sender.send(None);
                    return;
                };
                // The Ting trigger also sends a plain schema name on this channel.
                if let Ok(value) = serde_json::from_str::<serde_json::Value>(payload)
                {
                    if let Some(account) = value.get("account").and_then(serde_json::Value::as_str) {
                        self.publish(account);
                    } else if let Some(peer) = value.get("presence").and_then(serde_json::Value::as_str) {
                        let _ = self.presence.send(Arc::from(peer));
                    }
                }
            }) => {},
        }
    }

    async fn recheck(&self, store: &PostgresStore) {
        let mut poll = interval(Duration::from_secs(1));
        poll.set_missed_tick_behavior(MissedTickBehavior::Skip);
        let mut next = Instant::now();
        loop {
            let tick = poll.tick().await;
            if tick < next && store.sync_listening() {
                continue;
            }
            // A half-open LISTEN can look healthy until the probe times out.
            // Bound the wait even in that window. No waiters means no SQL.
            next = tick + Duration::from_secs(3);
            let waiting: Vec<_> = self
                .waiters
                .iter()
                .map(|entry| entry.key().clone())
                .collect();
            for batch in waiting.chunks(512) {
                match store.changed_streams(batch).await {
                    Ok(accounts) => {
                        for account in accounts {
                            self.publish(&account);
                        }
                    }
                    Err(error) => {
                        tracing::warn!(
                            code = error.code(),
                            "sync stream check failed, retrying next tick"
                        );
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{ActorId, ActorType};

    #[tokio::test]
    async fn devices_share_a_check_until_the_last_wait_ends() {
        let hub = SyncHub::default();
        let actor = ActorRef {
            actor_type: ActorType::Silicon,
            id: ActorId::from_storage_key("Lb1".to_owned()),
        };
        let deadline = Instant::now() + Duration::from_secs(30);
        let wait = || Box::pin(hub.wait_for(hub.subscribe(), &actor, 3, deadline));
        let mut first = wait();
        let mut second = wait();
        assert!(futures::poll!(&mut first).is_pending());
        assert!(futures::poll!(&mut second).is_pending());
        assert_eq!(hub.waiters.len(), 1);
        drop(first);
        assert_eq!(hub.waiters.len(), 1);
        hub.publish("someone-else");
        assert!(futures::poll!(&mut second).is_pending());
        let _ = hub.sender.send(None);
        assert!(futures::poll!(&mut second).is_ready());
        assert!(hub.waiters.is_empty());
    }
}
