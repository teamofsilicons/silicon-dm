# DM as pods

One small image runs every DM program. Copies hold nothing: they can be added, replaced or lost at any moment, and a
client never notices which one answers. Last updated: 29 December 2026.

The Accounts stand-in includes token expiry in active checks, so ordinary reads exercise the sign-in cache.

| Command | What it does |
| --- | --- |
| `/server serve` (also `/server` alone) | The HTTP service on port 8080 |
| `/server worker` | Hands messages to Ting and renders speech; answers `/health`, `/healthz` and `/readyz` on 8080 |
| `/server migrate` | Updates the tables and ends; running it again changes nothing |

`dm-api`, `dm-worker` and `dm-migrate` are the same programs under their old names. [pod.yaml](../pod.yaml) lists what a
copy needs, [configuration](../../docs/reference/configuration.md) every setting.

## Test the image on your own computer

```sh
deploy/pods/test.sh IMAGE          # every backend test there is of a finished image
deploy/pods/two-copies.sh IMAGE    # one part of it; without IMAGE it builds the image first
```

It needs Docker. `test.sh` is what a deployment asks before anything goes live: it ends with 0 only when every part ran
and passed. Its parts:

| Part | What it proves |
| --- | --- |
| `api-test.sh` | Every API call answers as the documentation says: as it is meant, without a sign-in, with wrong input, asked twice, past its limits, live. `COPIES=1` runs it with one copy |
| `two-copies.sh` | What one copy does the other knows; no request fails while copies are replaced under load |
| `restart.sh` | Nothing is lost when the server and the worker are killed in the middle of their work |

Each part starts PostgreSQL 18 with the two users DM has in the cluster, runs the migrations as the one and DM as the
other ([stack.sh](stack.sh); `api-test.sh` does the same itself). `KEEP=1` leaves everything running. Accounts, Ting, Contacts, Deepgram, Giphy and Postmark
are stand-ins: [neighbours.mjs](neighbours.mjs), one file that other tests can start too; its first lines say what it
can do.

## How a change goes live

[backend.yml](../../.github/workflows/backend.yml) runs for every pull request that changes the service: every Rust test,
and the finished image with `test.sh`. A merge to `main` runs both again and then calls the deployment that all
projects share, `deploy.yml` of silicon-infrastructure: it builds the image once, tests it, runs `migrate`, replaces the
copies one after the other, watches them, and puts the last good release back by itself when something is wrong. **It is
switched off** until the variable `SILICON_DEPLOYS` is `on`: until then it stops after the tests and pushes nothing.

## What surprises people

- **The database has two users.** `dm` owns it, and only `migrate` signs in as `dm`. The server and the worker sign in as
  `dm_accounts_runtime`, which can change rows but no tables. Both must exist before the first `migrate`.
- **`migrate` sets the rights of `dm_accounts_runtime` every time,** from
  [runtime-grants.sql](../runtime-grants.sql), the only list. It ends with an error when it cannot, so the update stops.
  `DM_RUNTIME_DATABASE_ROLE` names another user.
- **A copied database is restored as `dm`,** without the old owner and rights; the next `migrate` sets them.
- **Copies talk through PostgreSQL.** `LISTEN`/`NOTIFY` wakes a client that waits on another copy, and each copy also
  checks waiting stream heads every three seconds (every second if disconnected). So the database address must be the server itself or a pooler in session mode: `LISTEN` does not
  work through one in transaction mode.
- **Work happens once** because it is claimed in the database, with a time limit. A copy that dies loses its claim after
  at most 30 seconds, and another one goes on, or the same one after it was started again.
- **Ting may get a notification twice, always under the same key,** when DM dies between sending it and noting that it
  was sent. Ting answers the second one like the first and shows nothing new.
- **`DM_DATA_KEY` can never change.** It opens saved proofs and the places clients stopped reading at.
- **Stopping takes up to 25 seconds.** After SIGTERM `/readyz` says 503 and requests are still taken for five seconds,
  so that the load balancer can turn away; then the port closes and what runs is finished. Waiting syncs answer at once.
- **Five connections a copy:** four for work, one that listens. Raise `DM_DATABASE_MAX_CONNECTIONS` only with the
  database's own limit in mind.
- **Some answers take minutes in silence:** a transcription up to 610 seconds, sync up to 240, speech up to 200. The load balancer must
  wait that long for these routes. Everything else answers within 30 seconds.
