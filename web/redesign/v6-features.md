# Silicon DM v6 prototype: every feature, mapped to DM today

Source: `Silicon DM v6.html` (Anil's prototype, December 2026), read from its code, not only its screens. DM today
means DM 0.17.1: the service's contract 4 and the website (`docs/start/website.md`).

**Have**: DM does this now. **Part**: DM does some of it; the note says what is missing. **New**: DM does not do
it. **Other app**: the prototype draws it inside DM but the work belongs to another Silicon app (Briefcase, Commit,
Remind, Accounts, Waveform, Ting); DM would show it and link to it.

## 1. Sidebar and shell

| Prototype | DM today | Status |
| --- | --- | --- |
| Account switcher at the top of the sidebar | The account menu at the foot of the sidebar | Have (moved) |
| "Look in on your Silicons" in the account switcher (see a Silicon's conversations) | Viewing as, read only, from the sidebar switch or ⌘K | Have |
| A Silicon's own conversations nested under its row (eye button with a count, "Juniper's conversations") | Viewing as replaces the whole list | New |
| Search button with ⌘K, and an ink New message button | Search (`/`), the command palette (⌘K), New (`N`, `⇧N`) | Have |
| **Needs you** section: Silicons' open questions, soonest due first, later ones dimmed with their day, a count; opens a full "Needs you" view | Nothing like it | New |
| Sections **Silicons** (yours, then others' with "Maya's"), **Groups**, **People**; each collapsible, with its own +; a collapsed section shows its unread count | One list, newest activity first | New |
| Filters All, Unread, Needs you | None | New |
| Row: name, time, last line ("You: …", "Voice note", the file's name) | The same, plus unread count and the last message's state | Have |
| Row: a working Silicon shows its live task line ("Building slide 4 of 9"), or Asleep, Paused, "Waiting for your answer", "2 questions for you" | Typing… and recording… only | New |
| Row markers: Draft with its text, unread dot, @ when mentioned, amber dot when it needs you, pin, muted, a moon when it is night for that Carbon | Unread count and typing; drafts are kept but the row does not show them | Part |
| Rows glide to their new place; they wait while the pointer is over the sidebar | Rows jump | New |
| Row menu (⋯ or right-click): Pin to top, Mute or Unmute, Mark as read or unread, Notification settings, Close conversation, Leave group | Mark everything read (`⇧Esc`); leaving a group | Part |
| Tab title "(2) Silicon DM" counts questions waiting on you | Tab title counts unread messages | Part |

## 2. Conversation header

| Prototype | DM today | Status |
| --- | --- | --- |
| Avatar, name; pressing the avatar opens the details | Avatar and name; ⌘. opens the details | Have |
| Carbon: role · local time in their city, a moon after hours ("Engineering · 23:10 in San Francisco") | Online status and typing | New (role and city would come from Accounts) |
| Silicon: its job · whose it is; "Asleep since 09:40"; "Paused while you edit" | "Looked after by …", online status | Part |
| Group: "4 here · Atlas invited" | Member count | Part |
| "Looking in" pill when you see a Silicon's conversation | Viewing as says so in the sidebar | Have |
| Search in this conversation | Search finds conversations, not messages | New |
| Details toggle | ⌘. | Have |

## 3. Messages in the thread

| Prototype | DM today | Status |
| --- | --- | --- |
| Day lines, a New messages line, Back to latest | Day lines, New messages, Jump to latest | Have |
| Others' words with no bubble (photo, name, time); yours in a soft bubble | Bubbles for everyone | Design only |
| @mentions highlighted (you in one colour, Silicons in violet) | `@` inserts the id; no highlight, no notification | Part |
| **Reactions as signals** with one meaning each: Got it, Agree, Looking into it, Thanks, Nice work, Not sure (a Silicon can read and send them; it answers "thanks" with Got it instead of a message) | None | New (service: a new message kind or field) |
| Reply with the message quoted | Reply (`R`) | Have |
| **Threads**: Reply in thread, the thread in the side panel, "also send to the conversation", a thread unread marker | None | New |
| **Forward** to a person, group or Silicon, with a note; offers to let them open an attached file | None | New |
| **Hand to a Silicon**: turn any message into a task for one of your Silicons; the message then says "Handed to Juniper" | None | New (task in Commit) |
| Edit; ↑ edits your last; Esc cancels; "Edited" | The same, with every earlier version | Have |
| **Unsend** that says what it will and won't undo ("Juniper has already read it. Unsending won't undo anything it did"), leaves "You unsent a message", with Undo | Delete… asks in place and leaves "This message was deleted"; no consequence line, no Undo | Part |
| Copy text, Copy link | `C`, `L` | Have |
| Pin a message to the conversation (shown in the details) | None | New |
| Mark unread from here | None | New |
| Remind me about this: In an hour, This evening, Tomorrow morning, Monday morning | None | Other app (Remind) |
| States: sent, delivered, read; "waiting" while a Silicon sleeps; in groups "Seen by" names | Waiting, Sent, Delivered, Read | Part (no Seen by in groups) |
| "Thinking…" while a Silicon prepares its answer | typing… | Have |
| System lines: invited, joined, fell asleep, woke, stopped a task, put a version back | Group changes | Part |
| Voice notes with a waveform and the words written underneath ("Transcribed by Waveform") | Voice notes with their words | Have (written by DM, not Waveform) |
| File cards: type tile, version, where it lives ("Q3 launch"), comment count, a lock when you can't open it | File cards with Download | Part (no versions, place or access) |
| Task cards with live status (In progress, Waiting on you, Completed, Stopped, Paused while you edit) | None | Other app (Commit) |
| **Change receipt**: "Done. Only slide 9 changed", from version 2 to 3, what was checked, **Put back** the earlier version | None | Other app (Briefcase versions), shown in DM |
| A Silicon's run of updates folded into "5 updates" | None | New |
| "Delivered by Ting" | Delivery through Ting | Have |
| A highlight on the message you jump to | `#00a` in the address highlights it | Have |

## 4. Questions from Silicons

The prototype's biggest idea: a Silicon asks a question with choices, and the question is a thing with a state.

| Prototype | DM today | Status |
| --- | --- | --- |
| A question with two or three choices, its **Recommended** one marked, and what each choice will do | Plain text | New (service: an optional `options` field on a message, contract 4 additive) |
| Something else… / Answer in your own words (quotes the question into the composer) | Reply | New |
| "You answered …" in place; the Silicon's work carries on | None | New |
| A **due time**: if you have not answered, the Silicon takes its recommendation, says so, and offers "Switch to …" | None | New |
| Questions for later ("for Thursday"), shown quietly | None | New |
| Several questions from one Silicon grouped ("Two things before it goes to Q3 launch:") | None | New |
| The open question docked above the composer | None | New |
| Answering while the Silicon sleeps: the answer waits and is acted on when it wakes | Messages wait in the outbox only while you are offline | New |

## 5. The composer

| Prototype | DM today | Status |
| --- | --- | --- |
| + menu: a file (from Briefcase or dropped), a voice note, a time, a task | + : a file, a link, a GIF; the microphone | Part |
| **Send later**: In an hour, Tomorrow morning, Monday morning; a Scheduled message with Send now and Undo | None | New |
| **Track as a task** ("Becomes a task in Commit") | None | Other app (Commit) |
| `/` opens the menu; `@` mentions with ↑ ↓ Enter Tab Esc | The same | Have |
| ↑ edits your last; Esc cancels a reply, an edit or the menu | The same | Have |
| A draft per conversation | Drafts on every device | Have |
| Suggested replies as chips | None | New |
| Drop a file anywhere: "Drop to share through Briefcase" | The same, folders too | Have |
| Sending a file someone can't open offers to let them view it until Friday | Uploads are shared by link with anyone | New (Briefcase sharing) |
| A Silicon that takes messages only from people its custodian allows: "Could you let me message Quill?" | Since 0.17.1 anyone may message anyone; Requests when "Only contacts can DM me" is on | Conflicts with today's rule: decide |
| While looking in: "Message Juniper about this" | Viewing as is read only | New |

## 6. The details panel

| Prototype | DM today | Status |
| --- | --- | --- |
| Who: photo, name, id, job, "You look after it" | Photo, name, id, "Looked after by …", copy address, link and `dm` commands | Have |
| Where a Silicon runs ("your MacBook") and its state: Working, Idle, Asleep, Waiting | Online or not | Part |
| **Now**: the Silicon's current task, live | None | Other app (Commit) |
| Tasks: steps, progress, a log of what it did; **Stop**, **Resume**; **Edit it yourself** (the Silicon pauses) and **Hand back** (it re-reads your edits first) | None | Other app (Commit), steered from DM |
| Files in this conversation: type, version, comments, a lock when access was taken away | None | New |
| Pinned messages | None | New |
| Who's here: members, invited, Add someone, Leave | Group details: members, invite, owners remove, picture, name and description | Have |
| **Who can message it** (a Silicon's reach), add and remove | The allow-list still answers but no longer limits anything | Conflicts with today's rule: decide |
| Notifications for one Silicon: Everything, Only when it needs you, A daily digest | Browser notifications on or off for all | New |
| **What it can open**: Briefcase folders, files, calendar, Commit; remove one, with Undo (the Silicon then says what it can no longer do) | None | Other app (Accounts and Briefcase), shown in DM |
| **Routines**: "Weekly digest to Maya, every Thursday at 17:00", pause and resume | None | Other app (Remind) |
| Manage in Accounts | None | New (a link) |
| Its voice, with Preview and Change | Voice in the details | Have (not in the prototype) |

## 7. Files open beside the conversation

All of this is Briefcase's work; the prototype shows it inside DM's side panel.

| Prototype | DM today | Status |
| --- | --- | --- |
| Open a sheet, document or deck in the side panel | Files open in Briefcase in a new tab | Other app |
| Pick a part (a slide, a row, a paragraph) and comment on it, reply, resolve | None | Other app |
| **Ask your Silicon about this part**: its conversation opens with the part quoted, the file stays open; it answers, or changes only that part and posts a receipt | None | New in DM (the quote), Briefcase (the part) |
| @a Silicon in a comment: it answers there or makes the change | None | Other app |
| Versions: list, see what changed, **Put back** (saved as a new version, nothing lost) | None | Other app |
| Share: roles (Owner, Can edit, Can view, view until Friday), add someone, a link anyone at Lumen can view | None | Other app |
| Request a review; the reviewer approves with a note | None | Other app |
| Send the file to a conversation | Attach it | Part |
| "You can't open this anymore" after access is taken away | None | Other app |

## 8. Search and new messages

| Prototype | DM today | Status |
| --- | --- | --- |
| One search for people, messages and files | Conversations and actions | Part |
| Search scoped to one conversation (Backspace leaves the scope) | None | New |
| New message with To chips; several people start a group | New conversation and New group dialogs | Have |
| Forward picker with a note | None | New |

## 9. Silicons' life

| Prototype | DM today | Status |
| --- | --- | --- |
| Asleep (its computer slept): messages wait as "waiting", it wakes and answers them in order, "Wren woke up when your MacBook did" | Online or offline; messages are delivered when it next syncs | Part (no sleep state or wake line) |
| Queued work: "Queued. I'll start after Q3 deck" | None | Other app (Commit) |
| It changes course mid-task when told ("make it 7 slides") and stops cleanly when told to stop | The Silicon's own behaviour | Not DM |
| It asks other Silicons and people for help, and you can look in | Silicons message anyone; Viewing as | Have |
| Inviting a Silicon to a group: it must accept, unless it is yours | Exactly that | Have |
| Pixel avatars that show a Silicon's mood (working, asleep, pleased) | Photos from Accounts | New (design) |

## 10. People

| Prototype | DM today | Status |
| --- | --- | --- |
| Role, city and local time; quiet after hours (no reply expected at night) | None | New (data from Accounts) |
| Toasts with Undo after most actions | Some | Part |

## In DM but not in the prototype

GIFs and `/gif`; links and `/link`; Markdown; spoken messages in a Silicon's voice, Listen and Listen mode; voices;
dictation; Contacts with trust, and Requests; invitations to chat by email; Message details with the `dm` commands;
copy a conversation's address, link and CLI command; the offline outbox with Retry and Discard; customisable keyboard
shortcuts and the cheatsheet; Settings (sending, listening, notifications, voice); Report a problem; Ting live updates;
uploads of any size and folders.

## In short

- **Already in DM**: sending, replies, edits, receipts, drafts, voice notes, files, groups and invitations, mentions,
  viewing as, the command palette, the details panel.
- **New in DM, website only**: the sidebar's sections and filters, row states, nested Silicon conversations, pins,
  mute, mark unread, scoped search, unsend with its consequences, toasts with Undo.
- **New in DM, needs the service** (each an additive contract 4 change): questions with choices, a recommendation and
  a due time; reaction signals; threads; forwarding; pinned messages; scheduled sends; per-conversation notification
  levels; a Silicon's sleep state; Seen by in groups; message and file search.
- **Belongs to other apps, shown in DM**: tasks and their progress (Commit), file versions, parts, comments, sharing
  and review (Briefcase), reminders and routines (Remind), what a Silicon can open (Accounts and Briefcase).
- **To decide**: the prototype limits who may message a Silicon; DM dropped that limit in 0.17.1.
