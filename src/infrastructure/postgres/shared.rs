//! What several copies of DM agree on, so that work is done once and a limit holds for the
//! whole service: leases and budgets in PostgreSQL. No connection is held while a lease is.

use std::{convert::Infallible, time::Duration};

use uuid::Uuid;

use super::{PostgresStore, map_constraint_error};
use crate::AppResult;

fn milliseconds(duration: Duration) -> i64 {
    i64::try_from(duration.as_millis()).unwrap_or(i64::MAX)
}

impl PostgresStore {
    /// Takes the lease `name` for `lasting`, unless another holder has it now.
    ///
    /// # Errors
    /// Database failures.
    pub async fn take_lease(&self, name: &str, lasting: Duration) -> AppResult<Option<Uuid>> {
        sqlx::query_scalar(
            "INSERT INTO leases AS held (name, holder, expires_at)
             VALUES ($1, $2, clock_timestamp() + $3 * interval '1 millisecond')
             ON CONFLICT (name) DO UPDATE SET holder = EXCLUDED.holder, expires_at = EXCLUDED.expires_at
             WHERE held.expires_at <= clock_timestamp()
             RETURNING holder",
        )
        .bind(name)
        .bind(Uuid::now_v7())
        .bind(milliseconds(lasting))
        .fetch_optional(self.pool())
        .await
        .map_err(map_constraint_error)
    }

    /// Keeps the lease for as long as this future runs, renewing it well before `lasting` ends.
    /// A renewal that fails is tried again: the next one may still be in time.
    pub(crate) async fn keep_lease(
        &self,
        name: &str,
        holder: Uuid,
        lasting: Duration,
    ) -> Infallible {
        loop {
            tokio::time::sleep(lasting / 3).await;
            let renewed = sqlx::query(
                "UPDATE leases SET expires_at = clock_timestamp() + $3 * interval '1 millisecond'
                 WHERE name = $1 AND holder = $2",
            )
            .bind(name)
            .bind(holder)
            .bind(milliseconds(lasting))
            .execute(self.pool())
            .await;
            if let Err(error) = renewed {
                tracing::warn!(
                    code = crate::AppError::database(error).code(),
                    "renewing a lease failed; trying again"
                );
            }
        }
    }

    /// Gives a lease back, so that nobody waits for it to end.
    ///
    /// # Errors
    /// Database failures.
    pub async fn release_lease(&self, name: &str, holder: Uuid) -> AppResult<()> {
        sqlx::query("DELETE FROM leases WHERE name = $1 AND holder = $2")
            .bind(name)
            .bind(holder)
            .execute(self.pool())
            .await
            .map_err(map_constraint_error)?;
        Ok(())
    }

    /// Whether timed work is this copy's to do now. The lease is not given back, so however
    /// many copies ask, one of them hears yes in each period.
    ///
    /// # Errors
    /// Database failures.
    pub async fn turn_is_ours(&self, work: &str, period: Duration) -> AppResult<bool> {
        // A little under the period, so a copy's own next tick finds the lease over.
        let lasting = period.saturating_sub(period / 10);
        Ok(self
            .take_lease(&format!("timed:{work}"), lasting)
            .await?
            .is_some())
    }

    /// Whether a lease is held now, by anybody.
    ///
    /// # Errors
    /// Database failures.
    pub async fn is_leased(&self, name: &str) -> AppResult<bool> {
        Ok(sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM leases WHERE name = $1 AND expires_at > clock_timestamp())",
        )
        .bind(name)
        .fetch_one(self.pool())
        .await?)
    }

    /// Removes leases that ended a while ago and were never given back.
    ///
    /// # Errors
    /// Database failures.
    pub async fn prune_leases(&self) -> AppResult<u64> {
        Ok(sqlx::query(
            "DELETE FROM leases WHERE expires_at < clock_timestamp() - interval '1 minute'",
        )
        .execute(self.pool())
        .await?
        .rows_affected())
    }

    /// Spends one unit of a budget that every copy shares and that refills to `per_minute` in
    /// a minute. `false`: nothing is left right now.
    ///
    /// # Errors
    /// Database failures.
    pub async fn spend(&self, budget: &str, per_minute: u32) -> AppResult<bool> {
        let spent: Option<f64> = sqlx::query_scalar(
            "INSERT INTO shared_budgets AS budget (name, tokens, refreshed_at)
             VALUES ($1, $2::double precision - 1, clock_timestamp())
             ON CONFLICT (name) DO UPDATE SET
                tokens = LEAST($2, budget.tokens
                    + GREATEST(EXTRACT(EPOCH FROM clock_timestamp() - budget.refreshed_at)::double precision, 0)
                        * $2 / 60) - 1,
                refreshed_at = clock_timestamp()
             WHERE LEAST($2, budget.tokens
                    + GREATEST(EXTRACT(EPOCH FROM clock_timestamp() - budget.refreshed_at)::double precision, 0)
                        * $2 / 60) >= 1
             RETURNING tokens",
        )
        .bind(budget)
        .bind(f64::from(per_minute))
        .fetch_optional(self.pool())
        .await
        .map_err(map_constraint_error)?;
        Ok(spent.is_some())
    }
}
