//! What the database user of the programs that serve may do.
//!
//! The rules are one file, `deploy/runtime-grants.sql`. An operator can run it with `psql`;
//! `dm-migrate` runs the same statements itself when `DM_RUNTIME_DATABASE_ROLE` names the user.

use anyhow::{Context as _, bail, ensure};
use sqlx::AssertSqlSafe;

use super::PostgresStore;

const FILE: &str = include_str!("../../../deploy/runtime-grants.sql");
const VARIABLE: &str = ":\"runtime_role\"";

impl PostgresStore {
    /// Whether `role` can be given the rights of the runtime user: it exists and is a plain
    /// user, which could not change tables or skip a rule by itself.
    ///
    /// # Errors
    /// Says what is wrong with the user, or that the database failed.
    pub(super) async fn check_runtime_role(&self, role: &str) -> anyhow::Result<()> {
        let plain: Option<bool> = sqlx::query_scalar(
            "SELECT NOT (rolsuper OR rolbypassrls OR rolcreaterole OR rolcreatedb)
                AND NOT pg_catalog.pg_has_role(oid, current_user, 'MEMBER')
             FROM pg_catalog.pg_roles WHERE rolname = $1",
        )
        .bind(role)
        .fetch_optional(self.pool())
        .await?;
        match plain {
            Some(true) => Ok(()),
            Some(false) => bail!(
                "the database user {role:?} (DM_RUNTIME_DATABASE_ROLE) must be a plain one: no special rights, and not the owner of the tables or a member of it"
            ),
            None => bail!("the database user {role:?} (DM_RUNTIME_DATABASE_ROLE) does not exist"),
        }
    }

    /// Gives `role` the rights in `deploy/runtime-grants.sql`, all at once: a program that runs
    /// as this user meanwhile never misses one. Running it again changes nothing.
    ///
    /// # Errors
    /// With nothing changed, when this connection does not own everything the rights are for.
    pub(super) async fn grant_runtime_role(&self, role: &str) -> anyhow::Result<()> {
        let statements = statements(FILE, role)?;
        let mut tx = self.pool().begin().await?;
        sqlx::query(
            "SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtext('dm-runtime-rights'))",
        )
        .execute(&mut *tx)
        .await?;
        // PostgreSQL only warns when somebody else than the owner gives or takes a right.
        let foreign: Vec<String> = sqlx::query_scalar(
            "SELECT thing FROM (
                SELECT nspname::text AS thing, nspowner AS owner FROM pg_catalog.pg_namespace
                    WHERE nspname IN ('dm', 'dm_private')
                UNION ALL SELECT pg_catalog.format('%I.%I', n.nspname, c.relname), c.relowner
                    FROM pg_catalog.pg_class c JOIN pg_catalog.pg_namespace n ON n.oid = c.relnamespace
                    WHERE c.relkind IN ('r', 'p', 'v', 'm')
                        AND (n.nspname = 'dm' OR (n.nspname = 'public' AND c.relname = '_sqlx_migrations'))
                UNION ALL SELECT pg_catalog.format('%I.%I()', n.nspname, p.proname), p.proowner
                    FROM pg_catalog.pg_proc p JOIN pg_catalog.pg_namespace n ON n.oid = p.pronamespace
                    WHERE n.nspname IN ('dm', 'dm_private')
             ) AS things WHERE NOT pg_catalog.pg_has_role(owner, 'USAGE') ORDER BY thing LIMIT 5",
        )
        .fetch_all(&mut *tx)
        .await?;
        ensure!(
            foreign.is_empty(),
            "the user that migrates must own everything in the schemas dm and dm_private, but not: {}",
            foreign.join(", ")
        );
        sqlx::raw_sql(AssertSqlSafe(statements))
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }
}

/// The SQL of the file for `role`: without the lines at its top that only `psql` understands,
/// and with its variable filled in as `psql` does it, as a quoted identifier.
fn statements(file: &str, role: &str) -> anyhow::Result<String> {
    let (_, rules) = file
        .split_once("\n\\endif\n")
        .context("deploy/runtime-grants.sql does not begin with its psql check")?;
    let parts: Vec<&str> = rules.split(VARIABLE).collect();
    ensure!(parts.len() > 1, "deploy/runtime-grants.sql names no user");
    for line in parts.iter().flat_map(|part| part.lines()) {
        ensure!(
            !needs_psql(line),
            "deploy/runtime-grants.sql holds something only psql understands: {line:?}"
        );
    }
    Ok(parts.join(&format!("\"{}\"", role.replace('"', "\"\""))))
}

/// A backslash command, or a variable (`:name`, `:'name'`, `:"name"`, `:{?name}`), which a cast
/// (`::text`) is not.
fn needs_psql(line: &str) -> bool {
    let mut before = ' ';
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        let variable = character == ':'
            && before != ':'
            && characters
                .peek()
                .is_some_and(|next| next.is_alphabetic() || "_'\"{".contains(*next));
        if character == '\\' || variable {
            return true;
        }
        before = character;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::{FILE, statements};

    #[test]
    fn the_file_becomes_plain_sql_with_the_name_inside_its_quotes() -> anyhow::Result<()> {
        let sql = statements(FILE, "dm_runtime")?;
        assert!(sql.contains(r#"GRANT USAGE ON SCHEMA dm TO "dm_runtime";"#));
        assert!(
            sql.contains(r#"REVOKE ALL PRIVILEGES ON TABLE dm.system_events FROM "dm_runtime";"#)
        );
        assert_eq!(
            sql.matches("\"dm_runtime\"").count(),
            FILE.matches(":\"runtime_role\"").count()
        );
        let odd = statements(FILE, r#"a"; DROP SCHEMA dm; --"#)?;
        assert!(odd.contains(r#"ON SCHEMA dm TO "a""; DROP SCHEMA dm; --";"#));
        Ok(())
    }

    #[test]
    fn what_only_psql_understands_stops_it() {
        let file = |rest: &str| {
            format!(
                "\\if :{{?runtime_role}}\n\\else\n\\endif\nGRANT x TO :\"runtime_role\";\n{rest}"
            )
        };
        assert!(statements(&file("SELECT 1::text; -- a note: fine"), "a").is_ok());
        for left in [
            "\\echo done",
            "GRANT x TO :\"other\";",
            "SELECT :'runtime_role';",
            "SELECT :runtime_role;",
            "SELECT 1 \\gset",
        ] {
            assert!(statements(&file(left), "a").is_err(), "{left}");
        }
        assert!(statements("GRANT x TO y;", "a").is_err());
        assert!(statements("\\if x\n\\endif\nGRANT x TO y;", "a").is_err());
    }
}
