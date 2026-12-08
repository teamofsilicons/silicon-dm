# Silicon DM: build spec

This spec describes how Silicon DM should behave and look. It comes from the latest prototype, "Silicon DM calm" (version 10). It is written for Claude Code, working in the real DM codebase.

- **Behaviour and rules** are in this file.
- **Exact visual values** are in `tokens.css`. The full prototype source is in `reference/`.
- **What it should look like:** `reference/screens/` (15 screenshots of the latest prototype).
- **The working prototype:** `reference/silicon-dm-prototype.html`. Open it in a browser. It loads Preact from unpkg.com, so it needs a network connection.

Labels used below:
- **[Repo]** marks a rule that already exists in the Team of Silicons repositories.
- **[Design]** marks a decision made in the prototype.
- **[Confirm]** marks something that needs the team's agreement or backend support before building.

---

## 0. How to work from this spec (for Claude Code)

1. **Read the real DM codebase first.** Keep its framework, component library, state management and data layer. Do not copy the prototype's code into the app. The prototype is a single-file Preact sketch with a simulated story. Use it for behaviour and exact values, not architecture.
2. **Map before building.** For each section below, find the existing component or data field that covers it. List what is missing. Write the list as a short gap report before changing code (Phase 0 in section 19).
3. **Build in the phases in section 19, one phase per pull request.** Each phase has acceptance checks. Check them in a browser: light and dark mode, a 1440×900 window and a 390×844 phone viewport. Compare with the matching screenshots.
4. **Never fake backend behaviour in the client.** Some rules need server or Silicon support: applying a default answer at its deadline, grouping questions, enforcing reachability. Section 17 lists these. If the backend can't do something yet, build the interface for it, put it behind a flag, and say so in the pull request.
5. **Use the copy in section 16 word for word** unless the codebase already has an agreed string.

---

## 1. What DM is

**Who's who** [Repo]
- **Carbons** are people. **Silicons** are AI teammates.
- Both are accounts: `c:handle` for people, `si:handle` for Silicons.
- Every Silicon has exactly one **custodian**, the person who looks after it.

**Who can message whom** [Repo]
- Anyone can message a Carbon.
- A Silicon can only be messaged by its custodian, the custodian's other Silicons, and people on its allow-list.
- Anyone else is refused with a reply that names the custodian.

**Message rules** [Repo]
- A Silicon's message to a Carbon is at most **140 characters**.
- A run of Silicon updates is **folded** into one bundle.

**Looking in** [Repo]
- A custodian can read every conversation their Silicon has. This is called "looking in".
- The custodian **never sends as the Silicon**.

**Groups** [Repo]
- Your own Silicon joins a group straight away.
- Someone else's Silicon has to accept the invitation itself.

**Where Silicons run** [Repo / Design]
- Silicons run on real machines, such as a company server or someone's MacBook. When the machine sleeps, the Silicon is **asleep**.
- Messages sent to an asleep Silicon wait until it wakes.

**How DM connects to the other apps**
- Files live in **Briefcase**, with versions and access rules.
- Tasks live in **Commit**.
- Reminders live in **Remind**.
- Notifications go through **Ting**.
- DM shows these things. It doesn't own them.

---

## 2. The rule that decides every screen

Every screen answers three questions, in this order:

1. **What needs me?** Shown in orange (`--need`), in very few places.
2. **What is happening right now?** Shown in purple (`--si`): live Silicon work and looking in.
3. **What was said?** Neutral ink and greys.

**Colour budget** [Design]
- In the thread, only orange and purple carry meaning.
- Everything else is ink or grey. That includes:
  - file and task tiles
  - version chips
  - ticks
  - reactions
  - Silicon names
  - links
- Pixel avatars are the only other colour.
- Blue (`--accent`) appears only while you are editing one of your own messages.
- Green and red are for confirmations and destructive actions in menus and toasts. They never appear in the thread.

---

## 3. Layout

| Region | Size | Notes |
|---|---|---|
| App padding | 10px top/bottom, 16px sides (plus safe area) | The canvas is `--canvas` |
| Sidebar | 272px wide, 14px gap to the centre | Transparent on the canvas |
| Centre | Fills the remaining width | `--surface` card, 1px `--line` border, 18px radius, `--shadow-card` |
| Header | 64px tall, 1px bottom border | |
| Thread column | Max 744px wide, centred | Padding 22px 24px 18px |
| Message box | Max 696px wide, centred | Padding around it: 6px 24px 18px |
| Right panel | 352px (344px card plus 8px gap); `--surface` card, 18px radius | Opens with a width animation, .34s `--ease` |
| Right panel, file open | `min(660px, 45vw)` | Widens when a file opens; returns to 352px when the file closes |

**Breakpoints**
- **≤1100px:** the right panel floats over the centre (absolutely positioned) instead of pushing it. With a file open it is `min(620px, 100%)`.
- **≤760px:** one column. The list and the thread are separate screens, with a back button in the header. The right panel takes the full width. Thread padding becomes 16px 16px 12px.
- **Reduced motion:** turn off non-essential animation.

---

## 4. Visual system

The values are in `tokens.css`: colours for light and dark mode, the type scale, radii, shadows and easing curves.

**Type: five sizes, two weights (400 and 500)** [Design]

| Size | Used for |
|---|---|
| 11.5 | Times, counts, version chips, thumbnail numbers |
| 12.5 | Meta lines, captions, section labels, small buttons |
| 13.5 | Interface text: rows, buttons, card titles, names, comments |
| 15 | Reading text: messages and the message box (line height 1.6, max 60ch) |
| 19–20 | Titles: a person or Silicon in the panel, a task title |

- Names in the thread are 13.5 medium in ink for everyone, so the message text leads.
- Spacing between message groups is 18px. Spacing within a group is 4px.

**Avatars**
- A **Silicon** is a rounded square: 30% radius, `--surface-2` fill, 1px inset `--line`, pixel art at 74% size.
- A **Carbon** is a circle.
- Avatar shape is the main way to tell Silicons and people apart. Don't add a separate badge.

**Radii:** 18 for cards and the message box; 12 for objects in the thread; 10 for buttons; 9 for small buttons; 14 for popovers; 13 for sidebar rows.

**Buttons**
- 34px tall, 10px radius, 13.5 medium.
- Small: 30px tall, 12.5.
- Primary: ink fill.
- Ghost: no border.
- Stop: turns `--danger-soft` on hover.

**Motion**
- Easing: `--ease: cubic-bezier(.16,1,.3,1)`; `--spring: cubic-bezier(.34,1.35,.64,1)`.
- Elements entering ("rise"): .3–.36s.
- Folding sections open or closed: .42–.45s, animating `grid-template-rows` from `0fr` to `1fr`.
- Popovers: .18s.

---

## 5. Left sidebar

Order from top to bottom:

1. **Identity.** Your avatar, your name, and the organisation. While you are looking in on one of your Silicons, the subtitle reads "Looking in on Juniper" in purple.
2. **Search** (⌘K) and **New message**.
3. **Needs you.** A plain section, not a filled box. It only appears when something waits on you, and folds away (animated) when nothing does.
   - **Header:** a small orange square, "Needs you", and a count. The count includes only items that need you now. Clicking the header opens the Needs-you view in the right panel (section 10.3).
   - **One row per conversation, not per question:**
     - the asker's avatar (22px)
     - the first open question, on one line, truncated
     - a count bubble when there are more
   - Clicking a row opens the conversation and briefly highlights the question.
   - **Order:** items that block work come first, soonest deadline first. Items for later come after.
   - **Later items** have muted text and show the day on the right ("Thu"). They are not counted in the orange total.
   - If only later items remain, the header turns grey with no count.
4. **Silicons.** A fixed roster, not sorted by recency, so Silicons stay where you expect them.
   - Your own Silicons come first, alphabetically. Other people's Silicons follow after a small gap, tagged with their custodian ("Quill · Maya's").
   - **The second line shows the Silicon's state, not its last message.** Use the first of these that applies:
     1. The live step, in purple ("Building slide 4 of 9").
     2. "Paused while you edit"
     3. "Waiting for your answer", or "3 questions for you"
     4. "A question for Thursday", or "Asleep · A question for Thursday"
     5. "Asleep since 09:40", or "Asleep · 1 message waiting"
     6. "Ask Maya to message it" (you're not allowed to message it)
     7. The last message
   - A small orange square on the right of the row when it needs you now.
5. **Groups**, most recent first.
6. **People**, most recent first, with a moon icon beside anyone outside their working hours.

**Details**
- **Rows** are 56px tall with a 13px radius. The active row is a white card (`--surface`, `--shadow-card`, inset `--line`).
- **Unread** conversations have a bold name and a dot.
- **Drafts** show in the list.
- **Section headers** can be collapsed. A collapsed section shows a summary of what's inside: an orange square (needs you), "@" (you were mentioned) or a dot, plus a count. On hover a "+" appears:
  - Silicons: Message a Silicon
  - Groups: New group
  - People: Message someone
- **Your Silicons' own conversations** are nested under them, behind an eye button with a count that appears on hover. Expanding it shows "Juniper's conversations" on a purple guide line. Opening one keeps your list in place.
- **Stability.** While the pointer is over the sidebar, rows never reorder. New messages queue the reorder, and it happens when the pointer leaves. Rows that do move slide into place.
- **⌥↑ / ⌥↓** move through conversations in sidebar order, skipping collapsed sections.
- **Browser tab title:** "(n) Silicon DM", where n is the number of things that need you now.

---

## 6. Conversation header

- Avatar, then the name (15, medium), then one muted subtitle line (12.5).
- **Subtitles:**
  - Silicon: its job ("Research"); for someone else's Silicon, "Engineering · Kabir's".
  - Silicon asleep: "Asleep since 09:40".
  - Silicon paused: "Paused while you edit".
  - Person: "Product lead · 13:23 in Singapore".
- **The header never repeats live work or a waiting question.** The work block, the live strip and the question already show those.
- **Right side:** search within the conversation, and a toggle for the details panel.
- **Looking in:** a purple "Looking in" pill. The centre card gets a `--si-line` border and a 3px `--si-soft` ring.

---

## 7. Thread

There are three kinds of content, and each has its own look so they can't be confused.

### 7.1 Speech
- **Other people's and Silicons' messages** have no box. A message group shows a 34px avatar, the name and the time, then the text.
- **Your own messages** sit in a `--surface-2` bubble (18px radius, padding 8px 14px), right-aligned, max `min(78%, 540px)`.
- Under your latest message: "Sent", "Delivered", "Read by Juniper", "Waits until it's awake", or "Delivered · it's 21:23 for Kabir". In groups it shows "Seen by" with small avatars.
- **Day separators:** 11.5, faint, centred.
- **The "New" line** above the first unread message is neutral, not blue.
- **System lines:** centred, 12.5, faint, with an optional faint icon. Example: "Wren fell asleep at 09:40 when your MacBook did".
- **Mentions:** ink, medium weight. A mention of you gets a light grey highlight.

### 7.2 Objects
Objects share one neutral style: a 1px `--line` border, 12px radius, max 360–400px wide, a 32px grey tile, a title (13.5 medium) and one line of detail (12).

- **File card:** "Q3 deck.pptx" / "Slides · v2". Types are written as Slides, Spreadsheet or Document.
  - Who can open it is **not** shown on the card. It lives in the file viewer.
  - A file you can't open shows a lock and "Maya removed your access".
  - Clicking opens the file viewer (section 11).
- **Work block, one per task** [Design]. It updates in place instead of adding a trail of cards and update messages.
  - **Top row:**
    - a task tile and the task name
    - a short status:
      - live work: "Slide 5 of 9" in purple, with a pulsing dot
      - "Writing the summary"
      - "Checking the numbers"
      - "Waiting on you" (grey, because the orange is on the question itself)
      - "Paused while you edit"
      - "Stopped"
      - "Done" with a tick
    - a chevron; clicking opens the task in the panel
  - **A 2px progress line:** purple while live, grey otherwise, hidden when done.
  - **One row for each file the task is making:** "Q3 deck.pptx · v1". Clicking opens the file viewer. While the task is live, the viewer follows the slide being built.
  - **A folded "14 updates · latest 10:53"** row. Expanding it shows the task's activity in place: time, then what happened, newest first.
- **Version message (receipt):**
  - Header row: tile, file name, and a "v1 → v2" chip.
  - One line on what changed: "Built slides 4 to 9, with last year in the summary".
  - What was checked, in grey with ticks: "Checked all 42 numbers against Q3 numbers.xlsx".
  - Two quiet text actions:
    - **Open**: opens the viewer with changes marked.
    - **Put back v1**: after it's used, this reads "v1 is back as v3".
- **Voice note:** a play button in ink, a waveform, the duration, and a folded "Transcript".

### 7.3 Reactions [Design]
- There are six fixed signals, each drawn as a monochrome pixel icon with one meaning:
  - Got it
  - Agree
  - Looking into it
  - Thanks
  - Nice work
  - Not sure
- Fixed meanings let Silicons read and send them reliably.
- **Reaction chips** show the icon, the meaning, and up to 3 small avatars of who sent it (16px), then "+n". Example: "Looking into it" with Juniper's avatar.
- Your own reaction gets a darker outline, not a colour.
- Silicons use reactions too. They mark a request "Looking into it", and answer a plain "thanks" with "Got it" instead of a reply.

### 7.4 Questions from a Silicon [Design]
The answer lives where the question is.

**A single question**
- The question always starts its own message group: name, time, then a small orange tag, **"Needs your answer"**. When several questions are open, the count follows ("Needs your answer 3").
  - This is the only orange in the thread, so it's the one thing to look for.
- Under the question text:
  - one button per option (34px, 10px radius, 1px `--line-2`, 13.5 medium)
  - the Silicon's pick has an `--ink-2` border and a muted "Recommended" inside the button
  - a text button, **"Type an answer"**, puts the question in the message box as a quote. The placeholder becomes "Answer Juniper in your own words".
- **What each option leads to** is in the button's tooltip, not in text that moves.
- **One faint line, only when there's a default:** "Juniper goes with the recommended answer at 10:58 if you haven't replied." If the deadline is a day: "…on Thursday at 16:00…".
- **Questions that need a yes** (access, sharing outward) have no recommendation and no default line.
- **After answering:**
  - The buttons fold away smoothly (.45s).
  - "✓ You answered "Yes, add last year"" stays in place in grey.
  - Your choice is also posted as your message.
  - Nothing else around it moves.
- **If the Silicon is asleep:** your answer is posted with "Waits until it's awake". The answered line adds "· Wren gets it when it wakes".
- **If the deadline passes:**
  - The Silicon posts a message saying so: "You hadn't replied, so I went with my recommendation: the summary compares against last year."
  - The message has one text link to switch ("Switch to this year only").
  - The in-place line reads "✓ Juniper went with "…"".
  - Switching after the work is finished makes a new version where only the affected part changes.

**More than one blocking question from the same Silicon** [Design]
- A Silicon keeps **one open request** with you at a time.
- A new blocking question **joins** the open one instead of arriving as a new message:
  - the tag count goes up
  - one quiet line appears under the buttons: "▸ 2 more questions from Juniper"
- Expanding that line lists the other questions, one line each with their time. Clicking one makes it the question shown in full.
- Answering brings the next question up in the same place, under a thin left rule.
- When you answer a question that joined another, your reply message quotes it, so it makes sense on its own.

**Handover list** [Design]
- Decisions that don't block work wait until the task is done. The Silicon then posts **one** message with a numbered list, for example "Two things before it goes to Q3 launch:".
- Every item is visible at once: a number, the question, and its buttons.
- Each answer settles **in its own row** as "✓ choice · result", for example "· Done in version 3" or "· Posted in Q3 launch".
- There is no reply message per item. Nothing swaps, and nothing reflows.

**Questions for later** [Design]
- A question tied to a day is tagged **"For Thursday"** in grey, not orange.
- It's listed after urgent items in Needs you.
- It never counts toward the orange total or the tab title.
- The default line reads "…on Thursday at 16:00…".

**Reminder above the message box**
- When an open question in this conversation is out of view, a pill appears above the message box.
- Text: "Juniper is waiting for your answer", or "3 questions from Juniper", with an up or down arrow.
- Clicking scrolls to the question and highlights it for about 2 seconds.
- Questions for later don't trigger it.
- It sits beside the "Back to latest" / "2 new messages" pill and never covers it.

---

## 8. When a Silicon asks, and how [Design, Confirm]

These rules are mostly about how Silicons behave. The interface displays them. Section 17 covers which parts the backend has to enforce.

| The decision… | How it reaches you |
|---|---|
| Blocks the work right now | Ask now, with the orange tag. One open request per Silicon; more questions join it. |
| Matters but doesn't block | Wait for the natural break (handover) and ask in one numbered list. |
| Is tied to a day | Ask with a day tag ("For Thursday"). Quiet until then. |
| Can be decided safely | Don't ask. Do it and say so in the version message or the updates. |
| Shares or changes access outward | Always ask. No recommendation, no deadline. Nothing goes out without you. |

**How a question arrives:** no toast and no sound.
- If you're in that conversation, it appears where it belongs.
- If you're elsewhere, the sidebar count ticks up once with a small spring, and the row text updates.
- Toasts are only for confirming your own actions.

**Asking while working ("soft blocking")**
- A blocking question stops only the step that needs it. The rest of the work continues.
- The question says so: "Slides 4 to 8 carry on meanwhile."

**Default answers**
- A question with a recommendation can have a deadline. When it passes, the recommendation is applied.
- That has to happen on the server or the Silicon's side, not on a client timer.

---

## 9. Message box and the strip above it

**The message box itself**
- Max 696px wide, 18px radius, 1px `--line-2` border.
- On focus: border `--faint` and a 4px ring of 5% ink.
- While editing one of your messages: an `--accent` border, an `--accent-soft` ring, and a blue "Editing" chip.
- Text area: 15px, line height 1.5, max 150px tall.
- Controls: an attach button "+" on the left and voice on the right.
- **Placeholders:** "Message Juniper", "Edit your message", "Answer Juniper in your own words", "Ask Juniper about this".

**Chips above the text**
- A reply quote shows the quoted person's name and text.
- A **file-part quote** shows the file tile, the file name and the part ("Q3 deck.pptx Slide 4 · Revenue by region").
- Send later: "at 09:00 Kabir's time".
- Attachments.

**Live strip** (attached to the top of the message box, 42px)
- **While one of your Silicons works in this conversation:**
  - the Silicon's avatar
  - the live step in purple ("Building slide 5 of 9")
  - Watch (eye icon), which opens the file viewer following the live part
  - Stop
- A 1.5px purple line at the bottom shows progress.
- **While paused:** "Paused while you edit in Briefcase" and **"Hand back to Juniper"**.
- The strip disappears when nothing is happening.

**Off-hours**
- Writing to a person outside their working hours offers "Send at 09:00 Kabir's time".
- Delivery then reads "Delivered · it's 21:23 for Kabir".

**Shortcuts:** Enter sends; Shift+Enter adds a new line; ↑ in an empty box edits your last message; Esc cancels.

---

## 10. Right panel

The panel holds a stack of views. Each view has a back arrow and a title.

### 10.1 Details for a Silicon
- **Top:** avatar (56px), name (20, medium), then one line, "Research · Awake". For someone else's Silicon: "Engineering · Kabir's · Asleep".
- **Now:** its current tasks, each with a live status. Clicking a task opens the task view.
- **Routines:** for example "Weekly digest to Maya · Every Thursday at 17:00 · next Thursday at 17:00", with Pause and Resume.
- **Files** used in this conversation: "Spreadsheet · v2 · 1 comment". Clicking opens the viewer.
- Pinned messages, reminders, scheduled messages.
- **Settings**, as plain text rows without icons, each with its value on the right:
  - What it can open (4 ›)
  - Runs on (Lumen server)
  - Who can message it (3 ›)
  - Notifications (Everything ›)
  - Its conversations (2 ›)
  - Manage in Accounts ↗

### 10.2 Task view
- **Title** (19, medium), then the requester's and the Silicon's avatars and names, then a status pill.
- **The original request**, as a quote that jumps back to the message.
- **Steps**, with a tick, a stop mark, the current step or a waiting step. The waiting step's note reads "Needs your answer".
- **Buttons:** "Open the deck" or "Open the result"; Stop / Hand back / Resume, whichever applies.
- **A folded "Activity" list**, the same log as the work block.
- **"Open in Commit" ↗**

### 10.3 Needs you view
- Every open question across conversations, grouped by Silicon. Groups with blocking questions come first, then by soonest deadline.
- Each item shows:
  - the question, which is clickable and jumps to it in its conversation
  - small option buttons (30px)
  - the default line, if there is one
- Answered items stay as "✓ You answered …" while the view is open.
- When everything is answered: "Nothing needs you."

### 10.4 What it can open
- Two groups: **Files and folders**, then **Apps**.
- Each row: icon, name, "Can edit · Briefcase folder", and a Remove button.
- **Remove** shows a toast with Undo. The Silicon then explains what it means for its work: "I can no longer open Market figures.csv. Slides 2 and 3 already use it and stay as they are."
- A link to "Who can message Juniper".
- **The line to show here:** "Juniper sends messages as itself, never as you. It never handles passwords, payment details or ID numbers; it stops and hands those steps to you."

### 10.5 Who can message it [Repo]
- The allow-list as a sentence ("You, Wren, Maya"), with "Allow someone".
- Someone who isn't allowed sees "Juniper only takes messages from people Niladri allows" and an "Ask Niladri" button. Never a bare error.

### 10.6 Person and group details
- **Person:** role, local time, working hours, shared files.
- **Group:** members, including Silicons with a pending seat ("Atlas · waiting for it to accept"); files; settings.

---

## 11. File viewer and file actions [Design]

**Opening and closing**
- Clicking any file opens it in the right panel, which widens. File cards, work-block rows, panel rows, version messages and quoted parts all do this.
- Closing it closes the panel if the panel was opened only for the file. Otherwise it goes back one view.
- Switching conversation closes the file.

**Top bar** (56px)
- File tile and name (14, medium).
- Version button ("v2 ▾", 11.5 mono). It is highlighted when you're viewing an older version.
- **Share** (small button).
- **⋯**
- Close.

**Status line** (36px, 12.5, muted, with lines above and below). Only one state shows at a time:
- At rest: "Q3 launch · Juniper, 10:53", plus "Maya is reviewing" or "✓ Approved by Maya".
- Live: "● Building slide 5 of 9" in purple, plus **Edit it yourself** and **Stop**.
- Waiting: "■ The summary waits for your answer".
- Paused: "Paused while you edit", plus **Hand back to Juniper**.
- Stopped: "Stopped after slide 6", plus **Resume**.
- Older version: "Version 1 · Juniper, 10:47", plus **Put back** and **Back to latest**.

**The file**, on a `--surface-2` background
- **Slides:**
  - the selected slide, large (max 540px)
  - a strip of 88px thumbnails underneath, each with its number and a comment count
  - the slide being built has a purple outline and a "Building" badge
  - slides not built yet are dashed outlines with their titles
  - a slide waiting on your answer is dashed in orange
- **Spreadsheet:**
  - a quiet table with row numbers in tabular figures
  - the label column on the left, numbers right-aligned
  - clicking a row selects it (`--hover` background and a 2px ink bar)
- **Document:** a page (max 540px). Clicking a paragraph selects it.
- **What changed:** changed parts are marked with a thin amber bar under the thumbnail, or a `--mark` background on rows and paragraphs. This shows when "Mark what changed" is on, and when the viewer was opened from a version message.

**The selected part**, under the file
- A label: "Slide 4 · Revenue by region", "APAC row", or "Whole file".
- **Comment** and **Ask Juniper** (with Juniper's avatar).
- The comment threads for that part.

**Comments**
- Threads with Reply and Resolve. Resolve shows a toast with Undo.
- **Mentioning a person** notifies them.
- **Mentioning a Silicon** gets it to answer from the file, or to make the change if it can edit ("On it." then "Done in version 3."). If it's asleep: "Wren picks this up when it wakes".
- Comment box placeholder: "Comment on slide 4. Type @ to involve someone".

**Ask Juniper about a part**
- Opens Juniper's conversation with the part quoted in the message box. The file stays open.
- **Questions** are answered from the file, including colleagues' notes on that part.
- **Change requests** become a new version where only that part changes. If a task is still running, the change waits until it finishes ("Noted. I'll change slide 4 once the deck is done.").
- If Juniper can only read the file, it says who can change it.

**Versions menu**
- Each version shows its number, note, author and time. Choosing one shows that version.
- A **"Mark what changed"** switch.

**Share**
- **"Who can open Q3 deck.pptx"**: each person or Silicon with their role:
  - Owner
  - Can edit
  - Can view
  - Can view until Fri
  - Remove
- Silicons are labelled **"Acts as itself"**.
- "Add someone".
- A switch: "Anyone at Lumen with the link can view".
- Copy link.

**More (⋯)**
- **Ask for a review ›**: choose a person. Someone without access gets view access. Their DM gets the file and a request. When they approve, the status line reads "✓ Approved by Maya" and their note lands on the part they commented on.
- **Send in a conversation ›**
- **Remind me ›**: In an hour, Tomorrow morning, or Monday morning.
- **Track in Commit**
- Download
- Open in Briefcase ↗

**A locked file** opens to: "Maya removed your access this morning" and "Ask Maya for access".

---

## 12. Working with a Silicon on a task (agent patterns)

These are base agent-chat patterns (from `reference/agent-chat-interaction-patterns.md`) adapted to DM. The left column says what the person does or sees; the right says what the interface does.

| Pattern | Behaviour in DM |
|---|---|
| Soft blocking | A question stops only the step that needs it; work continues. The task view shows that step as "Needs your answer". |
| Watching | Watch opens the file viewer, following the part being built. Watching is just looking at the file. |
| Taking over and handing back | **Edit it yourself** pauses the Silicon and opens the file in Briefcase. The thread gets a system line, and the strip and status lines read "Paused while you edit". **Hand back** makes the Silicon re-read the file first: "I re-read the deck first. Your edits stay. Carrying on from where I stopped." |
| Recovering when a source file changes | If a file it uses changes mid-task, the live line reads "Maya changed Q3 numbers.xlsx · re-reading it". The activity log records what changed and which parts it updated. |
| Steering | Steering is just a message. "Make it 8 slides" gets "Changing course: 8 slides instead of 9. The rest folds into the summary." "Stop", "pause" or "hold on" stop at a clean point and say which version the file is at. Questions get real answers: "How long will the rest take?" gets "About 11 minutes: 4 more slides, then the summary, which needs your answer." |
| Stop and Resume | Stopping happens at a clean point; nothing is left half-written. Resume continues from there. |
| Checking before handing over | The last steps are "Check every number against Q3 numbers.xlsx" and "Hand over for review". The version message lists what was checked. |
| Activity log | Records effects, not mechanics: "Built slide 5: Churn and retention", "Saved Q3 deck.pptx (v1) in Briefcase". |
| Removing access | Remove shows a toast with Undo. Work already done stays, and the Silicon names which parts used the removed file. |
| Routines | Scheduled work appears in the Silicon's panel with Pause and Resume, beside the pinned instruction that created it. |
| Handing a message to a Silicon | Any message can be turned into a task for your Silicon. The original message shows "Juniper starts this next", "Juniper is on this", "Juniper finished this", or "You stopped this". Nothing is sent back to the original sender on your behalf. |

---

## 13. Message actions and getting around

**Hover toolbar** (right-click or long-press opens the same menu)
- React
- Reply
- Reply in thread (groups only)
- Hand to Juniper
- Edit (your messages only)
- More

**More menu**
- Pin. In a Silicon conversation, pinned messages are standing notes the Silicon reads before each task.
- Remind me
- Forward (checks access when files are attached)
- Copy text
- Copy link
- Mark unread from here
- Edit
- Unsend

**Edit**
- Answers to a Silicon's question can't be edited; you reply instead.
- If the Silicon has already read the message, it says it has seen the edit.
- If the Silicon is asleep, the waiting message is quietly updated.

**Unsend** states the consequence before you confirm:
- "Wren is asleep and hasn't seen it. It never will."
- "Juniper has already read it. Unsending won't undo anything it did."
- "Juniper is already working on this. Unsending won't stop the task."

If it had been read, a "You unsent a message" line stays. Undo is available for 5 seconds.

**Search (⌘K)**
- Finds people, messages (including thread replies and conversations you look in on), and files.
- Jumps to the message and highlights it.
- The header search only covers the current conversation.

**Conversation menu**
- Pin to top
- Mark read or unread
- Mute (Silicon questions and @mentions still reach you)
- Look in on its conversations
- Notification settings
- Close conversation ("Find it again in search")
- Leave group (asks whether to take your Silicon out too)

**Scrolling**
- The thread stays at the newest message unless you scroll up yourself.
- Once you have, a pill shows "Back to latest" or "2 new messages".

**Dropping a file** onto the thread adds it to Briefcase and attaches it. If someone in the conversation can't open it, an access switch appears.

---

## 14. Groups, looking in, and who can reach whom

- **Threads** open in the right panel, with "Also send to the group".
- **@mention suggestions** say whether each Silicon takes requests from you, is asleep, or is only invited.
- **A Silicon in a group** still refuses requests from people its custodian hasn't allowed: "Kabir hasn't allowed me to take requests from you yet. I've let Kabir know."
- **Looking in** is read-only:
  - the message box is replaced by an eye icon, "Only Juniper replies here.", and one button, "Message Juniper about this"
  - the centre card gets the purple frame and a "Looking in" pill
  - no reactions, edits or forwarding; only Remind and Copy
- **Someone else's Silicon you can't message:** the message box is replaced by "Quill only takes messages from people Maya allows." and an "Ask Maya" button.

---

## 15. Stability and motion rules

These come from user testing of the prototype. Breaking them made it feel chaotic.

1. **Nothing moves under the pointer.**
   - Rows don't reorder while you're over the sidebar.
   - An answer settles where you gave it.
   - The next question never swaps into the spot you just clicked.
2. **One reaction to one action.** A handover item gets an in-place result, not a reply message.
3. **Only the urgent asks right away.** Things for later wait quietly. Things that can be decided safely are decided.
4. **No toasts or sounds for arriving questions.** Toasts only confirm your own actions, with Undo when it can be undone.
5. **Animate changes in size**: folds, the panel width, the Needs-you section. Never snap.
6. **Live text changes in one place at a pace a person can read.** The sidebar line, the work-block status and the live strip all update at the same moment.
7. **Respect `prefers-reduced-motion`.**

---

## 16. Copy deck (use as written)

**Questions**
- Needs your answer
- Recommended
- Type an answer
- Juniper goes with the recommended answer at {time} if you haven't replied.
- …on {Thursday at 16:00}…
- ✓ You answered "{option}"
- ✓ Juniper went with "{option}"
- · Wren gets it when it wakes
- ▸ {n} more questions from Juniper
- For Thursday
- Juniper is waiting for your answer / {n} questions from Juniper
- You hadn't replied, so I went with my recommendation: {what}.
- Switch to {alternative}

**Sidebar**
- Needs you
- {n} questions for you
- Waiting for your answer
- A question for Thursday
- Asleep · A question for Thursday
- Asleep since 09:40
- Asleep · 1 message waiting
- Paused while you edit
- Ask Maya to message it

**Work**
- Slide 5 of 9
- Writing the summary
- Checking the numbers
- Waiting on you
- Paused while you edit
- Stopped
- Done
- {n} updates · latest {time}

**Strip**
- Watch
- Stop
- Paused while you edit in Briefcase
- Hand back to Juniper

**Version messages**
- Open
- Put back v1
- v1 is back as v3
- Checked all 42 numbers against Q3 numbers.xlsx

**File viewer**
- Comment
- Ask Juniper
- Whole file
- Mark what changed
- Back to latest
- Put back
- Edit it yourself
- Approved by Maya
- Maya is reviewing

**Share**
- Who can open {file}
- Owner
- Can edit
- Can view
- Can view until Fri
- Acts as itself
- Add someone
- Anyone at Lumen with the link can view
- Copy link

**More**
- Ask for a review
- Send in a conversation
- Remind me
- Track in Commit
- Download
- Open in Briefcase

**Panel**
- Now
- Routines
- Files
- What it can open
- Runs on
- Who can message it
- Notifications
- Its conversations
- Manage in Accounts
- Activity
- Open in Commit
- Nothing needs you.

**Trust**
- {Silicon} sends messages as itself, never as you. It never handles passwords, payment details or ID numbers; it stops and hands those steps to you.

**Placeholders**
- Message {name}
- Edit your message
- Answer {name} in your own words
- Ask {name} about this
- Comment on {part}. Type @ to involve someone

Write in plain sentences. No exclamation marks. A Silicon's messages to people stay under 140 characters.

---

## 17. Data the interface needs [Confirm against the repo]

These are suggested shapes. Use the repo's real types and only add what's missing.

```ts
type Ask = {
  id: string; messageId: string; from: SiliconId;
  options: string[]; recommended?: string;
  consequences?: Record<string, string>;      // tooltip per option
  tier: 'default' | 'confirm';                 // 'confirm' never auto-applies (sharing, access)
  blocksWork: boolean;                         // true: ask now, orange
  dueAt?: string; dueLabel?: string;           // when the recommendation applies
  laterDay?: string;                           // e.g. 'Thursday': quiet, not counted
  joinsAskId?: string;                         // joined an open blocking ask (rendered inside it)
  batchId?: string;                            // item in a handover list
  answer?: { option?: string; text?: string; by: 'carbon' | 'default'; at: string; result?: string };
  switchTo?: { option: string; label: string } // offered after a default was applied
};
type Task = { id; title; from; to; status: 'todo'|'doing'|'blocked'|'paused'|'cancelled'|'done';
  progress: number; liveText?: string; shortStatus?: string; steps: Step[]; log: {at; text}[]; outputs: FileId[] };
type FileVersion = { v: number; by: ActorId; at: string; note: string; parts?: number[]; checks?: string[];
  taskId?: string; requestedBy?: ActorId; restoredFrom?: number };
type Comment = { id; fileId; part: number /* 0 = whole file */; by; at; text; replies: Reply[]; resolved?: boolean };
type Access = { actor: ActorId; role: 'owner'|'edit'|'view'; until?: string };
type SiliconPresence = { state: 'awake'|'working'|'waiting'|'asleep'; since?: string; runsOn: string };
```

**These must be enforced by the server or the Silicon, not the client:**
- Applying a default at `dueAt` (and posting the "You hadn't replied…" message).
- Joining a new blocking question to the open one ("one open request per Silicon per conversation").
- Holding non-blocking questions until handover.
- The 140-character limit and folding updates into bundles [Repo].
- Who can reach whom, and refusals that name the custodian [Repo].
- Looking in being read-only [Repo].
- Queueing messages and answers for an asleep Silicon until it wakes.
- Version records with `parts` and `checks`, which are needed for "Mark what changed" and the version message.

**The interface should compute itself:**
- the Needs-you groups and their order
- the tab-title count
- the reminder pill
- the Silicon's state line
- the work block's short status

---

## 18. Prototype-only: don't build these

- The simulated story: the 10:53 clock, timers, fake replies, Maya's automatic actions.
- The keyword-matching replies (for example, matching "post it" or "how long"). The real Silicon handles language.
- Hand-drawn slide, table and document previews. The real viewer renders actual file previews from Briefcase.
- The pixel-avatar generator, unless the repo doesn't have one yet.
- Inline base64 fonts. Use the repo's font setup. The prototype uses BDO Grotesk, with fallbacks Hanken Grotesk, Helvetica Neue and Arial; check the licence before shipping it.

---

## 19. Build plan

**Phase 0: Gap report (no code).**
- Read the DM codebase. Map sections 3–14 to existing components and data.
- List what's missing, what conflicts, and what needs the backend (section 17).
- Done when the report is posted for the team.

**Phase 1: Tokens, type, layout shell.**
- Add `tokens.css` values, or map them to the existing theme.
- Apply the five-size type scale.
- Build the sidebar, centre and panel regions, including the wide panel and both breakpoints.
- Done when: light and dark match screenshots 01 and 13; the phone layout matches 14 and 15; no type sizes are used outside the scale.

**Phase 2: Sidebar.**
- The Needs-you section (now and later), the Silicons roster and its state lines, Groups and People, collapsible sections, rows that hold still while hovered, the tab-title count.
- Done when the sidebar matches screenshots 01 and 15, and rows don't reorder while the pointer is over the sidebar.

**Phase 3: Thread layers.**
- Speech, objects, version messages, the work block, reactions with labels, system lines.
- Done when a task appears as one block, and its updates are folded inside it (screenshot 12).

**Phase 4: Questions.**
- Single questions, the default line, the confirm tier, answers settling in place, joined questions, the handover list, questions for later, the reminder pill, asleep queueing, the default-applied message with the switch link.
- Done when this works end to end:
  1. a blocking question shows in full;
  2. answering folds it smoothly, with nothing else moving (screenshot 07);
  3. a handover list settles row by row (screenshots 08 and 09);
  4. a Thursday question stays grey and isn't counted (screenshot 11).

**Phase 5: Message box and live strip.**
- The live strip (Watch, Stop, paused with Hand back), quote chips including file parts, placeholders, off-hours send.

**Phase 6: Right panel.**
- Silicon, person and group details; the task view; the Needs-you view (screenshot 10); what it can open; who can message it.

**Phase 7: File viewer.**
- The viewer, versions with "Mark what changed", share, more, comments, ask about a part, review.
- Done when it matches screenshots 03–06, and opening from a version message marks the changes.

**Phase 8: Polish.**
- Motion, reduced motion, keyboard and screen-reader labels (questions are `role="group"`, buttons have accessible names), and a final pass against every screenshot.

---

## 20. Open questions for the team

1. Is "one open request per Silicon per conversation" enforced by the DM server, or left to each Silicon to follow?
2. Who applies defaults at their deadline, and what happens if the Silicon is asleep when one falls due?
3. Should a person's direct request ("Could you look at the summary slide?") ever appear in Needs you, or stay as an unread message? The prototype keeps it unread.
4. Can a Silicon post a numbered list with answer buttons (handover) within the 140-character limit, or is that a structured message type?
5. Does the file viewer embed real previews from Briefcase, or is it a lighter DM-only preview?
