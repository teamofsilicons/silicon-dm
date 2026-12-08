# DM handoff for Claude Code

Everything Claude Code needs to make the real Silicon DM work and look like the latest prototype ("Silicon DM calm", version 10).

## What's in this folder

| File | What it is |
|---|---|
| `DM-SPEC.md` | The full spec: behaviour, layout, components, attention rules, copy, data needs, build plan. **Start here.** |
| `tokens.css` | Colours (light and dark), type scale, radii, layout sizes, motion. |
| `CLAUDE.dm.md` | Short standing rules to paste into the repo's `CLAUDE.md`. |
| `reference/screens/` | 15 screenshots of the latest prototype, numbered to match the build plan. |
| `reference/silicon-dm-prototype.html` | The working prototype. Open it in a browser. It loads Preact from unpkg.com, so it needs a network connection. The story runs live from 10:53. |
| `reference/prototype.css`, `reference/prototype.js` | The prototype's styles and code, with fonts stripped. Use them to look up exact values and behaviour, not to copy into the app. |
| `reference/agent-chat-interaction-patterns.md` | The agent-chat pattern spec that DM builds on. |

## How to use it

1. Copy this folder into the DM repo as `docs/dm-handoff/`.
2. Paste the contents of `CLAUDE.dm.md` into the repo's `CLAUDE.md`.
3. Start Claude Code in the repo and give it the prompt below.
4. Review the Phase 0 gap report before letting it build. Then do one phase per pull request.

## Prompt to give Claude Code

```
Read docs/dm-handoff/README.md and docs/dm-handoff/DM-SPEC.md in full, look at every screenshot in docs/dm-handoff/reference/screens/, and open docs/dm-handoff/reference/silicon-dm-prototype.html if you need to see behaviour.

Then do Phase 0 only: map the spec (sections 3–14) to this codebase's existing components, data and APIs, and write a gap report covering
- what already matches,
- what needs changing in the UI,
- what needs backend or Silicon support (spec section 17),
- anything in the spec that conflicts with how the repo works today.

Keep this repo's stack, component library and patterns. Don't port the prototype's code. Don't write code yet; wait for me to review the report.
```

After the report, start each phase with:

```
Do Phase N from docs/dm-handoff/DM-SPEC.md section 19. Follow CLAUDE.md's DM rules and the copy deck in section 16. When done, check the phase's acceptance criteria in light and dark mode at 1440×900 and 390×844, compare with the matching screenshots, and list anything you put behind a flag because the backend isn't ready.
```

## Screenshots

| # | Shows |
|---|---|
| 01 | Juniper's conversation: a blocking question with its answers under it, the work block, the live strip |
| 02 | The same, with the Silicon's details panel |
| 03 | The file viewer following the slide being built |
| 04 | Share |
| 05 | More actions |
| 06 | Spreadsheet viewer, a row selected, a colleague's comment on it |
| 07 | Answered in place (buttons folded, "✓ You answered …") |
| 08 | Handover: "Two things before it goes to Q3 launch" |
| 09 | Handover answers settled in their rows |
| 10 | Needs-you view in the panel (only a later item left) |
| 11 | Wren's question for Thursday (grey, not counted) |
| 12 | Work block with updates expanded |
| 13 | Dark mode |
| 14–15 | Phone: thread and list |
