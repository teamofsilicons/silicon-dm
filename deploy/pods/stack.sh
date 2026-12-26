# shellcheck shell=bash
# DM as it runs in the cluster, for the tests in this folder, which source this file:
#
#   PostgreSQL 18 with the owner and the runtime user, the stand-ins (neighbours.mjs), and the migrated database;
#   then  start NAME serve|worker   wait_ready NAME   stop NAME   sql USER PASSWORD DATABASE
#
# The first argument of the test is the image; without one it is built. Everything is called silicon-dm-pods-*,
# publishes no port, and is removed when the test ends, also after a failure (KEEP=1 leaves it running).

N=silicon-dm-pods
NODE=node:24-alpine
PG=postgres:18-alpine
image="${1:-$N-image}"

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
    for name in one two worker; do
      echo "--- last lines of $name"; docker logs --tail 25 "$N-$name" 2>&1 | cut -c1-400 || true
    done
  fi
  [ -n "${KEEP:-}" ] || clean
  exit "$code"
}
clean
trap finish EXIT

if [ -z "${1:-}" ]; then docker build -t "$image" .; fi
docker network create "$N" >/dev/null

# ------------------------------------------------------------------------------ PostgreSQL with the two real users
docker run -d --name "$N-postgres" --network "$N" --network-alias postgres -e POSTGRES_PASSWORD=postgres \
  --tmpfs /var/lib/postgresql "$PG" -c fsync=off -c log_statement=none >/dev/null
sql() { docker exec -i -e PGPASSWORD="${2:-postgres}" "$N-postgres" psql -qAt -h 127.0.0.1 -U "${1:-postgres}" -d "${3:-postgres}" -v ON_ERROR_STOP=1 "${@:4}"; }
for _ in $(seq 60); do sql <<<'SELECT 1' >/dev/null 2>&1 && break; sleep 1; done
sql <<'SQL'
CREATE ROLE dm LOGIN PASSWORD 'owner-test';
CREATE ROLE dm_accounts_runtime LOGIN PASSWORD 'runtime-test';
CREATE DATABASE dm OWNER dm;
SQL

# --------------------------------------------------------------------------------------------------- the neighbours
docker run -d --name "$N-neighbours" --network "$N" --network-alias neighbours -v "$PWD":/repo:ro --read-only \
  -e STANDIN_HOST=0.0.0.0 -e DEEPGRAM_STANDIN_FIRST_AUDIO_MS="${RENDER_MS:-120}" -e NEIGHBOURS_ORIGIN=http://neighbours.localhost:9001 \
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
migrate >/dev/null # a second run changes nothing
docker volume create "$N-state" >/dev/null # what the clients remember between their parts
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
