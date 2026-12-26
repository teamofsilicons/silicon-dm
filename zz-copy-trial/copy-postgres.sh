#!/usr/bin/env bash
# Copies one Postgres database into an EMPTY one and proves that nothing is missing: every table, row, counter, extension, row rule and right.
# It only reads the old one, and never overwrites or deletes anything in the new one. How to use it: move/README.md.
#
#   OLD_URL=... NEW_URL=... move/copy-postgres.sh FOLDER          the whole copy
#   OLD_URL=...             move/copy-postgres.sh take FOLDER     only the first half: old database into the folder
#   NEW_URL=...             move/copy-postgres.sh put FOLDER      only the second half: folder into the new database, and the proof
#   OLD_URL=...             move/copy-postgres.sh still FOLDER    did anybody write to the old one since then?
#   NEW_URL=...             move/copy-postgres.sh rights FOLDER   after the app's `migrate`: does every user have its old rights again?
#
#   PRACTICE=yes      the old program may keep running. The copy shows one single moment
#   RIGHTS=keep       copy the rights of the other database users too. They must exist in the new database under the same names
#   OTHER_SORTING=yes the new database may sort text in another way
#   JOBS=2            how many tables at the same time
#
# Exit codes: 0 copied and proven, 1 not the same, 2 stopped before anything was changed. After an error: new empty database, start again.
set -euo pipefail; umask 077; . "$(cd "$(dirname "$0")" && pwd)/facts.sh"
do=all; case "${1:-}" in all|take|put|still|rights) do="$1"; shift;; esac
d="${1:?the folder for the copy is missing}"; began=$SECONDS
stop() { echo "STOPPED: $*"; exit 2; }
old() { : "${OLD_URL:?OLD_URL is missing}"; }; new() { : "${NEW_URL:?NEW_URL is missing}"; }
[ "$do" = put ] || [ "$do" = rights ] || old; [ "$do" = take ] || [ "$do" = still ] || new
major() { sql -d "$1" -c 'show server_version_num' | sed 's/....$//'; }
tool=$(pg_dump --version | sed -E 's/[^0-9]*([0-9]+).*/\1/')

take() {
  [ ! -e "$d/old.content" ] && [ ! -e "$d/dump" ] || stop "$d already holds a copy. Choose a new folder."
  mkdir -p "$d"; local version others
  version=$(major "$OLD_URL"); [ "$tool" -ge "$version" ] || stop "the old database is Postgres $version, but pg_dump here is $tool. Use $version or newer."
  others=$(sql -d "$OLD_URL" -c "select count(*) from pg_stat_activity where datname = current_database() and pid <> pg_backend_pid() and backend_type = 'client backend'")
  [ "$others" = 0 ] || [ "${PRACTICE:-}" = yes ] || stop "$others other connections to the old database. Stop its programs first, or say PRACTICE=yes."
  [ "$(sql -d "$OLD_URL" -c 'select count(*) from pg_largeobject_metadata')" = 0 ] || stop "the old database holds large objects, and nobody has tested them with this tool."
  [ "$(sql -d "$OLD_URL" -c "select count(*) from pg_class where relkind = 'f'")" = 0 ] || stop "the old database holds foreign tables. Their rows are somewhere else."
  echo "$version" > "$d/old.version"; writes "$OLD_URL" > "$d/old.writes"; counters "$OLD_URL" > "$d/old.counters"; extensions "$OLD_URL" > "$d/old.extensions"
  language "$OLD_URL" > "$d/old.language"; rights "$OLD_URL" > "$d/old.rights"; rule_users "$OLD_URL" > "$d/old.rule-users"
  # One connection holds a frozen moment. The copy and the fingerprints both look at it, so they fit together even while people work.
  rm -f "$d/pipe"; mkfifo "$d/pipe"; sql -d "$OLD_URL" < "$d/pipe" > "$d/moment" & local holder=$!; exec 3> "$d/pipe"; rm "$d/pipe"
  trap 'exec 3>&-' EXIT
  echo "set idle_in_transaction_session_timeout = 0; begin isolation level repeatable read, read only; select pg_export_snapshot();" >&3
  for _ in $(seq 1 150); do [ -s "$d/moment" ] && break; kill -0 "$holder" 2>/dev/null || break; sleep 0.2; done
  SNAPSHOT=$(cat "$d/moment"); export SNAPSHOT; [ -n "$SNAPSHOT" ] || stop "the old database gave no frozen moment."
  content "$OLD_URL" > "$d/content.part" & local a=$!
  shape "$OLD_URL" > "$d/old.shape" & local b=$!
  PGOPTIONS='-c default_transaction_read_only=on -c row_security=off -c statement_timeout=0' pg_dump --format=directory --jobs="${JOBS:-2}" --snapshot="$SNAPSHOT" --file="$d/dump" "$OLD_URL"
  wait "$a"; wait "$b"; exec 3>&-; trap - EXIT; wait "$holder"; unset SNAPSHOT; rm "$d/moment"
  [ -s "$d/content.part" ] || stop "the old database has no tables. Is the address right?"
  mv "$d/content.part" "$d/old.content" # exists only when everything before it worked
  [ "${PRACTICE:-}" = yes ] || still
  server_numbers "$OLD_URL" > "$d/server-numbers.txt"; [ ! -s "$d/server-numbers.txt" ] || { echo "ASK THE APP'S MANAGER: these use numbers of the old server, and a new server counts from the beginning:"; sed 's/^/  /' "$d/server-numbers.txt"; }
  echo "Taken: $(wc -l < "$d/old.content" | tr -d ' ') tables, $(awk -F'\t' '{s+=$2} END{print s+0}' "$d/old.content") rows, $(du -sh "$d/dump" | cut -f1 | tr -d ' ') packed, $((SECONDS-began)) seconds."
}

still() {
  sleep 2 # Postgres counts writes with up to a second of delay
  [ "$(writes "$OLD_URL")" = "$(cat "$d/old.writes")" ] || { echo "SOMEBODY WROTE to the old database after the copy began. Find the program, stop it, and copy again."; exit 1; }
}

put() {
  [ -e "$d/old.content" ] || stop "$d holds no finished copy."
  local found missing me left version; version=$(major "$NEW_URL")
  [ "$version" -ge "$(cat "$d/old.version")" ] || stop "the new database is Postgres $version, older than the old one ($(cat "$d/old.version"))."
  [ "$tool" -ge "$version" ] || stop "the new database is Postgres $version, but pg_restore here is $tool."
  found=$(sql -d "$NEW_URL" -c "select count(*) from pg_class c join pg_namespace n on n.oid = c.relnamespace where c.relkind in ('r','p','v','m','S') and $(ours n.nspname)
    and not exists (select 1 from pg_depend d where d.objid = c.oid and d.deptype = 'e')")
  [ "$found" = 0 ] || stop "the new database is not empty ($found objects). Nothing was changed."
  language "$NEW_URL" > "$d/new.language"
  [ "$(head -1 "$d/old.language")" = "$(head -1 "$d/new.language")" ] || stop "old and new use a different $(head -1 "$d/old.language") / $(head -1 "$d/new.language"). Make the new one with move/new-database.sh."
  cmp -s "$d/old.language" "$d/new.language" || [ "${OTHER_SORTING:-}" = yes ] || stop "text is sorted differently. Old: $(sed -n '2s/sorting.//p' "$d/old.language"). New: $(sed -n '2s/sorting.//p' "$d/new.language"). Make the new one with move/new-database.sh, or say OTHER_SORTING=yes."
  missing=$(join -v1 <(cut -f1 "$d/old.extensions" | sort) <(sql -d "$NEW_URL" -c 'select name from pg_available_extensions' | sort) | xargs); [ -z "$missing" ] || stop "the new server doesn't offer these extensions: $missing"
  { cat "$d/old.rule-users"; [ "${RIGHTS:-}" != keep ] || cut -f3 "$d/old.rights" | grep -vx everybody || true; } | sort -u > "$d/users"
  missing=$(join -v1 "$d/users" <(sql -d "$NEW_URL" -c 'select rolname from pg_roles' | sort) | xargs); [ -z "$missing" ] || stop "these users must exist in the new database first: $missing"
  me=$(sql -d "$NEW_URL" -c 'select pg_get_userbyid(datdba) from pg_database where datname = current_database()')
  pg_restore -l "$d/dump" > "$d/list.all"; grep -v ' DEFAULT ACL ' "$d/list.all" > "$d/list" || true; grep ' DEFAULT ACL ' "$d/list.all" > "$d/list.later" || true
  restore() { pg_restore --no-owner $([ "${RIGHTS:-}" = keep ] || echo --no-privileges) --use-list="$d/list" --exit-on-error --single-transaction --dbname="$NEW_URL" "$@" "$d/dump"; }
  # First tables and rows, then the comparison, then indexes, triggers and row rules. In this order, because later not even the owner may see
  # all rows of a protected table.
  restore --section=pre-data --section=data
  content "$NEW_URL" > "$d/new.content"; differences "$d" || { echo "NOT THE SAME. Don't use this copy."; exit 1; }
  restore --section=post-data
  shape "$NEW_URL" > "$d/new.shape"; counters "$NEW_URL" > "$d/new.counters"; extensions "$NEW_URL" > "$d/new.extensions"
  differences "$d" || { echo "NOT THE SAME. Don't use this copy."; exit 1; }
  left=$(cut -f3 "$d/old.rights" | sort -u | grep -vxF "$me" | xargs || true)
  if [ "${RIGHTS:-}" = keep ]; then later_rights; rights_back || exit 1
  elif [ -n "$left" ]; then echo "Left out: rights of $left. The app's \`migrate\` or its own file has to give them. Then check with: rights $d"; fi
  psql -X -v ON_ERROR_STOP=1 -q -d "$NEW_URL" -c 'set client_min_messages = error' -c 'analyze'
  echo "PROVEN THE SAME: $(wc -l < "$d/new.content" | tr -d ' ') tables, $(awk -F'\t' '{s+=$2} END{print s+0}' "$d/new.content") rows, $(wc -l < "$d/new.counters" | tr -d ' ') counters, $(grep -c 'Type: POLICY' "$d/new.shape" || true) row rules, $((SECONDS-began)) seconds."
}

# Rights for tables that are made later belong to the user who makes them. Here everything has one new owner, so they are set for that one.
later_rights() {
  [ -s "$d/list.later" ] || return 0
  pg_restore --use-list="$d/list.later" -f - "$d/dump" | grep '^ALTER DEFAULT PRIVILEGES ' | sed -E 's/^ALTER DEFAULT PRIVILEGES FOR ROLE ("([^"]|"")+"|[^ ]+) /ALTER DEFAULT PRIVILEGES /' > "$d/later.sql"
  psql -X -v ON_ERROR_STOP=1 -q --single-transaction -d "$NEW_URL" -f "$d/later.sql"
  echo "Rights for later tables of $(awk '{print $NF}' "$d/list.later" | sort -u | xargs) now count for tables that $me makes."
}

rights_back() {
  rights "$NEW_URL" > "$d/new.rights"; local gone me; me=$(sql -d "$NEW_URL" -c 'select pg_get_userbyid(datdba) from pg_database where datname = current_database()')
  gone=$(comm -23 <(sort "$d/old.rights") <(sort "$d/new.rights") | awk -F'\t' -v me="$me" '$3 != me') # the owner has every right anyway
  [ -z "$gone" ] && { echo "All $(wc -l < "$d/old.rights" | tr -d ' ') old rights are there."; return 0; }
  echo "MISSING RIGHTS (thing, name, user, right, may pass it on):"; head -20 <<< "$gone"; return 1
}

case "$do" in all) take; put; [ "${PRACTICE:-}" = yes ] || still;; take) take;; put) put;; rights) rights_back;; still) still; echo "Nobody wrote to the old database since the copy.";; esac
