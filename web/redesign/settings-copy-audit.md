# Settings: text audit

Taken from `/settings` on the local stack (Ada, 1440 wide), 2026-12-06. About **1,050 words** on one page; Keyboard
alone is about 550 of them (a little of that is screen-reader text). The aim: every line says one thing the person
needs right there, in about half the words. Detail that is useful but rarely read moves into a disclosure (ⓘ, a
"More" line, or the place where it matters) rather than being cut.

## What goes wrong, page-wide

1. **Two sentences where one does.** Most hints explain the setting and then an edge case ("…Changing it in a
   message's player changes it here too."). Keep the first; move the edge case to ⓘ or drop it.
2. **Section subtitles repeat the title.** "Listening — Listen to messages, and Listen mode." "Sending — Which keys
   send a message." They add a line to scan and say nothing new. Keep a subtitle only where it says *where the setting
   lives* (this browser vs. your account), which is the one thing people genuinely can't guess.
3. **"This browser" vs. "your account" is said five different ways.** The page header says it, then Conversation list,
   Keyboard, Notifications and Report each say it again in prose. One small tag per section does it better (see
   pattern A).
4. **Ids shown as text.** `si:dmc-scout`, `c:dmc-ada` appear in the Select, in each voice header and in Account. Show
   them once (Account) and in tooltips elsewhere.
5. **Placeholders that copy the hint.** Report's fields show the same sentence as placeholder and hint, so it is
   read twice (and read out twice).
6. **Long hints in a phone column.** At 390 the Listen-mode hint runs to four lines; hints over ~12 words break the
   row rhythm there.

## Patterns for the information that must stay

- **A. Scope tag, not prose.** A muted tag beside each section title: `This browser` or `Your account`. Replaces the
  header line and four sentences.
- **B. ⓘ disclosure on a row.** The kit's Tooltip (or a small Popover for anything with a link or a key) behind an
  info icon after the label. For the edge cases: speed syncing with the player, spoken messages keeping their voice,
  the plain-keys rule in Keyboard.
- **C. Say it where it happens.** A rule that matters only in one state appears only in that state: the notification
  "blocked" text only when blocked (already so), the Keyboard rules only while a key is being recorded.
- **D. Fold the long reference.** Keyboard: show the groups closed with a count ("Messages · 11"), and the search
  field on top; opening a group or searching shows the rows. The cheatsheet (⇧/) remains the place to *read* them all.

## Section by section

| Section | Now | Proposed | Pattern |
| --- | --- | --- | --- |
| Page header | For this browser, and for the account you are signed in with. | *(drop; each section carries its tag)* | A |
| Voice · subtitle | How your Silicons sound when you listen to them, and how you sound. | How your Silicons sound, and how you sound. | |
| Voice · Silicon header | Scout's voice / si:dmc-scout · Chosen by you on Dec 6, 2026, 00:43 | Scout / Chosen by you, Dec 6 *(full time and id in the title tooltip)* | 4 |
| Voice · Silicon note | How Scout sounds when you, or anyone it talks with, listens to its messages. Its spoken messages keep the voice they were sent in. | Everyone who listens to Scout hears this voice. ⓘ *Spoken messages keep the voice they were sent in.* | B |
| Voice · your note | How your messages sound when someone listens to them. | What people hear when they listen to you. | |
| Listening · subtitle | Listen to messages, and Listen mode. | *(drop)* | 2 |
| Play on arrival | When a Silicon sends a spoken message to the conversation you have open, it plays as soon as it is ready. | Spoken messages in the open conversation play as they arrive. | |
| Speed | For everything you listen to, with the pitch kept. Changing it in a message's player changes it here too. | For everything you listen to. ⓘ *Pitch is kept. The player's speed and this one are the same setting.* | B |
| Listen mode default | Every conversation you open reads new messages from Silicons aloud, one after another. Turn it off for one conversation with the headphones in its header (⇧⌘L). | New messages from Silicons are read aloud. ⓘ *Turn it off for one conversation with the headphones in its header (⇧⌘L).* | B |
| Conversation list · subtitle | How the list of conversations looks in this browser. | *(drop; tag: This browser)* | A |
| Row styles | A large photo beside the name and the last message. / The same, smaller and closer together. / The name on top, two lines of message under it. / Name and message on one line. The most at once. | *(the mini previews already show this: drop the hints, or keep one word each: Spacious / Smaller / Two lines / Densest)* | |
| Sending · subtitle | Which keys send a message. | *(drop)* | 2 |
| Enter sends | Shift+Enter starts a new line. Quick for short messages. | ⇧↩ for a new line. | |
| ⌘+Enter sends | Enter starts a new line. Calm for long messages. | ↩ for a new line. | |
| Direct messages · subtitle | Choose who can start a chat with you. | *(drop: the switch says it)* | 2 |
| Only contacts | Anyone else asks first, and you answer in Requests. | Others send a request first. *(Requests as a link)* | |
| Keyboard · subtitle + intro | Every shortcut, and your own keys for them. / Choose a shortcut's keys and press the new ones. Plain keys such as N work outside text fields only; a sequence such as G then S can be replaced by a combination. Changes stay in this browser. | Click a shortcut's keys to change them. *(tag: This browser; the plain-keys rule appears while recording)* | A, C |
| Keyboard · rows | 37 rows always open | Groups closed with counts; search on top | D |
| Keyboard · rows | "Use other keys" printed twice per row | Once (the second is likely screen-reader text duplicating the visible label: check) | 5 |
| Keyboard · footer | Every shortcut has its default keys. | *(drop, or show "Reset all" only when something is changed)* | C |
| Notifications · subtitle | When this browser tells you about new messages. | *(drop; tag: This browser)* | A |
| Notifications · blocked | This browser blocks notifications from DM. Allow them in the site's settings (the icon before the address), then switch this on. | Blocked by this browser. Allow notifications in site settings (the icon left of the address). | C |
| Notifications · footer | Desktop notifications show messages this tab already has. The tab's title counts what is unread either way. | ⓘ on the switch | B |
| Account · subtitle | Who you are signed in as. | *(drop)* | 2 |
| Account · care | You look after Scout and Quill. You choose their voices, and you can read their conversations with Viewing as, under the conversation list. | You look after Scout and Quill. ⓘ *Choose their voices above; read their chats with Viewing as.* | B |
| Account · source | Your name, photo and sign-in come from Silicon Accounts; change them there. DM records no telemetry. | Name, photo and sign-in are managed in Silicon Accounts. *(no-telemetry line moves to Report, where it answers a real question)* | |
| Report · subtitle | Tell the people who build DM what went wrong. | *(keep, shorter:)* Tell the DM team what went wrong. | |
| Report · fields | Hint and placeholder are the same sentence | Placeholder only: "What you did, what you expected, what happened." / "Link to a fix in teamofsilicons/silicon-dm" | 5 |
| Report · privacy | The report carries what you write, this website's version (web-0.18.0) and your id (c:dmc-ada). Nothing else. | Sent with: your words, website version, your id. Nothing else. ⓘ *web-0.18.0 · c:dmc-ada. DM records no telemetry.* | B |

## Size after

Roughly **450 words** visible with Keyboard folded (from ~1,050), with nothing lost: every removed sentence is either
redundant or one click away behind ⓘ.

## Kit notes

- ⓘ needs an icon-only Tooltip trigger beside a label; if Silicon UI has no "info hint" piece, that is an upstream
  proposal (an `InfoHint` / `Label` with `hint="tooltip"`), not a DM component.
- Scope tags can be the kit's `Badge` (neutral, sm).
- Folded keyboard groups can be the kit's Accordion / Disclosure if it ships one.

## Not touched

`understanding/UNDERSTANDING.md` wording that these sentences may come from is the Carbon's; check that no line here
is quoted from it before rewording. `docs/start/website.md` describes Settings and should follow whatever lands.
