#!/usr/bin/env bash
# Every backend test of a finished image, one after the other:
#
#   deploy/pods/test.sh IMAGE
#
# Needs Docker. Ends with 0 only when every part below ran and passed; a part that is missing is a failure.
set -uo pipefail
cd "$(dirname "$0")"

parts=(
  api-test.sh     # every API call with all its cases, against two copies and a worker
  two-copies.sh   # two copies and a worker against PostgreSQL, also while copies are replaced under load
  restart.sh      # the server and the worker are killed in the middle of their work, and started again
)

image="${1:?the image to test is missing: deploy/pods/test.sh IMAGE}"
docker image inspect "$image" >/dev/null || { echo "FAIL there is no image $image"; exit 1; }

passed=0
for part in "${parts[@]}"; do
  echo "=== $part"
  if [ ! -x "$part" ]; then echo "FAIL $part is missing or cannot be run"
  elif "./$part" "$image"; then passed=$((passed + 1)); echo "=== $part passed"
  else echo "=== $part FAILED"; fi
done
echo "$passed of ${#parts[@]} parts passed"
[ "$passed" -gt 0 ] && [ "$passed" -eq "${#parts[@]}" ]
