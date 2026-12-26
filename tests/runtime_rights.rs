//! `dm-migrate` with `DM_RUNTIME_DATABASE_ROLE`: the user of the programs that serve gets the
//! rights in `deploy/runtime-grants.sql`, no more, and never misses one while it is repeated.
mod support;

use std::{num::NonZeroU32, time::Duration};

use secrecy::SecretString;
use silicon_dm::{
    bootstrap::run_migrations,
    config::{DatabaseSettings, MigrationSettings, RuntimeEnvironment},
};
use sqlx::{AssertSqlSafe, Connection as _, PgConnection, PgPool};
use support::{BoxError, TestDatabase};

/// A database that belongs to a plain user, and a second plain user for the programs.
struct TwoUsers {
    database: TestDatabase,
    admin: PgPool,
    owner: String,
    runtime: String,
    owner_url: String,
    runtime_url: String,
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

impl TwoUsers {
    async fn start() -> Result<Self, BoxError> {
        let database = TestDatabase::start().await?;
        let admin = PgPool::connect(&database.url).await?;
        let id = &uuid::Uuid::new_v4().simple().to_string()[..12];
        // A name that only a correctly quoted statement survives.
        let (owner, runtime) = (format!("dm_o_{id}"), format!("dm-\"r\" {id}"));
        let as_user = |name: &str| -> Result<String, BoxError> {
            let mut url = url::Url::parse(&database.url)?;
            url.set_username(name).map_err(|()| "user name")?;
            url.set_password(Some("test")).map_err(|()| "password")?;
            Ok(url.to_string())
        };
        let (owner_url, runtime_url) = (as_user(&owner)?, as_user(&runtime)?);
        let name: String = sqlx::query_scalar("SELECT current_database()::text")
            .fetch_one(&admin)
            .await?;
        for statement in [
            format!("CREATE ROLE {} LOGIN PASSWORD 'test'", quoted(&owner)),
            format!("CREATE ROLE {} LOGIN PASSWORD 'test'", quoted(&runtime)),
            format!(
                "ALTER DATABASE {} OWNER TO {}",
                quoted(&name),
                quoted(&owner)
            ),
        ] {
            sqlx::query(AssertSqlSafe(statement))
                .execute(&admin)
                .await?;
        }
        Ok(Self {
            database,
            admin,
            owner,
            runtime,
            owner_url,
            runtime_url,
        })
    }

    fn settings(&self, runtime_role: Option<&str>) -> Result<MigrationSettings, BoxError> {
        Ok(MigrationSettings {
            environment: RuntimeEnvironment::Test,
            database: DatabaseSettings {
                url: SecretString::from(self.owner_url.clone()),
                max_connections: NonZeroU32::new(2).ok_or("pool size")?,
                min_connections: 0,
                acquire_timeout: Duration::from_secs(10),
                statement_timeout: Duration::from_secs(10),
                shared_listener: false,
            },
            runtime_role: runtime_role.map(str::to_owned),
            log_filter: "warn".to_owned(),
        })
    }

    async fn close(self) -> Result<(), BoxError> {
        for user in [&self.runtime, &self.owner] {
            sqlx::query(AssertSqlSafe(format!(
                "DROP OWNED BY {} CASCADE",
                quoted(user)
            )))
            .execute(&self.admin)
            .await?;
        }
        sqlx::query("DO $$ BEGIN EXECUTE format('ALTER DATABASE %I OWNER TO CURRENT_USER', current_database()); END $$")
        .execute(&self.admin)
        .await?;
        for user in [&self.runtime, &self.owner] {
            sqlx::query(AssertSqlSafe(format!("DROP ROLE {}", quoted(user))))
                .execute(&self.admin)
                .await?;
        }
        self.admin.close().await;
        self.database.close().await
    }
}

/// The code of the error `statement` ends with, if any.
async fn refused(connection: &mut PgConnection, statement: &'static str) -> Option<String> {
    let error = sqlx::raw_sql(statement).execute(connection).await.err()?;
    Some(
        error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code)
            .map_or_else(|| error.to_string(), std::borrow::Cow::into_owned),
    )
}

#[tokio::test]
async fn migrate_gives_the_runtime_user_its_rights_and_no_more() -> Result<(), BoxError> {
    let database = TwoUsers::start().await?;
    let settings = || database.settings(Some(&database.runtime));
    run_migrations(settings()?).await?;
    run_migrations(settings()?).await?;

    let mut owner = PgConnection::connect(&database.owner_url).await?;
    let mut runtime = PgConnection::connect(&database.runtime_url).await?;
    // As a later migration does, before anybody sets rights again.
    sqlx::raw_sql("CREATE TABLE dm.of_a_later_migration (id int)")
        .execute(&mut owner)
        .await?;
    for allowed in [
        "SELECT FROM public._sqlx_migrations",
        "INSERT INTO dm.leases VALUES ('a', gen_random_uuid(), now())",
        "UPDATE dm.leases SET name = 'b'",
        "DELETE FROM dm.leases",
        "INSERT INTO dm.of_a_later_migration VALUES (1)",
        "SELECT FROM dm.accounts_uuid128_map",
    ] {
        assert_eq!(refused(&mut runtime, allowed).await, None, "{allowed}");
    }
    for forbidden in [
        "CREATE TABLE dm.mine (id int)",
        "CREATE TABLE public.mine (id int)",
        "ALTER TABLE dm.messages ADD mine int",
        "DROP TABLE dm.leases",
        "TRUNCATE dm.leases",
        "INSERT INTO dm.accounts_uuid128_map DEFAULT VALUES",
        "DELETE FROM dm.accounts_uuid128_map",
        "DELETE FROM dm.system_events",
        "INSERT INTO dm.system_events DEFAULT VALUES",
        "SELECT FROM dm.system_events",
        "DELETE FROM public._sqlx_migrations",
    ] {
        assert_eq!(
            refused(&mut runtime, forbidden).await.as_deref(),
            Some("42501"),
            "{forbidden}"
        );
    }

    // The old version goes on reading and writing while the next one migrates.
    let working = async {
        for _ in 0..400 {
            let error = refused(
                &mut runtime,
                "SELECT FROM dm.messages; DELETE FROM dm.leases",
            )
            .await;
            assert_eq!(error, None, "a right was missing for a moment");
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
        Ok::<_, BoxError>(())
    };
    let migrating = async {
        for _ in 0..5 {
            run_migrations(settings()?).await?;
        }
        Ok::<_, BoxError>(())
    };
    tokio::try_join!(working, migrating)?;
    owner.close().await?;
    runtime.close().await?;
    database.close().await
}

#[tokio::test]
async fn migrate_stops_loudly_when_it_cannot_set_the_rights() -> Result<(), BoxError> {
    let database = TwoUsers::start().await?;
    let whole = |error: silicon_dm::AppError| {
        let mut text = error.to_string();
        let mut cause = std::error::Error::source(&error);
        while let Some(next) = cause {
            text = format!("{text}: {next}");
            cause = next.source();
        }
        text
    };
    let tables = "SELECT count(*) FROM pg_tables WHERE schemaname = 'dm'";
    for (role, reason) in [
        ("nobody_has_this_name", "does not exist"),
        (database.owner.as_str(), "must be a plain one"),
    ] {
        let error = run_migrations(database.settings(Some(role))?)
            .await
            .err()
            .map(whole)
            .ok_or("it must fail")?;
        assert!(error.contains(reason), "{error}");
        let made: i64 = sqlx::query_scalar(tables)
            .fetch_one(&database.admin)
            .await?;
        assert_eq!(made, 0, "nothing changes before the user is right");
    }

    // Without the setting the tables are made and rights are left alone.
    run_migrations(database.settings(None)?).await?;
    let may = "SELECT has_schema_privilege($1, 'dm', 'USAGE')";
    let allowed: bool = sqlx::query_scalar(may)
        .bind(&database.runtime)
        .fetch_one(&database.admin)
        .await?;
    assert!(!allowed);

    // Something in the schema that belongs to somebody else, whose rights would stay as they are.
    sqlx::raw_sql("CREATE TABLE dm.foreign_table (id int)")
        .execute(&database.admin)
        .await?;
    let error = run_migrations(database.settings(Some(&database.runtime))?)
        .await
        .err()
        .map(whole)
        .ok_or("it must fail")?;
    assert!(error.contains("dm.foreign_table"), "{error}");
    let allowed: bool = sqlx::query_scalar(may)
        .bind(&database.runtime)
        .fetch_one(&database.admin)
        .await?;
    assert!(!allowed, "all rights or none");
    sqlx::raw_sql("DROP TABLE dm.foreign_table")
        .execute(&database.admin)
        .await?;
    database.close().await
}
