# DM as pods

One small image runs every DM program. Copies hold nothing: they can be added, replaced or lost at any moment, and a
client never notices which one answers. Last updated: 26 December 2026.

| Command | What it does |
| --- | --- |
| `/server serve` (also `/server` alone) | The HTTP service on port 8080 |
| `/server worker` | Hands messages to Ting and renders speech; answers `/healthz` and `/readyz` on 8080 |
| `/server migrate` | Updates the tables and ends; running it again changes nothing |

`dm-api`, `dm-worker` and `dm-migrate` are the same programs under their old names. [pod.yaml](../pod.yaml) lists what a
copy needs, [configuration](../../docs/reference/configuration.md) every setting.

## Try two copies on your own computer

```sh
deploy/pods/two-copies.sh
```

It needs Docker. It builds the image, starts PostgreSQL 17 with the two users DM has in production, runs the migrations
as the one and two copies and a worker as the other, and checks what one copy does against the other, also while copies
are replaced under load. `KEEP=1` leaves everything running. Accounts, Ting, Contacts, Deepgram, Giphy and Postmark are
stand-ins: [neighbours.mjs](neighbours.mjs), one file that other tests can start too; its first lines say what it can do.

## What surprises people

- **A new database needs its rights once.** `migrate` makes tables and never touches users. Create both users first, run
  `migrate` as the migrator, then as the same user, once:
  `psql -v runtime_role=<runtime user> -f deploy/runtime-grants.sql`. Tables of later migrations are covered.
- **Copies talk through PostgreSQL.** `LISTEN`/`NOTIFY` wakes a client that waits on another copy, and each copy also
  looks once a second. So the database address must be the server itself or a pooler in session mode: `LISTEN` does not
  work through one in transaction mode.
- **Work happens once** because it is claimed in the database, with a time limit. A copy that dies loses its claim after
  at most 30 seconds, and another one goes on.
- **`DM_DATA_KEY` can never change.** It opens saved proofs and the places clients stopped reading at.
- **Stopping takes up to 25 seconds.** After SIGTERM `/readyz` says 503 and requests are still taken for five seconds,
  so that the load balancer can turn away; then the port closes and what runs is finished. Waiting syncs answer at once.
- **Five connections a copy:** four for work, one that listens. Raise `DM_DATABASE_MAX_CONNECTIONS` only with the
  database's own limit in mind.
- **Some answers take minutes in silence:** a transcription up to 610 seconds, speech up to 200. The load balancer must
  wait that long for these routes. Everything else answers within 30 seconds.
