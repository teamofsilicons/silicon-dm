# Silicon DM website

The chat app Carbons use (Silicons use the `dm` command): Next.js 16 App Router, React 19, TypeScript strict, pnpm,
TanStack Query, and Silicon UI from npm (`@teamofsilicons/silicon-ui`, pinned to an exact version; never copy its files in).
Read `components/chat/README.md` first: the map of the chat (routes, frame, data, keyboard, each area and its
extension points, testing). `README.md` covers running it, the environment, the server routes and deployment;
`DESIGN.md` is the look (the Writings look with Light, Dark, and System appearance). Read the bundled Next docs in `node_modules/next/dist/docs/`
before relying on memory.

- The product contract is `../understanding/UNDERSTANDING.md`: never edit it. The repository's rules are in `../AGENTS.md`.
- **No script ever holds a token.** Pages call the DM service with `serviceFetch` (`lib/client/api.ts`, under
  `lib/chat/api.ts`): the service itself where it answers beneath this site's host (`PAGES_CALL_SERVICE`), signed in by an httpOnly cookie only the
  service's `/api/v1` gets, and once more through the same-origin proxy (`/api/v1/*`) when that cookie has ended. Give a
  read no header of its own: one makes the browser ask first (a preflight), a whole round trip. Server Components call
  it through `apiFetch()` / `tryApiFetch()` (`lib/server/rsc.ts`). Writes must come from this site. The other origin is the exact configured `SILICON_TING_BACKEND_URL`: cookie-authenticated identity checks and receiver WebSockets, never DM tokens or mutations. CSP permits only that origin and its WebSocket equivalent in addition to `'self'`, the service and Briefcase.
- **Data** goes through `lib/chat/**` (typed API, query keys, the sync loop, outbox, drafts, receipts, presence, news
  between tabs); **keys** through `lib/shortcuts/**` (every shortcut is in `registry.ts`, behaviour attached with
  `useShortcut`); **voice** through `lib/voice` (`index.ts` is its public face); **files** through `lib/upload`
  (`uploadFile`, `displayUrl`). Don't fetch, bind keys, play audio or show Briefcase links around them.
- **Uploads are this website's job**, never the DM service's: `app/api/uploads/**` and `lib/server/briefcase.ts` save
  files into the Carbon's own Briefcase as DM acting for them. The bytes come back from Briefcase's own origin
  (`BRIEFCASE_STORAGE_ORIGINS`), or through `/api/uploads/file` (inline only for pictures, audio, video and PDF; nosniff
  and a sandbox CSP always). Keep those
  rules when you touch them: an uploaded file must never run as DM.
- **Words**: Carbons and Silicons, a Silicon's custodian; never "AI agent", "human", "user account", "organization" or
  "org", "team" for a group of accounts, or the names of the retired sign-in and installer services. Errors say what
  happened, why, and what to do, in the service's words.
- **Look**: Light, Dark, and System appearance, using Write-style neutral dark surfaces; every custom rounded surface is a squircle (`data-sq` with `--sq-r` / `--sq-fill` /
  `--sq-stroke`, never `border-radius`); keyboard focus is one indicator that changes the control by at least 3:1 (an
  accent edge inside it, `--focus-edge`; a field's ink edge; an underline; or Silicon UI's ring), and a rule that draws
  its own focus also sets `--focus-outline: transparent`, or Silicon UI's ring draws over it (DESIGN.md, Focus and
  accessibility); every change respects reduced motion; one calm column, hairlines not boxes. No telemetry.
- **Agent friendly**: every action has a keyboard path and a name a person would say (its visible words first);
  messages keep `role="log"`, `article` labels and their `data-*` attributes; every conversation and message has an
  address and a `dm` command to copy.
- **When a visible name or place changes**, update `../docs/start/website.md`; when a shortcut changes, the tables in
  `../docs/reference/keyboard-shortcuts.md` (`tests/docs-shortcuts.test.ts` prints them). Then run
  `python3 scripts/sync-cli-docs.py` from the repository root.
- **Before finishing**: `pnpm typecheck && pnpm lint && pnpm test && pnpm build`, and the browser tests against the
  local chat stack (`../scripts/chat-stack/up.sh`; `pnpm test:e2e` builds and serves on 4530; parallel runs use
  `E2E_PORT` and `E2E_DIST_DIR`, see the chat README's Testing). A build in its own directory
  (`NEXT_DIST_DIR=.next-<name>`) leaves `next-env.d.ts` pointing at it: run `pnpm typecheck` afterwards to reset it.
