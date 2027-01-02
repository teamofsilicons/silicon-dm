#!/usr/bin/env bash
# Calls every route of DM over HTTP, against the finished pod image as two copies and the worker, with a real
# PostgreSQL 18 and stand-ins for the neighbours (neighbours.mjs). What it checks is in api-test/, one file per area;
# it keeps a list of the cases each route had and fails when a route of the router or of openapi.yaml lacks one.
#
#   deploy/pods/api-test.sh IMAGE            test this image (it builds nothing); takes a few minutes
#   COPIES=1 deploy/pods/api-test.sh IMAGE   the same with one copy; what needs two is named as skipped, not as passed
#   VERBOSE=1 deploy/pods/api-test.sh IMAGE  name every check, and every route with its cases
#   ONLY=groups,live … IMAGE                 only these areas, while writing one; never passes
#   KEEP=1 … IMAGE                           leave everything running at the end, to look around
#
# Ends with 0 only if every check passed. Everything it starts is called silicon-dm-api-*, publishes no port, and is
# removed at the end, also after a failure.
set -euo pipefail
image="${1:-}"
[ -n "$image" ] || { sed -n 2,14p "$0"; exit 2; }
docker image inspect "$image" >/dev/null 2>&1 || { echo "FAIL there is no image $image here"; exit 2; }
cd "$(dirname "$0")/../.."

N=silicon-dm-api
NODE=node:24-alpine
PG=postgres:18-alpine
case "${COPIES:-2}" in
  1) copies="one" ;;
  2) copies="one two" ;;
  *) echo "FAIL COPIES is 1 or 2"; exit 2 ;;
esac

clean() {
  for name in client migrate one two worker neighbours postgres; do docker rm -f -v "$N-$name" >/dev/null 2>&1 || true; done
  docker network rm "$N" >/dev/null 2>&1 || true
}
passed=""
finish() {
  local code=$?
  # Whatever ended this script, without the last line it did not pass.
  if [ -z "$passed" ] && [ "$code" -eq 0 ]; then code=1; fi
  if [ "$code" -ne 0 ]; then
    for name in $copies worker; do
      echo "--- last warnings of $name"; docker logs "$N-$name" 2>&1 | grep -E 'WARN|ERROR|panic' | tail -12 | cut -c1-400 || true
    done
  fi
  [ -n "${KEEP:-}" ] || clean
  exit "$code"
}
clean
trap finish EXIT
docker network create "$N" >/dev/null

# ------------------------------------------------------------------------------ PostgreSQL and its users
# The only place that knows them, as in two-copies.sh: the owner of the database, and the user the server and the worker
# sign in as. `migrate` gives that user its rights.
OWNER=dm
RUNTIME=dm_accounts_runtime
docker run -d --name "$N-postgres" --network "$N" --network-alias postgres -e POSTGRES_PASSWORD=postgres \
  --tmpfs /var/lib/postgresql "$PG" -c fsync=off -c log_statement=none >/dev/null
sql() { docker exec -i -e PGPASSWORD="${2:-postgres}" "$N-postgres" psql -qAt -h 127.0.0.1 -U "${1:-postgres}" -d "${3:-postgres}" -v ON_ERROR_STOP=1 "${@:4}"; }
for _ in $(seq 60); do sql <<<'SELECT 1' >/dev/null 2>&1 && break; sleep 1; done
sql <<SQL
CREATE ROLE $OWNER LOGIN PASSWORD 'owner-test';
CREATE ROLE $RUNTIME LOGIN PASSWORD 'runtime-test';
CREATE DATABASE dm OWNER $OWNER;
SQL

# --------------------------------------------------------------------------------------------------- the neighbours
docker run -d --name "$N-neighbours" --network "$N" --network-alias neighbours -v "$PWD":/repo:ro --read-only \
  -e STANDIN_HOST=0.0.0.0 -e NEIGHBOURS_ORIGIN=http://neighbours.localhost:9001 \
  -e DM_APP_SECRET=test-app-secret -e DM_ACCOUNTS_WEBHOOK_SECRET=whsec_test-webhook-secret \
  "$NODE" node /repo/deploy/pods/neighbours.mjs >/dev/null
neighbours="$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$N-neighbours")"

# As in two-copies.sh, with three differences: the app `interface` may do everything an app may for an account, the app
# `briefcase` may ask who is in a conversation, and an account may have 6,000 characters rendered a day, so that this
# limit is reached with two scripts.
pod=(--network "$N" --add-host "neighbours.localhost:$neighbours" --read-only --cap-drop ALL
  --security-opt no-new-privileges --memory "${MEMORY:-256m}" --cpus "${CPUS:-1}"
  -e DM_ENVIRONMENT=test -e DM_LOG_FILTER="${DM_LOG_FILTER:-info}")
server=("${pod[@]}"
  -e DM_DATABASE_URL="postgres://$RUNTIME:runtime-test@postgres:5432/dm"
  -e SILICON_DM_BACKEND_URL=http://dm.localhost:8080 -e SILICON_DM_URL=http://dm-web.localhost
  -e SILICON_ACCOUNTS_BACKEND_URL=http://neighbours.localhost:9001 -e SILICON_TING_BACKEND_URL=http://neighbours.localhost:9002
  -e SILICON_CONTACTS_BACKEND_URL=http://neighbours.localhost:9003 -e DM_POSTMARK_EMAIL_URL=http://neighbours.localhost:9004/email
  -e DM_DEEPGRAM_URL=http://neighbours.localhost:4540 -e DM_DEEPGRAM_AGENT_URL=ws://neighbours.localhost:4540/v1/agent/converse
  -e DM_GIPHY_API_BASE_URL=http://neighbours.localhost:4543/v1/gifs
  -e DM_APP_SECRET=test-app-secret -e DM_ACCOUNTS_WEBHOOK_SECRET=whsec_test-webhook-secret
  -e DM_DATA_KEY=dGVzdC1vbmx5LWRhdGEta2V5LXRoaXJ0eS10d28tYnk= -e DM_GIPHY_API_KEY=test -e DM_DEEPGRAM_API_KEY=test
  -e DM_POSTMARK_SERVER_TOKEN=test -e DM_SPEECH_DAILY_CHARACTERS=6000
  -e DM_PROOF_ISSUERS=dm.conversations.read=interface,dm.messages.read=interface,dm.messages.write=interface,dm.receipts.write=interface,dm.drafts.write=interface,dm.memberships.check=briefcase)

docker run --rm --name "$N-migrate" "${pod[@]}" -e DM_MIGRATOR_DATABASE_URL="postgres://$OWNER:owner-test@postgres:5432/dm" "$image" migrate >/dev/null
start() { docker run -d --name "$N-$1" --network-alias "$1" "${server[@]}" "$image" "${@:2}" >/dev/null; }
wait_ready() {
  for _ in $(seq 100); do
    docker exec "$N-neighbours" wget -q -O /dev/null "http://$1:8080/readyz" 2>/dev/null && return
    sleep 0.2
  done
  echo "FAIL $1 is not ready after 20 seconds"; return 1
}
for name in $copies; do start "$name" serve; done
start worker worker
for name in $copies worker; do wait_ready "$name"; done

# ---------------------------------------------------------------------------------------------------- the test
code=0
docker run --rm --name "$N-client" --network "$N" -v "$PWD":/repo:ro \
  -e VERBOSE="${VERBOSE:-}" -e ONLY="${ONLY:-}" -e COPIES="${COPIES:-2}" "$NODE" node /repo/deploy/pods/api-test/main.mjs || code=1

# What people wrote and what signs them in must not be in a log. Only counts are printed.
for name in $copies worker; do
  lines="$(docker logs "$N-$name" 2>&1 | wc -l | tr -d ' ')"
  [ "$lines" -gt 0 ] || { echo "FAIL $name logged nothing, so there was nothing to look at"; code=1; }
  # zqprivate is in every text of the test (lib.mjs); the others start an access token, proofs and secrets.
  for word in zqprivate eyJ sap_ sapr_ whsec_ test-app-secret runtime-test 'Bearer ' 'Proof '; do
    found="$(docker logs "$N-$name" 2>&1 | grep -cF -- "$word" || true)"
    [ "$found" = 0 ] || { echo "FAIL the log of $name has $found lines with something private (word $word)"; code=1; }
  done
  [ "$(docker inspect -f '{{.State.Running}} {{.RestartCount}} {{.State.OOMKilled}}' "$N-$name")" = "true 0 false" ] || { echo "FAIL $name did not keep running"; code=1; }
  panics="$(docker logs "$N-$name" 2>&1 | grep -ciE 'panicked' || true)"
  [ "$panics" = 0 ] || { echo "FAIL $name panicked $panics times"; code=1; }
  [ "$code" = 0 ] && echo "ok   nothing private in the $lines log lines of $name"
done
[ "$code" = 0 ] || exit 1
passed=1
echo "all checks passed"
