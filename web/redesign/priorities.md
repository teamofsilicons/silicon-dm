# Priorities

DM's website on Silicon UI, in order. Every session reads this first and updates it before finishing: move done items
to Done (with the commit), add what came up, keep Now to one item.
Decisions are in [decisions.md](decisions.md); every change is in [log.md](log.md). The product contract is
`../../understanding/UNDERSTANDING.md` (never edited).

Last updated: 2026-12-04

## Now
1. **Bring back the fixes 0.9.0 lacks** (decisions.md, Open): proposed upstream in
   https://github.com/teamofsilicons/silicon-ui/pull/72. Once it merges and ships in a release, move the pin to that
   version and drop the Open item.

## Next
1. **The shell** on AppShell (`rail`, `brandMark`, ⌘K through `commands`, the account slot) and PageBar breadcrumbs on
   Settings, Contacts and Requests. The details panel (a third column at 1100 px and wider, a drawer from 768, a bottom
   sheet on phones) has no place in AppShell yet: decide with Anil, and propose it upstream if it needs a slot.
2. Silicon UI: propose `filter`, `onQueryChange` and `emptyLabel` for CommandPalette (or a filter on AppShell's
   `commands`), then delete `components/foundation/shell/command-palette/`.
3. Lists and controls: conversation rows on ListRow, sidebar sections on NavList, badges on Badge/Chip, and the 68
   raw controls in `eslint-suppressions.json` onto Silicon UI's (what is missing, such as the message bubble or the
   composer, is proposed upstream).
4. Type: move the rules that name `--font-serif`, `--font-pixel` and the `.serif` / `.pixel` classes to Silicon UI's
   type roles (`--h1`, `--label`, `--caption` …), then drop those names from styles/tokens.css.
5. Clear `silicon-ui-baseline.json` (294 raw values in 22 CSS modules) as each screen is rebuilt; move DM's own
   `[data-sq]` surfaces to Silicon UI components or plain `var(--radius-*)` and drop styles/squircle.css.
6. The Open Graph image (app/og.png) still draws in BDO Grotesk and Hedvig from assets/og.

## Done
- 2026-12-04: package and theme (branch `compact`): Silicon UI 0.9.0 from npm, the TOS look with Allo at 20 and compact
  density, native squircles, Silicon UI's guardrails in `pnpm lint`. Not committed yet; the signed-in screens and
  `pnpm test:e2e` are not checked (no local DM service or Accounts).
