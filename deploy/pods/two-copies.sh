#!/usr/bin/env bash
# Proves that DM works as two copies: builds the pod image and runs it twice (and the worker beside it) on a read-only
# disk against a real PostgreSQL 17, with the migrator and the runtime user the live database has. What it checks is in
# two-copies.mjs. Accounts, Ting, Contacts, Deepgram, Giphy and Postmark are stand-ins (neighbours.mjs).
#
#   deploy/pods/two-copies.sh              build the image, then test
#   IMAGE=dm-pod deploy/pods/two-copies.sh test an image that exists
#   KEEP=1 deploy/pods/two-copies.sh       leave everything running at the end, to look around
#
# Needs Docker and nothing else. Everything it starts is called silicon-dm-pods-*, publishes no port, and is removed
# at the end, also after a failure.
set -euo pipefail
cd "$(dirname "$0")/../.."

N=silicon-dm-pods
NODE=node:24-alpine
PG=postgres:17-alpine
image="${IMAGE:-$N-image}"

names() { docker ps -aq --filter "name=^$N-"; }
clean() {
  local left; left="$(names)"
  [ -n "$left" ] && docker rm -f -v $left >/dev/null 2>&1
  docker volume rm "$N-state" >/dev/null 2>&1 || true
  docker network rm "$N" >/dev/null 2>&1 || true
}
finish() {
  local code=$?
  if [ "$code" -ne 0 ]; then
    for name in one two worker neighbours; do
      echo "--- last lines of $name"; docker logs --tail 25 "$N-$name" 2>&1 | cut -c1-400 || true
    done
  fi
  [ -n "${KEEP:-}" ] || clean
  exit "$code"
}
clean
trap finish EXIT

if [ -z "${IMAGE:-}" ]; then docker build -t "$image" .; fi
docker network create "$N" >/dev/null

# ------------------------------------------------------------------------------ PostgreSQL with the two real users
docker run -d --name "$N-postgres" --network "$N" --network-alias postgres -e POSTGRES_PASSWORD=postgres \
  --tmpfs /var/lib/postgresql/data "$PG" -c fsync=off -c log_statement=none >/dev/null
sql() { docker exec -i -e PGPASSWORD="${2:-postgres}" "$N-postgres" psql -qAt -h 127.0.0.1 -U "${1:-postgres}" -d "${3:-postgres}" -v ON_ERROR_STOP=1 "${@:4}"; }
for _ in $(seq 60); do sql <<<'SELECT 1' >/dev/null 2>&1 && break; sleep 1; done
sql <<'SQL'
CREATE ROLE dm LOGIN PASSWORD 'owner-test';
CREATE ROLE dm_accounts_runtime LOGIN PASSWORD 'runtime-test';
CREATE DATABASE dm OWNER dm;
SQL

# --------------------------------------------------------------------------------------------------- the neighbours
docker run -d --name "$N-neighbours" --network "$N" --network-alias neighbours -v "$PWD":/repo:ro --read-only \
  -e STANDIN_HOST=0.0.0.0 -e NEIGHBOURS_ORIGIN=http://neighbours.localhost:9001 \
  -e DM_APP_SECRET=test-app-secret -e DM_ACCOUNTS_WEBHOOK_SECRET=whsec_test-webhook-secret \
  "$NODE" node /repo/deploy/pods/neighbours.mjs >/dev/null
neighbours="$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' "$N-neighbours")"

# DM allows plain http only for addresses of this machine, which *.localhost is. Everything else is as in a pod.
pod=(--network "$N" --add-host "neighbours.localhost:$neighbours" --read-only --cap-drop ALL
  --security-opt no-new-privileges --memory "${MEMORY:-256m}" --cpus "${CPUS:-1}"
  -e DM_ENVIRONMENT=test -e DM_LOG_FILTER="${DM_LOG_FILTER:-info}")
server=("${pod[@]}"
  -e DM_DATABASE_URL=postgres://dm_accounts_runtime:runtime-test@postgres:5432/dm
  -e SILICON_DM_BACKEND_URL=http://dm.localhost:8080 -e SILICON_DM_URL=http://dm-web.localhost
  -e SILICON_ACCOUNTS_BACKEND_URL=http://neighbours.localhost:9001 -e SILICON_TING_BACKEND_URL=http://neighbours.localhost:9002
  -e SILICON_CONTACTS_BACKEND_URL=http://neighbours.localhost:9003 -e DM_POSTMARK_EMAIL_URL=http://neighbours.localhost:9004/email
  -e DM_DEEPGRAM_URL=http://neighbours.localhost:4540 -e DM_DEEPGRAM_AGENT_URL=ws://neighbours.localhost:4540/v1/agent/converse
  -e DM_GIPHY_API_BASE_URL=http://neighbours.localhost:4543/v1/gifs
  -e DM_APP_SECRET=test-app-secret -e DM_ACCOUNTS_WEBHOOK_SECRET=whsec_test-webhook-secret
  -e DM_DATA_KEY=dGVzdC1vbmx5LWRhdGEta2V5LXRoaXJ0eS10d28tYnk= -e DM_GIPHY_API_KEY=test -e DM_DEEPGRAM_API_KEY=test
  -e DM_POSTMARK_SERVER_TOKEN=test
  -e DM_PROOF_ISSUERS=dm.conversations.read=interface,dm.messages.read=interface,dm.messages.write=interface)

migrate() { docker run --rm --name "$N-migrate" "${pod[@]}" -e DM_MIGRATOR_DATABASE_URL=postgres://dm:owner-test@postgres:5432/dm "$image" migrate; }
migrate >/dev/null
migrate >/dev/null
as_runtime() { sql dm_accounts_runtime runtime-test dm; }
# Nobody but `migrate` has given a right. A table of a later migration, made as the owner, is usable at once.
sql dm owner-test dm <<<'CREATE TABLE dm.of_a_later_migration (id int)'
as_runtime <<<"INSERT INTO dm.of_a_later_migration VALUES (1); INSERT INTO dm.leases VALUES ('test', gen_random_uuid(), now()); DELETE FROM dm.leases"
sql dm owner-test dm <<<'DROP TABLE dm.of_a_later_migration'
for forbidden in 'CREATE TABLE dm.mine (id int)' 'ALTER TABLE dm.messages ADD mine int' 'DELETE FROM dm.accounts_uuid128_map' 'SELECT FROM dm.system_events'; do
  if as_runtime <<<"$forbidden" >/dev/null 2>&1; then echo "FAIL the runtime user may: $forbidden"; exit 1; fi
done
if docker run --rm --name "$N-migrate" "${pod[@]}" -e DM_MIGRATOR_DATABASE_URL=postgres://dm:owner-test@postgres:5432/dm \
  -e DM_RUNTIME_DATABASE_ROLE=nobody "$image" migrate >/dev/null 2>&1; then echo "FAIL migrate accepts a user that does not exist"; exit 1; fi
echo "ok   migrate runs twice as the owner and gives the runtime user its rights, and no more"

start() { docker run -d --name "$N-$1" --network-alias "$1" "${server[@]}" "$image" "${@:2}" >/dev/null; }
wait_ready() {
  for _ in $(seq 100); do
    docker exec "$N-neighbours" wget -q -O /dev/null "http://$1:8080/readyz" 2>/dev/null && return
    sleep 0.2
  done
  echo "FAIL $1 is not ready after 20 seconds"; return 1
}
# Seconds a copy takes from SIGTERM to its end; it must end by itself, with exit 0.
stop() {
  local from=$SECONDS
  docker stop --time 30 "$N-$1" >/dev/null
  [ "$(docker inspect -f '{{.State.ExitCode}}' "$N-$1")" = 0 ] || { echo "FAIL $1 did not end by itself"; return 1; }
  echo "ok   $1 finished $((SECONDS - from)) s after SIGTERM"
  docker rm "$N-$1" >/dev/null
}
client=(--network "$N" -v "$PWD":/repo:ro -v "$N-state":/state "$NODE" node /repo/deploy/pods/two-copies.mjs)
connections() {
  sql <<'SQL'
SELECT client_addr, count(*) FROM pg_stat_activity WHERE usename = 'dm_accounts_runtime' GROUP BY 1 ORDER BY 2 DESC LIMIT 1
SQL
}
# The most connections one container has while a command runs (looked at ten times a second).
most_connections() {
  local most=0 now
  "$@" & local job=$!
  while kill -0 $job 2>/dev/null; do
    now="$(connections | cut -d'|' -f2)"; [ "${now:-0}" -gt "$most" ] && most=$now
    sleep 0.1
  done
  wait $job
  if [ "$most" -le 5 ]; then echo "ok   no copy had more than five database connections ($most)"; else echo "FAIL a copy had $most database connections"; return 1; fi
}

docker volume create "$N-state" >/dev/null
start one serve; start two serve; start worker worker
wait_ready one; wait_ready two; wait_ready worker

echo "== together"
most_connections docker run --rm --name "$N-client" "${client[@]}" together

echo "== copies replaced one after the other, under load"
docker run -d --name "$N-load" "${client[@]}" load >/dev/null
sleep 5
stop one; start one serve; wait_ready one
sleep 4
stop two; start two serve; wait_ready two
sleep 4
docker kill -s TERM "$N-load" >/dev/null
code="$(docker wait "$N-load")"; docker logs "$N-load"; docker rm "$N-load" >/dev/null
[ "$code" = 0 ]

echo "== started again with nothing kept"
stop worker; stop one; stop two
start one serve; start two serve; start worker worker
wait_ready one; wait_ready two; wait_ready worker
docker run --rm --name "$N-client" "${client[@]}" again
for name in one two worker; do
  wrote="$(docker diff "$N-$name")"
  [ -z "$wrote" ] || { echo "FAIL $name wrote to its disk: $wrote"; exit 1; }
done
echo "ok   nothing was written to a disk"
echo "all checks passed"
