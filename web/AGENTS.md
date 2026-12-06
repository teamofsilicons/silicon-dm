# Silicon DM website

**Moving onto Silicon UI:** read `redesign/priorities.md` and `redesign/decisions.md` first, and update them and
`redesign/log.md` before finishing a task. Build nothing a design does not show; when a layout leaves a gap, ask Anil.

The chat app Carbons use (Silicons use the `dm` command): Next.js 16 App Router, React 19, TypeScript strict, pnpm,
TanStack Query, and Silicon UI from npm (`@teamofsilicons/silicon-ui`, rules below).
Read `components/chat/README.md` first: the map of the chat (routes, frame, data, keyboard, each area and its
extension points, testing). `README.md` covers running it, the environment, the server routes and deployment;
`DESIGN.md` is the look (Silicon UI's TOS look with Light, Dark and System appearance). Read the bundled Next docs in `node_modules/next/dist/docs/`
before relying on memory.

- The product contract is `../understanding/UNDERSTANDING.md`: never edit it. The repository's rules are in `../AGENTS.md`.
- **The browser never holds a token.** Pages call the DM service through the same-origin proxy (`/api/*`,
  `lib/chat/api.ts`), Server Components through `apiFetch()` / `tryApiFetch()` (`lib/server/rsc.ts`). Writes must be
  same-origin. The browser uses this site for DM data. The one exception is the exact configured `TING_BROWSER_ORIGIN`: cookie-authenticated identity checks and receiver WebSockets, never DM tokens or mutations. CSP permits only that origin and its WebSocket equivalent in addition to `'self'`.
- **Data** goes through `lib/chat/**` (typed API, query keys, the sync loop, outbox, drafts, receipts, presence, news
  between tabs); **keys** through `lib/shortcuts/**` (every shortcut is in `registry.ts`, behaviour attached with
  `useShortcut`); **voice** through `lib/voice` (`index.ts` is its public face); **files** through `lib/upload`
  (`uploadFile`, `displayUrl`). Don't fetch, bind keys, play audio or show Briefcase links around them.
- **Uploads are this website's job**, never the DM service's: `app/api/uploads/**` and `lib/server/briefcase.ts` save
  files into the Carbon's own Briefcase as DM acting for them, and serve the bytes back only through
  `/api/uploads/file` (inline only for pictures, audio, video and PDF; nosniff and a sandbox CSP always). Keep those
  rules when you touch them: an uploaded file must never run as DM.
- **Words**: Carbons and Silicons, a Silicon's custodian; never "AI agent", "human", "user account", "organization" or
  "org", "team" for a group of accounts, or the names of the retired sign-in and installer services. Errors say what
  happened, why, and what to do, in the service's words.
- **Look**: Silicon UI's as it ships (Allo at roundness 20, compact), with Light, Dark and System appearance; DM's own
  rounded surfaces are squircles (`data-sq` with `--sq-r` / `--sq-fill` / `--sq-stroke`, never `border-radius`) until
  each moves to a Silicon UI component; keyboard focus is one indicator that changes the control by at least 3:1 (an
  accent edge inside it, `--focus-edge`; a field's ink edge; an underline; or Silicon UI's ring), and a rule that draws
  its own focus also sets `--focus-outline: transparent`, or Silicon UI's ring draws over it (DESIGN.md, Focus and
  accessibility); every change respects reduced motion; one calm column, hairlines not boxes. No telemetry.
- **Agent friendly**: every action has a keyboard path and a name a person would say (its visible words first);
  messages keep `role="log"`, `article` labels and their `data-*` attributes; every conversation and message has an
  address and a `dm` command to copy.
- **When a visible name or place changes**, update `../docs/start/website.md`; when a shortcut changes, the tables in
  `../docs/reference/keyboard-shortcuts.md` (`tests/docs-shortcuts.test.ts` prints them). Then run
  `python3 scripts/sync-cli-docs.py` from the repository root.
- **Before finishing**: `pnpm typecheck && pnpm lint && pnpm test && pnpm build`, every changed screen looked at in
  light and dark at 1440 and 390 px, and the browser tests against the
  local chat stack (`../scripts/chat-stack/up.sh`; `pnpm test:e2e` builds and serves on 4530; parallel runs use
  `E2E_PORT` and `E2E_DIST_DIR`, see the chat README's Testing). A build in its own directory
  (`NEXT_DIST_DIR=.next-<name>`) leaves `next-env.d.ts` pointing at it: run `pnpm typecheck` afterwards to reset it.

## Silicon UI (the design system)

Build every screen with `@teamofsilicons/silicon-ui`. Rules: https://github.com/teamofsilicons/silicon-ui/blob/main/docs/rules.md

- Before writing UI, read `node_modules/@teamofsilicons/silicon-ui/components.json` (every component, its import
  path and exports) and the component's types in `node_modules/@teamofsilicons/silicon-ui/components/<name>/`.
  Live previews: https://ui.teamofsilicons.com/<name>.
- Import components from `@teamofsilicons/silicon-ui/<name>`. Never write a raw <button>, <input>, <select>,
  <textarea> or <dialog>; never copy, patch or restyle a component; never import its .module.css.
- In CSS, spacing, radius, colour and font-size come from tokens: var(--space-*), var(--radius-*), var(--…colour…),
  var(--text-*). No raw px, rem, hex, rgb() or oklch() for those. A z-index of 10 or more is a var(--layer-*) token;
  the app's own header, sidebar and toolbars stay below var(--layer-overlay).
- The frame holds still: never put overflow or a vh height on html, body or :root. The chat's frame is the window's
  height and only its panes scroll; AppShell's page box takes this over (redesign/priorities.md).
- The product's look is set only in `styles/tokens.css`. Do not change it to make a screen work.
- If a component, variant or behaviour is missing: STOP and tell the Carbon what is missing. Do not build a workaround.
  The one exception today is the ⌘K palette's marked copy (`components/foundation/shell/command-palette/`).
- Older code is tolerated by `eslint-suppressions.json` and `silicon-ui-baseline.json`; both may only shrink. A file
  you redesign leaves both entirely.
- Before finishing: `pnpm lint` (ESLint and `silicon-ui-check`) passes.
