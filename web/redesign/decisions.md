# Decisions

What Anil has decided for DM's website as it moves onto Silicon UI, and why. Read before every task.
Format: `- <decision>. Why: <reason>. (YYYY-MM-DD)`

## Scope
- Move the website onto Silicon UI in steps: package and theme first, then the shell (AppShell with the rail, PageBar),
  then lists and controls, with these notes kept as we go. Why: Anil chose "package and theme" as the first step, on a
  branch named `compact`, stacked on PR #24 (`codex/dm-interface-contacts`). (2026-12-04)

## Silicon UI
- **The npm package, pinned exactly** (`@teamofsilicons/silicon-ui` 0.9.0), never a copy in the app. The 33 components
  DM had copied from the registry (October, about 0.3) are gone, with `silicon-ui-registry.json`. Why: Silicon UI's
  rules §3; Accounts, the Apps store and Workbench are on the package. (2026-12-04)
- **One temporary copy: the ⌘K palette** (`components/foundation/shell/command-palette/`). Silicon UI's
  CommandPalette lacks `filter`, `onQueryChange` and `emptyLabel`, which DM's ⌘K needs to rank a conversation named by
  the query above an action that merely contains its letters. DM's old copy had them; Silicon UI's main never did. The
  copy is 0.9.0's component plus those three props, marked in the code, excluded from the guardrails by name, and goes
  away when Silicon UI ships them (or AppShell's `commands` takes a filter). Why: rules §4's exception, while the
  library change is proposed. (2026-12-04)
- **Experimental parts allowed:** `dropdown-menu`'s parts, `nav-list` and `segmented-control`'s xs size, which DM
  already used. Why: the same opt-ins as the account site. (2026-12-04)
- **Older code is tolerated, never added to:** 68 raw controls in `eslint-suppressions.json` and 294 raw CSS values in
  `silicon-ui-baseline.json`. Both may only shrink; a file that is redesigned leaves both. (2026-12-04)
- **Public pages copy with Silicon UI's CopyButton**, a small client island that brings Motion to the landing page.
  The site's own markup copy of the button (borrowing Silicon UI's CSS) is gone. Why: no borrowed component CSS (rules
  §1, §3). (2026-12-04)

## Look
- **Silicon UI's TOS look as it ships**: the #FCFCFC page, the text ladder, TOS blue for links and focus, near-black
  filled buttons, the neutral dark, squircle corners, **compact** density, **Allo at roundness 20** (app/fonts.ts, the
  store's file). DM's warm paper, blue primary, BDO Grotesk, Hedvig Letters Serif and Geist Pixel Square are gone;
  `--font-serif` and `--font-pixel` read Allo until each rule naming them moves to a type role. Why: Anil's design
  choices for every TOS app (Allo at 20, compact). (2026-12-04)
- **Light, Dark and System stay.** lib/theme.ts sets `<html data-theme>`, which is what Silicon UI's dark reads.
  (2026-12-04)
- **Profile photos stay 30 % squircles** (`--avatar-radius`, `--avatar-corner-shape`). Why: DM's own choice, set
  through Silicon UI's tokens; open for Anil to change. (2026-12-04) On Niladri's version, Carbons' photos are circles
  (below, 2026-12-09).
- **Squircles are native only.** DM's own `[data-sq]` surfaces draw through `corner-shape` (styles/squircle.css, as the
  store's); the script that painted an SVG fallback (lib/squircle) is gone, so browsers without `corner-shape` get round
  corners, as Silicon UI's own components do there. (2026-12-04)
- **The frame never scrolls**: html and body carry no overflow (silicon-ui-check fails it); the chat's frame is the
  window's height and clips. AppShell's page box takes this over in the shell step. (2026-12-04)

## Open
- **Fixes 0.9.0 lacks (found 2026-12-04; Anil: upstream them first, proposed in teamofsilicons/silicon-ui#72).** DM's vendored kit carried local edits that are not in
  Silicon UI 0.9.0, so moving to the package loses them until they are upstreamed: Dialog scrolls a focused control
  into view (Tab in a tall dialog); Dropdown menu hides key hints on touch screens; Hold to confirm's label is read once
  (axe, WCAG 2.5.3); Inline edit's slot width and room for its actions (Save and Cancel hung past it); JSON viewer's
  tree item names start with their visible words (axe, 2.5.3); Segmented control's stable LayoutGroup id (memory);
  Shortcut recorder's one focus indicator (a blue ring over its ink edge) and its name while recording (axe, 2.5.3);
  Tooltip opens on focus only from the keyboard (it stayed up after a click on a menu item, phones too); User menu's
  name carries initials only when drawn, its sheet without aria-modal (axe), and its keys at full contrast (axe, 1.4.3).
  ("Esc" as Escape's name is in 0.9.0.) The e2e axe checks will likely fail on some of these. The account site met the
  same and sent its patch upstream (Silicon UI 0.5.0, PR #41).

## Niladri's version (branch `explore/calm-compact`)
- **Start from `compact`, not from `explore/calm`.** Why: since `explore/calm` branched (2026-10-12), main replaced the
  conversation screens its calm look was built on (components/product and components/calm → components/chat), so a
  merge would mean rebuilding them anyway (30 files clash with compact, 34 with main). `compact` already has the newer
  chat (uploads, GIFs, mentions, voice, contacts), this Settings and device sign-in. `explore/calm` (0913566, local
  only) stays as the reference; each calm choice to carry over is decided on its own and recorded here. (2026-12-09)
- **A Carbon's photo is a circle; a Silicon's and a group's a 30 % squircle.** Replaces "Profile photos stay 30 %
  squircles" above. Why: Niladri's calm design (DM-SPEC "Avatars": the shape is the main way to tell Silicons and
  people apart, with no badge). How: `--avatar-radius` / `--avatar-corner-shape` in styles/tokens.css default to the
  circle and `[data-kind="silicon"]`, `[data-kind="group"]` set the squircle; every face DM draws says its kind
  (AccountAvatar, GroupAvatar, AccountChip, the account picker). The circle is the default because the account menu
  draws the signed-in Carbon in a floating panel outside the page, where no `data-kind` reaches, and only Carbons sign
  in to the website. Groups keep Anil's squircle: the calm spec does not shape them. (2026-12-09)
- **Only your words sit in a bubble, and it is neutral.** Other people's and Silicons' messages are plain text on the
  page; yours sit in the soft grey (the foreground mixed 5.5 % into the page, the colour received bubbles had), not the
  light blue. A quote in someone else's message takes that soft grey as its own card, since there is no bubble for it
  to be lighter than; in yours it stays the lighter card. Plain messages keep the bubble's padding, so their words line
  up with the sender's name and a selected message's accent edge stays clear of the text. Why: Niladri's calm design
  (DM-SPEC §7.1: "Other people's and Silicons' messages have no box"; yours on a neutral surface), where the box
  itself says "you" and blue is kept for what is new and where you act. Unchanged from Anil's: sizes, line height 1.6,
  the typing dots' bubble. (2026-12-09)
- **What else from `explore/calm` comes over: the look, the frame and the sections; the rest is already here.** Niladri
  asked (2026-12-10) for the earlier exploration's changes on this branch. Compared item by item with D-062 to D-064 on
  `explore/calm`, `compact` already has, often more fully, the group invitations in the sidebar, "(n) DM" in the tab
  title, the "To" picker, files as cards (with real uploads), quote jumps, the "New" line, the jump count, "last seen"
  and typing in the header, drafts that save themselves, deleting asked in place, the box ready to type in, Silicon UI
  from npm, Allo and the chips. Those keep Anil's versions. Brought over: the three items below. (2026-12-10)
- **Warm paper, light and dark.** Reverses "DM's warm paper … gone" above, on this branch only. Why: the calm design's
  palette (DM-SPEC tokens: canvas #F2F1EE, a white page, warm greys, ink #1B1B19; at night #0F0F0E and #191917). How:
  styles/tokens.css warms Silicon UI's own greys instead of overriding components: the calm canvas, hover and press are
  the kit's `--neutral-2/3/4` roles, the rest of the ramp and the text ladder keep the kit's lightness with a warm hue
  (oklch, 85°), and `--background` is white. Muted text is one step darker than the kit's (51 % lightness), which keeps
  4.78:1 on a muted fill and 5.09:1 on the canvas (the kit's own value fell to 4.49:1 on the warmer fill). Accent and
  status colours are the kit's: TOS blue already matches the calm accent. (2026-12-10)
- **The calm frame: the list on the canvas, the page in a box.** Why: DM-SPEC §3, the sidebar on the canvas beside a
  white centre card. How: shell.module.css draws it the way Silicon UI's AppShell draws its page box (`--canvas`,
  `--page-line`, `--radius-container`, the same gap and padding), from 768 px where the sidebar shows; the details panel
  is a box of its own; phones keep one pane with no frame. The open conversation in the list is a white card with the
  page's hairline. Viewing a Silicon's conversations edges the page box in the Silicon violet (the calm "looking in").
  Not taken from the calm spec: its 18 px card corner and card shadow (DESIGN.md: borders, not shadows; Silicon UI's
  container corner instead). AppShell itself is not used: the chat's three-column frame with the details panel has no
  place in it yet (redesign/priorities.md, Next 1). (2026-12-10)
- **The conversation list in three sections: Silicons, Groups, People.** Why: the calm design's sidebar, where the
  kind of conversation is where it sits. How: lib/chat/sections.ts (tested in tests/chat-sections.test.ts) sorts the
  loaded list: Silicons are a roster by name with the ones you look after first (`custodian_of`, or the Silicon naming
  you as its custodian) and a little space after them; Groups (and conversations of several) and People keep the
  newest-first order. Each section folds with a heading (Silicon UI's ghost Button, `aria-expanded`), says "2 unread"
  when folded, and has a + (IconAction: Message a Silicon, New group, Message someone) shown on hover and keyboard
  focus, always on touch screens. ⌥↑ / ⌥↓ follow this order. While the pointer is over the list, rows keep their
  places. The + for Silicons and People opens the same New conversation dialog (it has no filter by kind). Search,
  ↑/↓, the fluid hover (one per section, so a heading is never taken for a row) and loading more as you scroll work as
  before. Not used: Silicon UI's NavSection, whose rows are its own NavItems and whose marker would follow the
  conversation rows' `aria-current`. Left out: the calm sidebar's unread dot instead of the count. (2026-12-10)
