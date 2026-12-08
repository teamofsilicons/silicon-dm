# The `compact` branch: what changed

The DM website moved onto Silicon UI (TOS look, Allo, compact), and Settings and the chat were reworked on top of it.
Branch `compact`, stacked on `codex/dm-interface-contacts` (PR #24); pull request
https://github.com/teamofsilicons/silicon-dm/pull/25. Only the website (`web/`) and its docs change: the DM service, the
CLI and the Rust client are untouched. Written 2026-12-08.

Why each choice was made is in `web/redesign/decisions.md`; every step, one line each, is in `web/redesign/log.md`.

## 1. Silicon UI, from npm

- `@teamofsilicons/silicon-ui` 0.9.0, pinned exactly. The 33 components DM had copied from the registry (about 0.3)
  are gone, with `components/silicon-ui/`, `silicon-ui-registry.json` and `vendor/silicon-ui/`.
- Kit pieces now used directly: Button (icon buttons and Send included), ButtonLink, Badge, Alert, Popover,
  BottomSheet, Accordion, NavList, RadioCards, Switch, SegmentedControl, SearchField, ShortcutRecorder, CopyButton.
- Guardrails: Silicon UI's ESLint rules and `silicon-ui-check` run in `pnpm lint`. Older raw controls and raw CSS
  values are tolerated by baselines (`eslint-suppressions.json`, `silicon-ui-baseline.json`, now 276) that may only
  shrink.
- One temporary copy: the ⌘K palette (0.9.0's CommandPalette plus `filter`, `onQueryChange`, `emptyLabel`), until the
  kit ships those props.

## 2. The look

- Silicon UI's TOS look as it ships: the #FCFCFC page, the text ladder, TOS blue for links and focus, near-black filled
  buttons, the neutral dark, squircle corners, compact density.
- Type: Allo at roundness 20 (`app/fonts.ts`, with its OFL licence). BDO Grotesk, Hedvig Letters Serif and Geist Pixel
  are gone.
- Light, Dark and System appearance stay. Profile photos stay 30% squircles. Squircles are native `corner-shape` only
  (the SVG fallback script is gone).
- The conversation list's hover glides from row to row (Silicon UI's fluid hover).

## 3. The chat

- **Message bubbles are easier to see** (latest change): received messages are a soft grey and yours a light blue,
  mixed from the theme's own page, text and accent colours instead of the kit's `--surface-muted` / `--accent-subtle`,
  which sat about 3% off the page. Line height inside bubbles is 1.6 (was 1.45). A quoted reply is a lighter card
  inside its bubble, so it reads as its own block and its words keep contrast. The typing dots and the "being read
  aloud" bubble use the same fills. (`components/chat/thread/thread.module.css`)
- Switching conversations happens in place, without reloading the page.
- The command palette (⌘K) ranks a conversation named by what you type above actions that merely contain the letters.

## 4. Settings, rebuilt

- **One section at a time**, picked from the side nav; the address says which (`/settings#voice`, `#keyboard`, …;
  the old `#listening` still lands on Voice & listening). On wide screens the Settings title and the nav stay put and
  only the section scrolls; on a phone the whole page scrolls.
- **Voice & listening** is one section. Voices are a list with one row per account: the Silicons you look after first
  (the one you came from on top), then you. Each row shows the face, the name and the voice at 14px, and one press
  opens the picker (a popover, a bottom sheet on a phone). No more per-voice "Default" labels or a row of repeated
  buttons. The details panel keeps Preview and a Change button that opens the same picker.
- **Text cut roughly in half** (the audit is `web/redesign/settings-copy-audit.md`): each section carries a small tag,
  "This browser" or "Your account", instead of sentences saying so; edge cases sit behind an ⓘ popover beside the
  label (`components/chat/common/info-hint.tsx`, temporary until the kit has a label hint); Report says exactly what is
  sent.
- **Keyboard**: the groups are folded with counts ("Messages · 11") and open on demand; searching shows every match
  flat; the "restore defaults" footer appears only when something was changed.
- Account menu → Settings and the Requests link move within the page instead of reloading.

## 5. Signing in and running it locally

- **Device sign-in** for running the site on your own machine against the live DM service: `pnpm dev:live`
  (`scripts/web-live.sh`) serves http://localhost:4120, shows a short code, and you approve it at Silicon Accounts,
  the way `dm login` does. No app secret is needed; uploads are off; it is refused in production.
  (`lib/server/device.ts`, `app/auth/device/`, `app/sign-in/device-sign-in.tsx`, `tests/device.test.ts`)
- A development-only playground at `/playground/sidebar` tries DM on AppShell in several layouts (including the
  "Inbox (v5)" calm layout) with made-up conversations.

## 6. Temporary pieces (marked in code, to remove later)

- Silicon UI's RadioCards ring fix (teamofsilicons/silicon-ui#73), carried as a pnpm patch and a CSS rule until a kit
  release includes it.
- The ⌘K palette copy (section 1), `InfoHint` (section 4) and one `:has()` rule that lets the voice row's content fill
  the kit Button.
- Ten fixes DM's old copied kit carried that 0.9.0 lacks, proposed upstream in teamofsilicons/silicon-ui#72.

## 7. Checks

- `pnpm typecheck`, `pnpm lint` and 376 unit tests pass; the CLI's packaged docs match `docs/`.
- Settings end-to-end tests (details, voice, accessibility on every section) pass at 1440 and 390, light and dark.
- Known failures outside this work: text contrast on the selected conversation row (about 4.1:1), and Scout's
  `--speak` command failing on the local stack in the phone voice test. CI's "Dependency policy" fails on Rust
  advisories inherited from the base branch; the fix is PR #26.

## 8. Merging another design onto this

The work most likely to overlap: `web/components/chat/**` (thread, sidebar, settings, voice), `web/styles/tokens.css`,
`web/app/fonts.ts`, `web/package.json` and `pnpm-lock.yaml`. Design choices made here are listed in
`web/redesign/decisions.md`: keep or replace each one deliberately rather than taking either side wholesale.
