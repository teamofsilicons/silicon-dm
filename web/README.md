# Silicon DM website

Last updated: 2027-01-01

The chat app Carbons use: conversations at `/c`, a conversation at `/c/<address>`, the settings at `/settings`.
Next.js 16, React 19 and Silicon UI (the npm package `@teamofsilicons/silicon-ui`). `components/chat/README.md` is the map of the chat (routes, frame, data, keyboard,
each area, testing); `DESIGN.md` is the look.

The website's own server signs Carbons in and renders the pages; where the DM service answers beneath this
site's host, as in production, the pages call it themselves. Silicon Accounts tokens stay in HttpOnly cookies, so no script on a page can read them: the sealed session is
this site's alone, and the 30-minute access token goes only to the service's `/api/v1`; sign-in uses PKCE and a state cookie, token claims are checked
against Silicon Accounts' JWKS, and every write must come from this site's own pages.

| Route | What |
| --- | --- |
| `/auth/sign-in`, `/auth/callback`, `/auth/refresh`, `/auth/session`, `/auth/sign-out` | The sign-in at Silicon Accounts and the session cookie |
| `/api/<service path>` | The DM service, called with the session's token (`app/api/[...path]/route.ts`): every call where pages do not call the service themselves (`PAGES_CALL_SERVICE`), otherwise only those whose sign-in needs renewing (`serviceFetch`, `lib/client/api.ts`); Range, ETag and If-None-Match pass through for speech audio |
| `POST /api/uploads?name=&size=&sha256=` | Saves a file or voice note into the Carbon's own Silicon Briefcase (`apps/dm/`) as DM acting for them, and answers its link (or 202 while Briefcase is still saving a large file) |
| `GET`/`DELETE /api/uploads/saving?id=` | A file still being saved into Briefcase after its last byte (the POST answered 202): ask until it has the link; `DELETE` cancels it |
| `POST`/`PUT`/`DELETE /api/uploads/direct?operation=` | Around a large file the page sends to Briefcase's storage itself: reserve it, publish it, let it go (with `BRIEFCASE_STORAGE_ORIGINS`) |
| `GET /api/uploads/config` | Whether uploads are on here, why not, and the largest file |
| `GET`/`HEAD /api/uploads/file?url=` | A message's file through this website, where `BRIEFCASE_STORAGE_ORIGINS` is unset (with it, pages load files from Briefcase itself): the configured Briefcase's public files only, inline only for pictures, audio, video and PDF (everything else is a download), always nosniff and a sandbox CSP |
| `/llms.txt`, `/llms-full.txt`, `/robots.txt`, `/sitemap.xml` | For Silicons and crawlers (`lib/agent/files.ts`) |

Every page gets a fresh CSP nonce (`proxy.ts`): scripts from this site only, `connect-src 'self'` plus the exact origins of the DM service, Briefcase and Ting where they are set, no framing, and the
microphone allowed for this site alone. The website records no telemetry, and tells the DM service so on every call.

## Run locally

Use Node 24 or later and pnpm 10.33.0. The local chat stack (`../scripts/chat-stack/up.sh`: Silicon Accounts, the DM
service on 4521, stand-ins for Deepgram, Briefcase and Giphy, and a pool of Carbons and Silicons) writes `.env.local`
for you; otherwise copy `.env.example` to `.env.local`, set the app secret and a random session secret, and register
`{SILICON_DM_URL}/auth/callback` on the local Accounts app `dm`.

```sh
pnpm install --frozen-lockfile
PORT=4520 pnpm dev
```

Sign in through the hosted pages, or put the stack's session cookie in a browser without email codes
(`node ../scripts/chat-stack/identities.mjs cookie ada`; it works on any 127.0.0.1 port). To run beside someone else's
server, give yours a port and a build directory of its own: `PORT=4702 NEXT_DIST_DIR=.next-mine
SILICON_DM_URL=http://127.0.0.1:4702 pnpm dev`.

## Environment

Read on the server at request time (a missing or malformed value stops the server with an exact message,
`lib/server/env.ts`), so one build serves any company; never put a secret in a `NEXT_PUBLIC_` variable. `.env.example` has each with a comment.

| Variable | What |
| --- | --- |
| `APP_ID` | This app at Silicon Accounts: `dm` |
| `APP_SECRET` | Its app secret (server only) |
| `SILICON_ACCOUNTS_BACKEND_URL` | The Silicon Accounts service; default `https://backend.accounts.teamofsilicons.com`. Any other one names its sign-in page itself (`/.well-known/openid-configuration`), so this is the only Accounts setting. A sign-in made with another address is not used: the account signs in again |
| `SILICON_DM_BACKEND_URL` | The DM service; default `https://backend.dm.teamofsilicons.com` |
| `SILICON_DM_URL` | This site's origin; default `https://dm.teamofsilicons.com`. `{SILICON_DM_URL}/auth/callback` is registered at Silicon Accounts, and the DM service's own `SILICON_DM_URL` must be the same for pages to call it |
| `PAGES_CALL_SERVICE` | Optional: `direct` (pages call the DM service themselves) or `proxied` (every call passes through this website). Unset: direct when the service's host is beneath this site's, as in production, else proxied |
| `SESSION_SECRET` | At least 32 random bytes; seals the session cookie. Changing it signs every browser out |
| `EXTRA_IMG_ORIGINS`, `EXTRA_ORIGINS` | More profile-photo origins; another explicitly trusted origin of this site |
| `SILICON_BRIEFCASE_BACKEND_URL` | The Silicon Briefcase service, where this website saves a Carbon's files and voice notes (https; plain http only for a stand-in on this machine); default `https://backend.briefcase.teamofsilicons.com`. With another Silicon Accounts and no Briefcase named here, uploads are off, the + menu and the microphone say so, and links, GIFs and dictation still work |
| `BRIEFCASE_STORAGE_ORIGINS` | Where Briefcase keeps its files (https origins, comma separated): browsers load files from there and send those of 4 MiB or more straight there. Unset: every byte passes through this website |
| `UPLOADS_MAX_BYTES` | Optional: the largest file this website takes, in bytes, for an operator who wants a limit of their own (a larger one is refused before any byte is sent). Unset, the only limit is Silicon Briefcase's, 5 TiB a file; files pass through without being held on disk or in memory |
| `KEEP_ALIVE_TIMEOUT` | Optional, in milliseconds (Next's own setting): how long an idle connection is kept. Unset, the website keeps it 185 s, longer than a load balancer's 180 s, so the balancer never reuses a connection the server just closed (`prepareServer`, `instrumentation.ts`) |

Production uses https and Secure cookies. Uploads in production also need Briefcase to accept DM's proofs for its
upload scopes.

## Silicon UI

Buttons, fields, menus, dialogs and the rest come from `@teamofsilicons/silicon-ui/<component>`, its tokens from
`@teamofsilicons/silicon-ui/styles.css`; `styles/tokens.css` is loaded after it and sets this site's own colours, font,
sizes and spacing. The version in `package.json` is exact: to update, change it there, read Silicon UI's changelog and
look at the pages in light and dark, wide and on a phone. The site must have one copy of `motion`, or its `MotionConfig`
(reduced motion) does not reach Silicon UI's components: `pnpm-workspace.yaml` gives Silicon UI 0.10.0 this site's version,
until 0.10.1. `tests/silicon-ui.test.ts` checks both.

- **One component is a copy**: the command palette (`components/foundation/shell/command-palette/`). DM ranks what a query
  finds, which the package's palette cannot take yet; the file says what is added and when it can go.
- **The public pages load no motion library**, so their links are Silicon UI's `ButtonLink` (plain HTML), and the two
  buttons they need (copy, Try again) have small styles of their own.

## Verification

The callback saves an encrypted claim before exchanging its single-use code. Concurrent callbacks and retries read
the saved result from the same durable store as refreshes, including across processes and restarts. HEAD and prefetch
requests do not exchange codes. If an exchange is interrupted before its result is saved, start a new sign-in;
replaying an uncertain code could revoke the session Accounts already issued. Replayed callbacks resolve the current
session state and cannot restore a signed-out session.

```sh
pnpm typecheck
pnpm lint
pnpm test
pnpm build
pnpm test:e2e                                                     # the local chat stack; builds and serves on 4530
E2E_PORT=4712 E2E_DIST_DIR=.next-e2e-mine pnpm exec playwright test --project=e2e   # a run of your own, beside others
E2E_PORT=4520 pnpm test:e2e                                       # against a running `pnpm dev`
```

The browser tests use the real Accounts sign-in and the DM service, as two Carbons from the stack's identity pool (no
email codes): live delivery and receipts, replies, edits, drafts, deleting, groups and invitations, uploads through the
Briefcase stand-in, voice through the Deepgram stand-in and a fake microphone, the shortcuts and the palette,
conversations that start elsewhere, reports, sign-in and refresh, responsive layouts, and axe WCAG 2.2 AA. Screenshots
go to the ignored `screens/`; credentials and browser state stay under the ignored `test-results/`. The chat README's
Testing section has the rules for running beside others on one stack.

## Deployment

Production runs on Vercel, as the project `silicon-dm-web` (`vercel.json`). The website job moves
the `website` branch after the service is ready. `../docs/operations/deployment.md` has how
to upgrade it, its settings and the checks after a deployment. `NEXT_OUTPUT=standalone` builds a server to run yourself
(`node server.js`). When it starts, `instrumentation.ts` runs `prepareServer` (`lib/server/briefcase.ts`):
from its first request a request's body may take a day (Node's own limit is 5 minutes) and idle connections are kept
185 s; told to stop, it takes no new upload and cancels those under way.

Register the production `SILICON_DM_URL/auth/callback` before switching traffic. Keep one website build and secret per
deployment. Sign-in redirects, refreshed sessions, writes, uploads and sign-out must be checked on the deployed origin;
deploying is a deliberate step a Carbon takes (`../docs/operations/deployment.md`), never part of these tests.

## Durable browser sessions

Each tab sends `X-DM-Account` with its original account uuid, including on retries through the proxy.
An account change reloads the workspace. Session expiry leaves drafts and the outbox in place.

`lib/server/refresh-store.ts` and `refresh-state.ts` hold the current session and a random refresh operation key before
calling Accounts. A compare-and-set update prevents late responses from overwriting newer tokens or a saved sign-out.
Existing sealed cookies are adopted atomically. Cookies remain HttpOnly and encrypted; server state is encrypted with
`SESSION_SECRET`, with a separate purpose for each record. Keep that secret stable across deployments.

Production requires either `REFRESH_STATE_TABLE` plus `REFRESH_STATE_REGION` (DynamoDB, consistent reads and conditional
writes), or `REFRESH_STATE_PATH` on a durable, private local volume shared by all web processes on one host. Vercel
requires DynamoDB; `REFRESH_STATE_ROLE_ARN` selects an app-specific Vercel OIDC role with GetItem/PutItem permissions.
EC2 can use its instance role. Never share a development store with production. Development defaults to
`.dev/refresh-state.sqlite`; its parent directory and database are private. Configure DynamoDB TTL on `expires`.

Storage failures, transport failures, 5xx and recovery conflicts preserve the session and return a retryable error.
Recovered absolute access-token expiry is respected, including zero remaining lifetime: the successor is saved before
rotating again. Only a definitive `invalid_grant` ends the sign-in. Sign-out is saved before the cookie is cleared.
Tests in `tests/refresh-recovery.test.ts` cover competing refreshes, process restart, lost replies, expired recovery,
stale cookies, storage failure and sign-out racing a refresh. All replicas must use this protocol before traffic is
switched; do not roll back to the old token-refresh code once these sessions are in use.


Ting 0.4 receivers: set `SILICON_TING_BACKEND_URL` to the Ting service (it keeps the
Ting sign-in in a cookie of its own host) and allow this website's `SILICON_DM_URL` in Ting. The account UUID is checked before and after
the socket opens; Settings → Notifications offers Ting sign-in if needed.
The direct socket wakes the existing DM sync reader and never sends read ACKs.
See `docs/reference/ting.md` for account-wide delivery, recovery and rollout.
