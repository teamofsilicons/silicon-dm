#!/usr/bin/env bash
# Makes one empty database and its users on the new server, sorted like the old one, and stores the sign-ins. It never touches one that exists.
#
#   ADMIN_URL=... HOST=... SECRETS=/silicon/production/hook move/new-database.sh hook LANGUAGE_FILE hook_migrator=HOOK_MIGRATOR_URL hook_api=DATABASE_URL ...
#
# The first user owns the database. After each "=" stands the name under which its address is stored: SECRETS/NAME. Nothing secret is printed.
# LANGUAGE_FILE is `old.language` from copy-postgres.sh take, or "-" for the server's own.
#   SKIPS_ROW_RULES="briefcase_worker"   users that may see all rows (BYPASSRLS)
#   CONNECTIONS=40                       most connections for each user
#   URL_TAIL='?sslmode=verify-full&sslrootcert=/certificates/rds.pem'
#   STORE='command'                      gets the name as last argument and the value on its input. Without it: AWS Parameter Store, encrypted
set -euo pipefail; umask 077; export LC_ALL=C
: "${ADMIN_URL:?}" "${HOST:?}" "${SECRETS:?}"; db="${1:?name of the database}"; like="${2:?language file or -}"; shift 2; [ $# -gt 0 ] || { sed -n 2,12p "$0"; exit 2; }
ok='^[a-z][a-z0-9_]{0,62}$'; tail="${URL_TAIL-?sslmode=verify-full&sslrootcert=/certificates/rds.pem}"
admin() { psql -X -v ON_ERROR_STOP=1 -qAt -d "$ADMIN_URL" "$@"; }
store() { if [ -n "${STORE:-}" ]; then $STORE "$1"; else aws ssm put-parameter --type SecureString --name "$1" --value file:///dev/stdin >/dev/null; fi; }
[[ "$db" =~ $ok ]] || { echo "STOPPED: a wrong database name"; exit 2; }
for u in "$@"; do [[ "${u%%=*}" =~ $ok && "$u" == *=?* ]] || { echo "STOPPED: \"$u\" is not user=NAME"; exit 2; }
  [ -z "$(admin -c "select 1 from pg_roles where rolname = '${u%%=*}'")" ] || { echo "STOPPED: the user ${u%%=*} exists already. Nothing was changed."; exit 2; }; done
[ -z "$(admin -c "select 1 from pg_database where datname = '$db'")" ] || { echo "STOPPED: the database $db exists already. Nothing was changed."; exit 2; }
words=""; if [ "$like" != - ]; then read -r c t < <(sed -n '2s/sorting.//p' "$like"); [ -n "$t" ] || { echo "STOPPED: $like is not a language file"; exit 2; }; words="encoding 'UTF8' lc_collate '$c' lc_ctype '$t'"; fi
owner="${1%%=*}"
for u in "$@"; do
  user="${u%%=*}"; password=$(head -c 512 /dev/urandom | base64 | tr -dc 'A-Za-z0-9' | cut -c1-40); [ "${#password}" = 40 ] || exit 1
  skips=nobypassrls; [[ " ${SKIPS_ROW_RULES:-} " == *" $user "* ]] && skips=bypassrls
  # The address is stored first. If that fails, there is no user nobody can sign in as.
  printf 'postgres://%s:%s@%s/%s%s' "$user" "$password" "$HOST" "$db" "$tail" | store "$SECRETS/${u#*=}"
  admin <<< "create role $user login nosuperuser nocreatedb nocreaterole $skips connection limit ${CONNECTIONS:-40} password '$password'; grant $user to current_user with set true, inherit false;"
done
admin -c "create database $db owner $owner template template0 $words"
admin -c "set role $owner" -c "revoke all on database $db from public"
for u in "$@"; do admin -c "set role $owner" -c "grant connect on database $db to ${u%%=*}"; done
echo "Made: database $db, users ${*%%=*}. Their addresses are stored under $SECRETS/."
