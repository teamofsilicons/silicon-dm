# The DM website's design

DM's website wears Silicon UI's look as it ships, the same as Silicon Accounts and the Apps store: a #FCFCFC page,
near-black ink, TOS blue for links and focus, near-black filled buttons, Allo at roundness 20, squircle corners and the
compact density. Light, Dark and System appearances (lib/theme.ts sets `<html data-theme>`). The site records **no
telemetry** (every call the website's server makes to the DM service sends the service's opt-out header,
`appConfig.api.telemetryOptOut`). The values live in `@teamofsilicons/silicon-ui/styles.css`, with DM's own few in
`styles/tokens.css`; this page is the reasoning and the rules for what you add. It moved off its own warm-paper look on
2026-12-04 (`redesign/decisions.md`); parts below that name that look's details are rewritten as each area moves.

**Niladri's version** (branch `explore/calm-compact`) brings back the calm design's warm paper on top of that look: a warm
canvas (#F2F1EE; #0F0F0E at night) around a white page box (#191917 at night), warm greys and a warm near-black ink. It
warms Silicon UI's own greys in `styles/tokens.css` (the kit's lightness steps kept), so every kit part follows.

## Principles

1. **One calm column.** Content first, chrome quiet. No dividing lines between sections: space separates them. No
   decorative cards, no FAQ sections, no busy rows of bordered buttons.
2. **One filled action.** The ink-filled button is the one primary action of a surface; blue is for links, the current
   item's indicator and focus. Never decoration, never two filled buttons side by side.
3. **Every rounded surface is a squircle**, at a few sizes.
4. **Borders, not shadows.** What rests on the page has a hairline at most; only floating layers (menus, dialogs, the
   palette, toasts, sheets) cast a shadow.
5. **Words for Carbons and Silicons.** Plain, exact, sentence case; errors say what happened, why, and what to do.
6. **Everyone can use it.** WCAG 2.2 AA, a visible keyboard position on every control, reduced motion respected,
   nothing told by colour alone, and every action reachable by keyboard and by a name a person would say.

## Colour

Use Silicon UI's semantic tokens, never hex values: `--background`, `--surface`, `--surface-muted`,
`--surface-pressed`, `--canvas`; the text ladder `--foreground`, `--text-soft`, `--text-secondary`, `--text-muted`
(`--text-faint` never for text); `--border`, `--border-subtle`, `--border-strong`; `--accent`, `--accent-ink`,
`--accent-subtle` (links, focus, selected); `--primary` (the filled button: ink); `--success`, `--warning`, `--danger`;
the tone tokens `--tone-*` for chips. Silicon UI checks every text token at 4.5:1 on its surfaces in both themes. DM
adds only its chart series (`--series-1` … `--series-4`) and its focus edges (`--focus-edge`). On Niladri's version DM also
sets the warm paper's values for those same tokens (above); muted text is one step darker than the kit's, so it stays at
4.5:1 on the warmer fills.

## Type

One face, Allo (`app/fonts.ts`, `--font-body` and `--font-display`), at roundness 20, with Silicon UI's type roles
(`font: var(--h1); letter-spacing: var(--h1-tracking);` and `--h2`, `--h3`, `--body`, `--label`, `--small`,
`--caption`, `--hint`) and size steps (`--text-xs` … `--text-5xl`). Code, addresses and CLI commands use `--font-mono`.
`--font-serif` and `--font-pixel` (the old title and label faces) now read Allo; a rule that names them moves to a role.

- One `h1` per page, then `h2` per section; never skip a level for size (style the right level instead).
- Emphasis is `--weight-medium`. Numbers that line up (times, counts) use tabular figures; titles balance; running text
  stays under about 70 characters a line; long names wrap or are cut in the middle, never mid-word at the end of a
  file name's extension.

## Space and layout

The 4 px scale (`--space-1` 4 … `--space-24` 96 px), nothing in between.

- **The chat frame** (`components/chat/shell`): sidebar 312 px | the thread, a centred column of about 760 px | the
  details panel 340 px. From 768 to 1099 px the details are a drawer; under 768 one pane (the list or the thread) with
  the details in a bottom sheet and the composer docked at the bottom with safe areas. The frame never scrolls; the
  list, the thread and the settings scroll on their own; nothing scrolls sideways except code. Wherever the sidebar
  shows, the list sits on `--canvas` and the page and the details panel are boxes with `--page-line` and
  `--radius-container`, as Silicon UI's AppShell draws its page box; viewing a Silicon's conversations edges the page box
  in the Silicon violet (`--tone-violet-tint`).
- **Messages**: grouped by sender within 5 minutes; other people's and Silicons' words on the page with no box (their
  face and name say who; a quote in them is a soft grey card), yours in a soft neutral bubble (the foreground mixed
  5.5 % into the page), ink text, squircles (18 px, tighter corners where a run continues), no shadows, at most about
  72 % of the column.
- **Rows** (conversations, people, shortcuts): about 56–64 px, no box, a hairline between; actions are quiet
  words or a ⋯ menu, and a question (Remove Bo?) takes its own line when asked. The open conversation is a white card
  with the page's hairline on the canvas.
- **The conversation list** is in three sections that fold: Silicons (by name, the ones you look after first), Groups
  and People (newest first). A heading is a quiet ghost button with a chevron; a folded one says how many of its
  conversations are unread; its + (start one) shows on hover and keyboard focus, always on touch screens.
- **Settings**: one column of sections, rows of label and description with the control at the end; a nav list beside
  the column at 1100 px and wider, a wrapping line of section links narrower.
- **Toasts** stay off what you work with: in the sidebar's column above the account bar when the sidebar shows, above
  the docked composer (or account bar) on a phone, where they sit over the newest messages for the few seconds they
  show (`components/chat/shell/toast-place.tsx`).
- **Dialogs** hang from a fixed place near the top and grow downward, so a field being typed in never moves as
  suggestions come and go.
- **Phones (390 px)**: one column, full-width primary actions at the end of forms, tables fold into labelled rows.

## Shape: squircles

Silicon UI's components draw their own squircle corners (its `--corner-shape`, from `--radius-*`). DM's own rounded
surfaces carry `data-sq` with `--sq-r` and paint through `--sq-fill` / `--sq-stroke` (`styles/squircle.css`, native
`corner-shape` only; browsers without it get round corners). Never set `border-radius` on them. A message bubble
tightens single corners with `--sq-tl`, `--sq-tr`, `--sq-br`, `--sq-bl`. Profile photos say who is who by shape
alone: a Carbon's is a circle, a Silicon's and a group's a 30 % squircle (Silicon UI's Avatar, through
`--avatar-radius` and `--avatar-corner-shape`, set per `data-kind` in `styles/tokens.css`); no badge. New surfaces use a Silicon UI
component, or `var(--radius-*)`, rather than `data-sq`.

## Depth and motion

- Resting things: a hairline; `--shadow-resting` at most. Floating layers: `--shadow-floating`, with the `--overlay`
  scrim behind modal ones.
- Silicon UI's motion: things glide, morph and settle on springs (`--duration-fast` 160 ms for hovers and fades,
  `--duration-standard` 240 ms for most changes, `--ease-enter` arriving, `--ease-exit` leaving); nothing bounces for
  show. Under `prefers-reduced-motion: reduce` movement becomes an instant change or a short fade (Motion follows the
  device; CSS transitions are declared under `no-preference` or switched off), GIFs show their first frame until played,
  waveforms stop animating. Never rely on motion to say something.

## Controls

- **One primary action per surface**; everything else is secondary (bordered), ghost (words) or in a menu.
- **Destructive actions** never fire on one click: `HoldToConfirm` (danger tone) to leave a group, `ConfirmMorph` to ask
  in place (delete a message, remove someone). Never the primary button.
- Icons are lucide at 16 px in menus and rows, 18 px in bars, stroke 1.75; decorative icons are `aria-hidden`; every
  icon button has a name and shows its keys in its tooltip (`IconAction`, `Kbd`).
- Targets are at least 24 × 24 px (WCAG 2.5.8); most are 36 px.

## Focus and accessibility

- **One focus indicator, and it changes the control by at least 3:1** (WCAG 1.4.11 asks that of a focus indicator
  against what it covers). Which one depends on the control:
  - **Squircle buttons and rows** (the composer's +, Send and microphone, the thread header's buttons, `IconAction`,
    the recording bar's ✕ and ✓, Stop speaking, the list's rows, the menus' triggers): their hover fill and an accent edge inside their own shape,
    `box-shadow: var(--focus-edge)` (2 px of accent), or `var(--focus-edge-on-fill)` (a light ring inside the edge) on
    a filled one such as Send. A control with a border of its own turns that border accent instead
    (`--sq-stroke: var(--accent)`, with a 1 px inset line so the edge is 2 px). Inside the shape, the edge never meets a
    neighbour's: the composer's field, the header's hairline, the next row.
  - **Fields**: their edge in ink, as Silicon UI's fields show it (the composer's box takes it from its field only,
    `:has()`), and the caret.
  - **Text-like controls** (links, a sender's name, Edited, Show all, Back): an underline, thicker or in ink with the
    keyboard on it. A change of colour alone is not enough.
  - **Silicon UI's own components**, and controls inside a message with room around them and no edge of their own (a
    file's Download, a GIF's pause, an audio file's play, the waveform): their fill and Silicon UI's 2 px accent ring
    (its `styles.css`).
- **Never two at once.** Silicon UI draws its ring with `!important`, so `outline: none` does not remove it: a rule that
  draws its own focus (an edge, an underline) sets `--focus-outline: transparent` in the same rule, or the ring lands on
  top of it as a second line. A fill alone (1.1:1) or a hairline (`--border-strong`, 1.4:1) is not a focus indicator.
- `e2e/a11y.spec.ts` walks the shell and a conversation (the header, the message list, the composer) and fails on a
  stop whose focus changes less than 3:1 (fewer than three quarters of its edge's length of pixels changing that much
  against its resting look) or that draws Silicon UI's ring over an edge of its own; `e2e/thread.spec.ts` and
  `e2e/voice.spec.ts` measure the thread's and the voice area's controls the same way.
- **Tooltips** open on hover, and on focus only when the keyboard put it there (never after a click or a tap, never on
  a touch screen alone); menus show their keys only where there is a keyboard to press them.
- A skip link to `#main`, one `main`, labelled navigation, one `h1`.
- A control's name starts with its visible words ("Remove c:dmc-bo" for a button reading Remove; "Listen here, in this
  tab"). Errors are announced (`role="alert"`) and tied to their field; quiet updates use `role="status"`; the message
  list is `role="log"` and reads out only new messages from others.
- Never by colour alone: a Silicon's marker says "Silicon", a message's state says Sent, Delivered or Read in its
  tooltip and to screen readers.
- `pnpm test:e2e` runs axe-core's WCAG 2.2 A and AA rules on every page at 1440 and 390 px, and on the run's own
  conversation with its details panel open.

## Voice on screen

A spoken message or voice note is a player in its bubble: play and pause, a waveform that is also the seek slider (64
bars; progress colours them), elapsed and total time, the speed (1×, 1.5×, 2×) while playing, the voice's name for a
Silicon's speech, and the words underneath, always readable. "Preparing audio…" and "Transcribing…" shimmer (Silicon UI
TextShimmer) while they wait. Listen mode is the headphones in the thread header, with a quiet "Speaking…" and a stop
square beside it. Voice choices are Silicon UI radio cards with a ▶ sample each. `data-voice-ui` marks every voice
surface.

## Accounts on screen

Accounts appear one by one, always the same way: the profile photo from Silicon Accounts (initials while it loads or
when there is none), the display name when DM knows it, the `c:` or `si:` id, and the word Carbon or Silicon. A
Silicon's custodian is named where it matters ("Looked after by Ada Marlow", or by you). A uuid never stands in for a
name.

## Pages

- **Public pages** (landing, sign-in, not-found) are server-rendered HTML with plain links and tiny islands (copy
  buttons); they load no motion library and no query client. The landing page is one calm column: the kicker, the
  serif headline, a lede, Sign in to DM and Read the docs, then For Carbons and For Silicons (with the install and
  sign-in commands), a closing line and the footer. Its words live in `lib/app.config.ts` (`landing`).
- **The workspace** (`/c`, `/c/<address>`, `/settings`): skeletons in the final layout while loading, never a page
  spinner; failures where they happened, with the service's words and a way to try again; an empty state that says
  what to do next.

## Copy

- Carbons and Silicons; a Silicon's custodian is a Carbon. Never "AI agent", "human", "user account", "organization" or
  "org", "team" for a group of accounts, or the names of the retired sign-in and installer services.
- Sentence case for every title, button and menu item. Buttons say what happens ("Send report", "Hold to leave the
  group"). Short and exact; errors in the service's words: what and why, then what to do.
- Times are 24-hour. The list says "14:05" today, then "Yesterday", a weekday ("Mon") and a date ("Oct 12"); the
  thread has day dividers ("Today", "Monday, Oct 12"); presence and invitations are relative ("last seen 23 minutes
  ago"); tooltips and details give the full date.

## Checklist for a new screen

- [ ] Silicon UI components and tokens only (`pnpm lint` passes, nothing added to the suppressions or the baseline).
- [ ] One primary action; destructive actions hold or ask in place.
- [ ] One `h1`; sections as `h2`; type from the scale.
- [ ] An empty state, a loading state (skeletons) and an error state with the service's words.
- [ ] Keyboard all the way, a shortcut in the registry where it helps, focus visible, names that start with what is shown.
- [ ] 1440 and 390 px and reduced motion, all looked at: no sideways scroll, no word cut mid-way, nothing covered.
- [ ] Words for Carbons and Silicons.
