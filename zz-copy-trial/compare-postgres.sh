#!/usr/bin/env bash
# Compares two Postgres databases, record by record. It only reads. copy-postgres.sh does this by itself; this is for looking again.
#
#   OLD_URL=postgres://... NEW_URL=postgres://... move/compare-postgres.sh [FOLDER FOR THE RESULTS]
#
# 0: same tables, rows, content and structure, and no counter is behind. 1: different. 2: one of them could not be read.
# Both must be closed for writing, and both users must see all rows. Who may not see all rows of a protected table gets an error, not a wrong yes.
set -euo pipefail; umask 077; . "$(cd "$(dirname "$0")" && pwd)/facts.sh"
: "${OLD_URL:?OLD_URL is missing}" "${NEW_URL:?NEW_URL is missing}"
d="${1:-$(mktemp -d)}"; mkdir -p "$d"; pids=()
for side in old new; do
  url="$OLD_URL"; [ "$side" = new ] && url="$NEW_URL"
  for what in content shape counters extensions; do "$what" "$url" > "$d/$side.$what" & pids+=($!); done
done
for p in "${pids[@]}"; do wait "$p" || { echo "FAILED: one of the databases could not be read"; exit 2; }; done
[ -s "$d/old.content" ] || { echo "FAILED: the old database has no tables. Is the address right?"; exit 2; }
differences "$d" || exit 1
echo "SAME: $(wc -l < "$d/old.content" | tr -d ' ') tables, $(awk -F'\t' '{s+=$2} END{print s+0}' "$d/old.content") rows, structure and counters agree."
