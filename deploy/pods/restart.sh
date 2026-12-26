#!/usr/bin/env bash
# Proves that nothing is lost when DM dies in the middle of its work: one server and one worker on a read-only disk are
# killed (SIGKILL, no goodbye) while messages, edits, receipts, spoken messages and handoffs to Ting are under way, and
# started again with nothing kept. Then the same with SIGTERM. What it checks is in restart.mjs.
#
#   deploy/pods/restart.sh [IMAGE]
#
# Needs Docker and nothing else; stack.sh starts what it needs.
set -euo pipefail
cd "$(dirname "$0")/../.."
RENDER_MS=2500 # A voice takes this long to begin, so that some are always under way.
. deploy/pods/stack.sh

start one serve; start worker worker
wait_ready one; wait_ready worker
for signal in KILL TERM; do
  echo "== SIG$signal to the server and the worker while they work"
  docker run -d --name "$N-busy" --network "$N" -v "$PWD":/repo:ro "$NODE" node /repo/deploy/pods/restart.mjs "$signal" >/dev/null
  sleep 12
  docker kill -s USR2 "$N-busy" >/dev/null # From now on DM is gone.
  docker kill -s "$signal" "$N-one" "$N-worker" >/dev/null
  codes="$(docker wait "$N-one" "$N-worker" | xargs)"
  docker rm "$N-one" "$N-worker" >/dev/null
  [ "$signal" = KILL ] || [ "$codes" = "0 0" ] || { echo "FAIL they did not end by themselves: $codes"; exit 1; }
  # What they had claimed and not finished. The clients keep a voice busy all the time, so a kill always cuts one off.
  read -r renders handoffs < <(sql postgres postgres dm <<<"SELECT (SELECT count(*) FROM dm.speech_renders WHERE lease_id IS NOT NULL) || ' ' || (SELECT count(*) FROM dm.ting_handoffs WHERE lease_id IS NOT NULL)")
  echo "     they left $renders spoken messages and $handoffs references for Ting half done"
  case "$signal $renders" in "KILL 0" | TERM\ [1-9]*) echo "FAIL a kill should cut a render off, and a stop should not"; exit 1;; esac
  sleep 3 # Long enough that every client meets a DM that is not there.
  start one serve; start worker worker
  wait_ready one; wait_ready worker
  sleep 4
  docker kill -s TERM "$N-busy" >/dev/null # No new work; now it checks.
  code="$(docker wait "$N-busy")"; docker logs "$N-busy"; docker rm "$N-busy" >/dev/null
  [ "$code" = 0 ]
done
echo "all checks passed"
