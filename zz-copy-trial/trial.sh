#!/usr/bin/env bash
# The infrastructure manager's copy tool on DM, the whole way: an old database like the live one, filled through DM.
set -uo pipefail
N=silicon-dm-pods; T=postgres:18; export IMAGE="${IMAGE:-}"
# mine, from the Rust checks that GitHub does now
docker volume rm silicon-dm-target silicon-dm-cargo; docker image rm silicon-dm-rust >/dev/null && echo "my old build volumes and image are gone"
for one in silicon-dm-pods-image silicon-dm-api-image; do [ -z "$IMAGE" ] && docker image inspect $one >/dev/null 2>&1 && IMAGE=$one && echo "using $one, made $(docker image inspect -f '{{.Created}}' $one)"; done
[ -n "$IMAGE" ] || { docker build -q -t $N-image . || exit 1; IMAGE=$N-image; }
echo "image: $(docker image inspect -f '{{.Size}} bytes {{.Architecture}}' $IMAGE)"
trap 'docker rm -f -v $(docker ps -aq --filter "name=^$N-") >/dev/null 2>&1; docker volume rm $N-state $N-copy >/dev/null 2>&1; docker network rm $N >/dev/null 2>&1' EXIT
echo "== an old database with today's users on PostgreSQL 17, rights by psql as today, filled through DM"
old='s/postgres:18-alpine/postgres:17-alpine/; s/CREATE ROLE dm LOGIN/CREATE ROLE dm_accounts_migrator LOGIN/; s/OWNER dm;/OWNER dm_accounts_migrator;/; s#postgres://dm:owner-test#postgres://dm_accounts_migrator:owner-test#g; s/sql dm owner-test dm/sql dm_accounts_migrator owner-test dm/g'
sed -e "$old" -e 's/^migrate() { docker run --rm --name "$N-migrate" "${pod\[@\]}"/& -e DM_RUNTIME_DATABASE_ROLE=/' deploy/pods/stack.sh > deploy/pods/zz-stack.sh
echo 'sql dm_accounts_migrator owner-test dm -v runtime_role=dm_accounts_runtime <deploy/runtime-grants.sql' >> deploy/pods/zz-stack.sh
sed -e "$old" -e 's#deploy/pods/stack.sh#deploy/pods/zz-stack.sh#' deploy/pods/two-copies.sh > deploy/pods/zz-old.sh
grep -n "RUNTIME_DATABASE_ROLE=\|dm_accounts_migrator\|17-alpine\|zz-stack" deploy/pods/zz-*.sh | cut -c1-170
[ -z "${DRY:-}" ] || exit 0
KEEP=1 bash deploy/pods/zz-old.sh $IMAGE; code=$?; rm deploy/pods/zz-old.sh deploy/pods/zz-stack.sh; [ $code = 0 ] || exit 1
docker stop $N-one $N-two $N-worker >/dev/null
docker run -d --name $N-new --network $N --network-alias new -e POSTGRES_PASSWORD=postgres --tmpfs /var/lib/postgresql $T >/dev/null
for _ in $(seq 60); do docker exec $N-new pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1 && break; sleep 1; done; sleep 2
tool() { docker run --rm --name $N-tool --network $N -v "$PWD":/repo:ro -v "$PWD/zz-copy-trial":/move:ro -v $N-copy:/copy $T bash -c "$1"; echo "   exit $?"; }
OLD=postgres://dm_accounts_migrator:owner-test@postgres:5432/dm
echo "== take, as the owner"; tool "OLD_URL=$OLD bash /move/copy-postgres.sh take /copy/a"
echo "== new-database"; tool 'mkdir -p /copy/s; printf "#!/bin/bash\ncat > \"/copy/s/\$(basename \"\$1\")\"\n" > /tmp/store; chmod +x /tmp/store
ADMIN_URL=postgres://postgres:postgres@new:5432/postgres HOST=new:5432 SECRETS=/silicon/practice/dm URL_TAIL= STORE=/tmp/store bash /move/new-database.sh dm /copy/a/old.language dm=OWNER dm_accounts_runtime=RUNTIME'
echo "== put"; tool 'NEW_URL=$(cat /copy/s/OWNER) bash /move/copy-postgres.sh put /copy/a'
echo "== compare"; tool "OLD_URL=$OLD NEW_URL=\$(cat /copy/s/OWNER) bash /move/compare-postgres.sh /copy/c"
stored() { docker run --rm --name $N-tool -v $N-copy:/copy:ro $T cat /copy/s/$1; }
owner=$(stored OWNER); runtime=$(stored RUNTIME)
echo "== rights before migrate"; tool 'NEW_URL=$(cat /copy/s/OWNER) bash /move/copy-postgres.sh rights /copy/a' | tail -4
echo "== migrate"; docker run --rm --name $N-migrate --network $N --read-only -e DM_ENVIRONMENT=test -e DM_MIGRATOR_DATABASE_URL="$owner" $IMAGE migrate; echo "   exit $?"
echo "== rights"; tool 'NEW_URL=$(cat /copy/s/OWNER) bash /move/copy-postgres.sh rights /copy/a'
echo "== still"; tool "OLD_URL=$OLD bash /move/copy-postgres.sh still /copy/a"
echo "== DM on the copy"
ip=$(docker inspect -f '{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}' $N-neighbours)
env=(); while IFS= read -r line; do env+=(-e "$line"); done < <(docker inspect -f '{{range .Config.Env}}{{println .}}{{end}}' $N-one | grep -E '^(DM_|SILICON_)' | grep -v ^DM_DATABASE_URL)
docker rm $N-one $N-two $N-worker >/dev/null
on_copy() { docker run -d --name $N-$1 --network $N --network-alias $1 --add-host neighbours.localhost:$ip --read-only "${env[@]}" -e DM_DATABASE_URL="$runtime" "${@:3}" $IMAGE $2 >/dev/null; }
on_copy one serve; on_copy two serve; sleep 6
node() { docker run --rm --name $N-client --network $N -v "$PWD":/repo:ro -v $N-state:/state node:24-alpine node "$@"; echo "   exit $?"; }
node /repo/deploy/pods/two-copies.mjs again
node /repo/zz-copy-trial/more.mjs
docker logs $N-one 2>&1 | grep -E "WARN|ERROR" | head -5
echo "== idle after the work: memory"; sleep 20; docker stats --no-stream --format '{{.Name}} {{.MemUsage}} {{.CPUPerc}}' $N-one $N-two
echo "== done"
