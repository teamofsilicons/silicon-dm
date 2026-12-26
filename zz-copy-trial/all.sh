#!/usr/bin/env bash
# The last copies of all apps, from one and the same pause. First it makes sure that nobody is connected to any old database, then it copies all.
#
#   move/all.sh LIST FOLDER
#
# LIST: one line for each database: a name, a file with the old address, a file with the new address, and settings for copy-postgres.sh, for example
#   hook  /private/hook.old  /private/hook.new  RIGHTS=keep
# The list and the files are private and never go into a repo. PRACTICE=yes: the old programs keep running.
set -euo pipefail; here="$(cd "$(dirname "$0")" && pwd)"; list="${1:?}"; out="${2:?}"; mkdir -p "$out"; began=$SECONDS; bad=0
. "$here/facts.sh"; lines() { grep -vE '^[[:space:]]*(#|$)' "$list"; }
if [ "${PRACTICE:-}" != yes ]; then
  while read -r name old _; do
    n=$(sql -d "$(cat "$old")" -c "select count(*) from pg_stat_activity where datname = current_database() and pid <> pg_backend_pid() and backend_type = 'client backend'" < /dev/null) || n="no answer, so perhaps"
    [ "$n" = 0 ] || { bad=1; echo "$name: $n programs are still connected"; }
  done < <(lines)
  [ "$bad" = 0 ] || { echo "STOPPED: nothing was copied. All apps must stop first."; exit 2; }
fi
half() { # half take|put: every database, at most three at the same time
  local do="$1" name old new more
  while read -r name old new more; do
    while [ "$(jobs -rp | wc -l)" -ge 3 ]; do sleep 0.3; done
    ( env OLD_URL="$(cat "$old")" NEW_URL="$(cat "$new")" $more "$here/copy-postgres.sh" "$do" "$out/$name" > "$out/$name.$do.txt" 2>&1 < /dev/null && r=ok || r=FAILED
      printf '%-14s %-4s %-6s %s\n' "$name" "$do" "$r" "$(tail -1 "$out/$name.$do.txt")"; echo "$r" > "$out/$name.$do.result" ) &
  done < <(lines); wait
  while read -r name _; do [ "$(cat "$out/$name.$do.result")" = ok ] || bad=1; done < <(lines)
}
half take; [ "$bad" = 0 ] || { echo "STOPPED: not every old database could be read. Nothing was written to the new ones."; exit 1; }
half put; [ "${PRACTICE:-}" = yes ] || half still
[ "$bad" = 0 ] && echo "All $(lines | wc -l | tr -d ' ') databases are copied and proven, in $((SECONDS-began)) seconds." || echo "NOT ALL are proven. Don't switch."; exit "$bad"
