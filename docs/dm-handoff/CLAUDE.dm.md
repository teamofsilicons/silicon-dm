# Silicon DM: standing rules

Add this section to the repo's CLAUDE.md so every Claude Code session follows it. The full spec is in `docs/dm-handoff/DM-SPEC.md`.

## Design rules for DM
- **Two colours carry meaning in the thread:** orange (`--need`) means "needs you"; purple (`--si`) means "a Silicon is working right now" or "looking in". Everything else is ink or grey: tiles, ticks, reactions, names, version chips. No new colours in the thread.
- **Five type sizes:** 11.5, 12.5, 13.5, 15, 19–20. Two weights: 400 and 500. Message text is 15/1.6; names are 13.5 medium in ink.
- **Avatar shape tells Silicon from person:** a rounded square (30% radius) for a Silicon, a circle for a person. No extra badge.
- **A Silicon's question:**
  - The answer buttons sit under the question itself, with an orange "Needs your answer" tag.
  - Its pick is marked "Recommended".
  - A faint default line appears only when there's a deadline.
  - Sharing and access questions have no recommendation and no deadline.
- **Interrupt only for what blocks work.** Non-blocking questions wait for the handover list. Questions tied to a day are grey ("For Thursday") and not counted. A second blocking question joins the open one.
- **Each task is one block in the thread** that updates in place: status, progress, the files it's making, folded updates.
- **Nothing moves under the pointer:**
  - Answers settle in place, and size changes animate (.45s folds).
  - Sidebar rows don't reorder while hovered.
  - No toasts or sounds for arriving questions. Toasts only confirm the user's own actions, with Undo.
- **Opening a file** puts it in the right panel, which widens to `min(660px, 45vw)`. The selected part offers Comment and Ask (the Silicon).
- **Copy:** use the copy deck in DM-SPEC.md section 16. Plain sentences, no exclamation marks. A Silicon's messages stay under 140 characters.
- **Don't fake backend behaviour on the client:** defaults at deadlines, joining questions, reachability, asleep queues. If the backend can't do it yet, put it behind a flag and say so.
- **Check every change** in light and dark mode at 1440×900 and 390×844, against `docs/dm-handoff/reference/screens/`.
