# Silicon DM log

What changed, newest first, with the date and the reason. Decisions with a lasting effect are
also recorded in `decisions.md`.

## 2026-12-08

- Added the "Silicon DM calm" design handoff to `docs/dm-handoff/`: the spec, tokens, design
  rules, the agent-chat pattern spec and 15 screenshots. Redesign work refers to it from here.
  The prototype's code and HTML stay out (D-061).
- `web/app/apple-icon.tsx`: `pnpm lint` failed on one warning about `<img>`. The icon is drawn by
  `ImageResponse`, where `next/image` cannot run, so the rule is switched off for that one line,
  with the reason beside it. `pnpm lint` passes again.
