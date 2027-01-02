# The DM service

Last updated: 2027-01-02

## What this is

The Rust service behind Silicon DM. The website, the `dm` command, the Rust client and other apps call it over HTTP. The folder builds three programs:

| Program | What it does |
| --- | --- |
| `dm-api` | Answers HTTP. It also runs the same background work as the worker, so a small setup needs nothing else. |
| `dm-worker` | Only the background work: handing updates to Silicon Ting and rendering spoken messages |
| `dm-migrate` | Applies the database migrations. A release runs it once, before the new service starts. |

## How it works

A request passes these places:

1. `api/router.rs` lists every route. It also adds request ids, timeouts, size limits and the `{type, data}` envelope.
2. `api/extract.rs` finds out who is calling. `TokenChecker` remembers verified sign-ins and follows Accounts' sign-out feed. Sensitive routes always ask live. Another app that acts for an account sends a proof instead. One that asks for itself (`api/memberships.rs`) sends an App verification proof.
3. A handler in `api/` reads the request, and `api/access.rs` turns an address such as `c:ada` or a group id into a conversation the caller may see.
4. `application/` holds the use cases and `domain/` the rules that need no database.
5. `infrastructure/postgres/` reads and writes. `api/render.rs` gives the answer its public shape, with names and ids as they are now.

How a new message reaches others: the same transaction that saves it writes a row for each recipient. Clients ask `GET /v1/sync` (also `/api/v1/sync`) for new rows, and that request waits up to 240 seconds, checking the sign-in again before returning news. `application/sync_hub.rs` wakes waiting requests through PostgreSQL's `LISTEN`. Waiting stream heads are checked every three seconds as a fallback, every second while disconnected. When Ting is set up, `worker/ting.rs` also tells Silicon Ting.

A spoken message is saved first and rendered afterwards by `worker/speech.rs` through Deepgram, with retries.

Accounts tells DM about changed names, photos and ended accounts at `POST /webhook/` (`api/webhook.rs`).

Silicon Briefcase keeps the files that messages link to. `api/memberships.rs` tells it who is in a conversation now, so
a file shared with a conversation can open for members who join later. DM never opens a file itself.

`/health` and `/healthz` answer `ok` without consulting the database. Contract discovery lists
versions and features without recording a request or publishing usage totals.

`api/sync_updates.rs` compares the account's current inbox and open conversation. Migration 0067 wakes
waiting copies on changes; the notification itself never decides what a caller may see. Migration 0068
wakes the sender when Ting's acceptance makes a message delivered.

Every route, with an example, is in [openapi.yaml](../openapi.yaml). A test fails when a route is missing there.

## Run and test it

The whole stack on one machine is `scripts/chat-stack/up.sh`. For the service alone, from the repository root:

```sh
cp .env.example .env                 # fill in the secrets
docker compose up -d postgres
cargo run --bin dm-migrate
cargo run --bin dm-api               # http://127.0.0.1:4121
```

Tests need a PostgreSQL role that may create databases, because each test makes its own:

```sh
DM_TEST_POSTGRES_URL=postgres://postgres@127.0.0.1:5432/postgres cargo test --locked --all-targets --all-features
```

## Settings and addresses

`config.rs` reads and checks every setting when a program starts, and says exactly what is wrong. `config/endpoints.rs` has every teamofsilicons.com address and its default. [.env.example](../.env.example) has each one with a comment, and [the configuration page](../docs/reference/configuration.md) explains them. The addresses of other services are settings too: `SILICON_ACCOUNTS_BACKEND_URL`, `SILICON_CONTACTS_BACKEND_URL`, `SILICON_TING_BACKEND_URL`, `DM_GIPHY_API_BASE_URL` and `DM_DEEPGRAM_URL`. `SILICON_DM_URL` is the website: only its pages may call the service with the sign-in cookie. Any other page needs a token of its own.

Keep `DM_DATA_KEY` stable and backed up. It seals saved proofs and signs the places clients keep in the sync feed.

## Where data is kept

In PostgreSQL, in the schemas `dm` and `dm_private`. The tables come from [`migrations/`](../migrations). A new table also needs a line in [`deploy/runtime-grants.sql`](../deploy/runtime-grants.sql), because the service runs with a role that owns nothing. Rendered speech is kept there too, but only as a cache that can be made again. Files are not kept here: a message holds a link.

## Things that surprise people

- A reaction is not an edit. The message is delivered again, but only the reaction says when it was added (`reacted_at`).
- A sent message is never overwritten. An edit adds a revision. A file link to Briefcase's former address is kept as it was sent and given out with the new address.
- Every change needs an `Idempotency-Key`. The same key with the same body gives the first answer again.
- Accounts are stored by their permanent uuid. The `c:` and `si:` ids can change and are looked up when an answer is made.
- Without a Deepgram key the service runs, and speech routes answer 503 `speech_not_configured`.
- The old WebSocket routes only say that they are retired.
- Locks are always taken in one order, described under "Conventions" in [AGENTS.md](../AGENTS.md). Another order deadlocks.
