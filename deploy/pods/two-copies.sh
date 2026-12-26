#!/usr/bin/env bash
# Proves that DM works as two copies: builds the pod image and runs it twice (and the worker beside it) on a read-only
# disk against a real PostgreSQL 18, with the owner and the runtime user it has in the cluster. What it checks is in
# two-copies.mjs. Accounts, Ting, Contacts, Deepgram, Giphy and Postmark are stand-ins (neighbours.mjs).
#
#   deploy/pods/two-copies.sh              build the image, then test
#   deploy/pods/two-copies.sh IMAGE        test an image that exists
#   KEEP=1 deploy/pods/two-copies.sh       leave everything running at the end, to look around
#
# Needs Docker and nothing else; stack.sh starts what it needs.
set -euo pipefail
cd "$(dirname "$0")/../.."
. deploy/pods/stack.sh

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
