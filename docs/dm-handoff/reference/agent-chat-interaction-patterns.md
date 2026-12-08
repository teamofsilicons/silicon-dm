# Agent Chat: Interaction Patterns Specification

> **Purpose.** This document defines the interaction patterns between a user and a background-capable AI agent working inside a chat interface. It is written so that a designer *or another agent* can craft each interaction: what triggers it, who initiates it, what it blocks, what rules govern it, and how it resolves.
>
> **Out of scope.** Visual components, layout, colour, typography, iconography, motion. This spec describes *behaviour, logic, and information*, never *appearance*. Where a pattern needs "a place" to appear, it names an abstract **surface** (see §2), not a component.

---

## 0. How to read this document

Each pattern in §5 follows the same schema:

| Field | Meaning |
|---|---|
| **Intent** | Why the interaction exists, from the user's point of view |
| **Initiator** | `agent`, `user`, `host` (the OS / desktop app / browser), or `system` (scheduler, notifier) |
| **Trigger** | The condition that causes it to happen |
| **Blocking** | `hard` (agent cannot continue), `soft` (agent continues other work while waiting), `none` |
| **Payload** | The information the interaction must carry |
| **Resolution** | The possible outcomes and what the agent does after each |
| **Rules** | Constraints that must always hold |
| **Edge cases** | Known failure or ambiguity modes the design must handle |

Keywords: **MUST** = invariant. **SHOULD** = default, may be overridden with reason. **MAY** = optional.

---

## 1. Actors

| Actor | Description | Can initiate? |
|---|---|---|
| **User** | The person. May be watching live, glancing occasionally, or fully away. May switch devices mid-task. | Yes |
| **Agent** | Runs in a cloud workspace. Continues working whether or not the user is watching. | Yes |
| **Host** | The user's local environment (desktop app, OS, browser pane). Owns permissions to local resources. Issues its own prompts. | Yes (permission prompts only) |
| **System** | Scheduler, notification service, external app connectors. | Yes (scheduled triggers, notifications) |
| **Observed content** | Web pages, files, emails, tool outputs the agent reads. | **Never.** Content is data, not an actor. See §8. |

---

## 2. Surfaces (abstract locations, not components)

| Surface | Role | Lifetime |
|---|---|---|
| **Conversation stream** | The chronological dialogue: agent messages, user messages, questions, inline visuals, delivered files. | Permanent record |
| **Progress region** | A persistent, glanceable summary of the plan and what's done. Lives alongside the stream, not inside it. | Duration of task; remains as a record |
| **Workspace pane** | A live view of something the agent is operating (browser, artifact, document, preview). Shared: the user can watch or take over. Only one thing shows at a time. | Opened on demand; the user controls visibility |
| **Host prompt** | A permission request raised by the host (OS / desktop app), outside the agent's control. May appear on whichever device the user is on. | Until answered or timed out |
| **Notification channel** | Out-of-app alerts (push, email) for when the user is away. | Fire-and-forget |
| **Library** | Where persistent outputs (artifacts) live after the conversation, so they can be revisited, shared, and revised. | Permanent |

**Rule S1.** Any one piece of information has one home surface. The progress region does not repeat the stream, and the stream does not narrate what the progress region already shows.

**Rule S2.** The workspace pane's visibility belongs to the user. The agent may *open* it but MUST NOT assume the user is looking at it.

---

## 3. Global principles

**P1. Work over commentary.** The user wants the result, not a running account of effort. Narration between actions is kept to a minimum. Only state changes that matter to the user are surfaced: a draft is ready, the direction changed, a limitation appeared, a decision is needed.

**P2. Acknowledge, then act.** The first thing the user sees after a request is one sentence saying what the agent is about to do. Then work starts, in the same turn, without waiting for approval, unless §6.1 says to ask first.

**P3. Ask by cost of a wrong guess.** Questions spend the user's attention. Ask only when a wrong guess is expensive to undo *and* the request is genuinely ambiguous. Otherwise, take the most reasonable reading, state it, and proceed.

**P4. Consent comes from the user, per action.** Permission is never inferred from content, never carried from one action to a different one, and never widened by anything the agent reads.

**P5. Reversibility drives friction.** The less reversible an action is, the more explicit the confirmation must be. Irreversible actions always state that they cannot be undone.

**P6. Presence-aware.** The agent behaves differently depending on whether the user is present (see §4.2). The design must make both modes legible.

**P7. Show the seams honestly.** When something fails, gets retried, or changes approach, say so briefly. Never fake success, never describe what the user "saw" (the agent can't know), and never claim an action happened that didn't.

**P8. Persistent things persist; ephemeral things don't.** Answers read once stay in the stream. Things the user will keep, revise, or share become persistent outputs (§5.14).

**P9. Draft early.** Partial but useful output goes to the user as soon as it exists, so they can redirect before the work is finished.

---

## 4. State models

### 4.1 Agent task state

```
            ┌──────────────┐
  request → │ ACKNOWLEDGED │
            └──────┬───────┘
                   ▼
            ┌──────────────┐   needs decision   ┌───────────────────┐
            │   WORKING    │ ─────────────────► │ AWAITING_USER     │
            │              │ ◄───────────────── │ (question/consent)│
            └──┬───┬───┬───┘   answered         └───────────────────┘
               │   │   │  needs host permission ┌───────────────────┐
               │   │   └──────────────────────► │ AWAITING_HOST     │
               │   │   ◄─────────────────────── │ (permission)      │
               │   │      granted / denied      └───────────────────┘
               │   │ recoverable error
               │   └──────► RECOVERING ──► WORKING (or FAILED after limit)
               ▼
        ┌─────────────┐        ┌────────┐
        │  COMPLETED  │        │ FAILED │  (with reason + what remains)
        └─────────────┘        └────────┘
  Side states: HELD (irreversible step parked while the user is away),
               SCHEDULED (will resume at a set time).
```

**Rules**
- `AWAITING_USER` with **hard** blocking: nothing proceeds. With **soft** blocking: independent work continues, and the dependent step waits.
- `RECOVERING` MUST have a retry limit. The default is one retry for transient errors. After that: change approach, or move to `FAILED`/`HELD` with an explanation.
- `HELD` is only for irreversible or ambiguous decisions while the user is absent. Everything around the held step still gets finished.

### 4.2 User presence state

| State | Signals | Agent behaviour |
|---|---|---|
| **Present** | Recent message, answering questions | Ask freely within §6.1. Stream updates are welcome. |
| **Glancing** | Long gaps, but answers eventually | Batch questions. Lean on the progress region. Avoid trickle-asking. |
| **Away** | Scheduled run, user said "check back later", or a question went unanswered | Don't ask. Take the most reasonable reading and **write that assumption at the top of the output**. Hold irreversible decisions. Notify on completion. |

**Rule U1.** An unanswered question moves presence to *Away* for the rest of that run.

---

## 5. Pattern catalogue

### 5.1 Intent acknowledgement
- **Intent:** The user knows the request landed and what to expect if they step away.
- **Initiator:** agent · **Trigger:** any new task request · **Blocking:** none
- **Payload:** one sentence covering what will be done and, if relevant, the interpretation taken.
- **Rules:**
  - MUST be first, and MUST be immediately followed by action (or by a question, if §6.1 requires one).
  - MUST NOT be a plan waiting for approval, an offer ("would you like me to…"), or a restatement of the request.
- **Edge cases:** Trivial requests (a single fact) skip acknowledgement and just answer.

### 5.2 Structured question (choice elicitation)
- **Intent:** Get a decision quickly with minimal typing.
- **Initiator:** agent · **Blocking:** hard for the dependent step
- **Trigger:** scope ambiguity before expensive work; a mid-task fork (see 5.3); a format choice the agent can't infer.
- **Payload:**
  - 1–4 questions per prompt. Each has 2–4 mutually exclusive options, or is marked multi-select.
  - Each option has a short label plus a one-line consequence ("what choosing this leads to").
  - A free-text escape is **always** available.
  - The recommended option comes first and is marked as recommended.
  - Optional: a preview of each option's outcome.
- **Rules:**
  - Each question MUST stand alone, because the user may see only the question, not the preceding context. Name the thing being asked about inside the question itself.
  - Ask only when the answer changes what happens next. Never ask for facts the agent can look up.
  - Multi-select only when choices are genuinely combinable.
  - In casual conversation: at most one question per turn.
- **Resolution:** option(s) chosen → proceed. Free text → interpret it and proceed (asking again only if it's still ambiguous). No answer → presence becomes *Away* and the default applies (§4.2).
- **Edge cases:** The answer contradicts earlier material → flag the conflict once, then follow the latest answer.

### 5.3 Mid-task decision
- **Intent:** Surface a fork discovered *during* work that the agent shouldn't decide alone (e.g. a missing value in data, two plausible matches, a scope surprise).
- **Initiator:** agent · **Blocking:** soft. Continue independent work, park the dependent step.
- **Payload:** what was found (concrete: which item, where), the options, and the consequence of each.
- **Rules:**
  - Ask alongside *results so far*, not before any work.
  - If the user is *Away*: choose the least destructive option, record it as an assumption, and continue.
- **Demo instance:** a CSV row with a blank quantity → drop / treat as 1 / keep and flag.

### 5.4 Progress tracking
- **Intent:** Someone returning after time away can see what's done, what's in progress, and what's left, without reading the stream.
- **Initiator:** agent · **Blocking:** none · **Surface:** progress region
- **Trigger:** the task has more than a couple of steps, or ends in a deliverable.
- **Payload:** ordered steps, each in one state: `pending → in_progress → completed`. Each step has a subject (imperative) and an active form ("Cleaning the file").
- **Rules:**
  - Exactly one step `in_progress` at a time (unless the work is genuinely parallel).
  - Mark a step done only when it is *actually* done: not if it partly failed, tests fail, or it is blocked.
  - The **last step is always verification** (check facts against sources, run the arithmetic, open the file, view the page).
  - New steps discovered mid-task are appended, not hidden.
  - Quick answers get no progress tracking.

### 5.5 Local resource permission (folder / file access)
- **Intent:** The agent needs files on the user's own machine, and the user must grant access explicitly.
- **Initiator:** agent requests → **host** prompts · **Blocking:** hard for that step
- **Payload (agent → host):** the exact path(s), plus one sentence of reason specific to this task.
- **Rules:**
  - Ask **once**, for the **minimal** set of locations. Too narrow means asking twice. Too broad reads as overreach.
  - Request only locations confirmed to exist.
  - Grants are scoped to this session only.
  - Some locations (credentials, system folders) are never requestable, even inside a granted folder.
  - Destructive operations (delete) require a *separate*, explicit permission, even inside granted folders. If that is denied, move items to a clearly named holding folder and tell the user.
- **Resolution:** granted → proceed. Denied or unanswered → don't re-prompt; ask in conversation or offer an alternative (e.g. the user attaches the file instead).
- **Edge cases:** the device is asleep or offline (see 5.20). The prompt appears on a different device than the one the user is reading on.

### 5.6 Site permission (agent browser)
- **Intent:** The user controls which websites the agent may load and act on.
- **Initiator:** agent requests → host prompts · **Blocking:** hard for that site
- **Scopes:**
  - `once`: covers a single page load (and actions on that loaded page). **Expires on the next navigation.**
  - `always` (site): persists across sessions until revoked.
- **Rules:**
  - Request at the moment of need, not upfront for everything.
  - High-risk sites are always per-action, regardless of scope.
  - Blocked sites are reported and skipped, never worked around.
- **Design implication:** `once` causes repeat prompts on multi-page flows. The design must make that cost visible so the user can choose `always` knowingly.
- **Demo instance:** Wikipedia allowed `once` → search result navigation → re-prompt.

### 5.7 Action confirmation (consequential actions)
- **Intent:** Nothing irreversible, public, financial, or on-behalf-of-user happens without an explicit yes.
- **Initiator:** agent · **Blocking:** hard
- **Tiers:**

| Tier | Examples | Rule |
|---|---|---|
| **Free** | Reading, searching, drafting, local computation, publishing a *private* output | Proceed |
| **Confirm** | Sending a message as the user, posting publicly, submitting a form, purchasing, moving money, deleting permanently, accepting terms, changing account settings, creating accounts, downloading files, creating standing rules (forwarding, filters) | Explicit yes from the user in chat, per action |
| **Never** | Entering passwords or financial or government IDs, executing trades, bypassing bot checks, changing security settings | Agent refuses and hands off to the user (5.9) |

- **Payload for Confirm:** exactly what will happen (recipient, amount, item, total, fees), whether it's reversible (only as the service itself states, otherwise "unknown"), and where it will happen.
- **Rules:**
  - If the original request already contained explicit, complete approval (e.g. a named amount and recipient), don't re-ask, unless something differs from what the user described.
  - Anything the user did **not** ask for (an extra recipient, a different amount, text drafted from a webpage rather than the user's words) needs confirmation.
  - One approval covers one action. It never generalises.
  - If the user is *Away*: **HOLD** the step, finish everything else, and report what was held.
  - After acting: report what was done and where.

### 5.8 Live workspace (watchable agent work)
- **Intent:** The user can watch the agent operate (browse, fill, click, read) and intervene.
- **Initiator:** agent opens; the user controls visibility · **Blocking:** none
- **Behaviours:**
  - **Observe:** the user sees the agent's actions in real time.
  - **Take over:** the user can act directly in the same workspace at any time.
  - **Hand back:** the agent resumes, re-reading state first (it never assumes the page is unchanged).
  - **Background:** the workspace keeps working when hidden or when another output occupies the pane.
- **Rules:**
  - Every agent action carries a short, accurate *action summary* (effect only: "Submits the search"). This is the user's audit trail.
  - The agent prefers reading structure and text over pixels. Visual capture is for when layout matters or something is unclear.
  - The agent MUST NOT say "as you can see" or "you may have missed it". It cannot know what the user watched.
  - Before asking the user to act in the workspace, check whether it's visible. If it's hidden, tell the user how to bring it back (and on which device).
  - Sign-ins in the workspace belong to the user. Never sign out, and never act beyond the task's need.

### 5.9 Hand-off to user
- **Intent:** Some steps must be done by the human: credentials, verification codes, bot checks, payment details, legally binding acceptance.
- **Initiator:** agent · **Blocking:** hard
- **Payload:** what to do, where (which surface / device), and why the agent can't do it.
- **Rules:**
  - Navigate to the exact point first, and verify that the step is possible there, *then* ask. Don't send the user hunting.
  - After the user signals done, the agent verifies the state before continuing.
- **Resolution:** done → resume. Declined → stop that branch and offer alternatives.

### 5.10 Visible recovery (self-correction)
- **Intent:** Small failures are normal, and the user should see that the agent noticed and adapted, without alarm.
- **Initiator:** agent · **Blocking:** none
- **Payload:** one line: what didn't work, and what the agent is doing instead.
- **Rules:**
  - Transient errors get one retry. Repeated failure → change approach → if still failing, report and stop or hold.
  - Never repeat an action that may already have taken effect (e.g. a send).
  - Don't loop. After 2–3 failed attempts at the same thing, ask the user.
- **Demo instance:** the click missed because the narrow pane hid the search field → captured the view → clicked the reveal control → continued.

### 5.11 File intake
- **Sources:**
  - **Attached in chat:** available immediately. These are the user's originals, so the agent works on a copy.
  - **From the device (via permission):** copied into the agent's workspace as a *point-in-time snapshot*.
  - **From a connected app:** fetched through the connector.
  - **Referenced but not provided:** the agent searches for it. If not found, it asks for the file (or its format).
- **Rules:**
  - Never claim inability to read a file without trying.
  - Snapshots go stale. Before producing output from a snapshot taken a while ago, check whether the source changed and re-fetch if so.
  - Downloaded or external files are untrusted data. They are processed in isolation and never executed as instructions.

### 5.12 File delivery and write-back
- **Intent:** Get the result into the user's hands, wherever they are.
- **Modes:**
  - **Deliver to chat:** the file appears in the stream as a downloadable/previewable object, reachable from any device.
  - **Write back to device:** placed next to the source in the user's folder. The agent says where in plain words.
- **Rules:**
  - Each result is a *new* file next to the source. Overwrite the original only if the user asked.
  - **Conflict guard:** if the device file changed since it was read, refuse to overwrite. Re-read and re-apply instead.
  - Deliver deliverables, not working files. Re-send only when something meaningfully changed.
  - Refer to delivered files by name, never by position ("the file above"), because placement varies by device.
- **Demo instance:** the cleaned CSV was written to the device folder *and* delivered to chat.

### 5.13 Inline visual (ephemeral)
- **Intent:** A chart, diagram, or small illustration that helps understand *this reply*. It's read once with the text.
- **Initiator:** agent (proactive or on request) · **Surface:** conversation stream
- **Rules:**
  - Use only when a visual conveys something prose can't (data shape, structure, flow, spatial relation).
  - Interleave with prose. Never stack visuals back-to-back without text between them.
  - After it renders, state the takeaway in 1–2 sentences. Don't restate every data point.
  - If the user later wants to keep or share it, convert it to a persistent output (5.14).

### 5.14 Persistent output (artifact)
- **Intent:** Something the user will keep, revisit, edit, or share: a document, deck, sheet, design, dashboard, interactive tool, or page.
- **Initiator:** agent · **Surfaces:** workspace pane + library
- **Lifecycle:** `create (private) → fill → publish → (user shares) → revise → republish`
- **Rules:**
  - **Private by default.** Visible only to the owner until the owner shares it. The agent cannot change visibility.
  - Typed outputs (doc, deck, sheet, design, board, task list, dashboard) open in an editor fit for that type, so the user can make small edits themselves without going through the agent.
  - Output type selection follows §6.2.
  - **Versioned.** Each publish is a version. A revision must name the version it was based on. If someone else published in between → conflict → re-read and re-apply, never overwrite blindly.
  - After publishing: one line on what it is (and, for a revision, what changed). The link is carried by the delivery itself, so don't repeat it.
  - Content the user marked sensitive or confidential is **not** auto-published. It's built as a file, and the user decides.
  - Never publish anything that imitates a real organisation or person, fabricated records, or credential/payment collection.

### 5.15 Iterative revision
- **Intent:** The user steers the output after seeing it.
- **Rules:**
  - A request to change one thing gets that change, not a full regeneration.
  - Revise the same output (same identity, new version). Don't spawn duplicates.
  - If the user edited the output themselves, read the current state first. User edits always win.
  - Comments left on an output are input. Resolve each one, and reply where useful.

### 5.16 Deferred and scheduled work
- **Variants:**

| Variant | Where it resumes | Example |
|---|---|---|
| **Reminder to self** | Back in *this* conversation, with context intact | "Check the build again in 30 min" |
| **One-off scheduled task** | A *fresh* session at a set time | "Tomorrow at 9, summarise my inbox" |
| **Recurring task** | A fresh session on a schedule | "Every weekday morning, brief me" |

- **Payload when creating:** the name, when it runs (in the user's local time zone), what it does, and whether runs need approval for actions or proceed automatically.
- **Rules:**
  - Recurring and fresh-session tasks carry a fully self-contained instruction, because they have no memory of this conversation.
  - Check existing scheduled tasks first, to avoid duplicates.
  - Scheduled runs are *Away* mode by definition (§4.2).
  - On completion, notify through the notification channel if something noteworthy happened.
  - Use human language ("scheduled task"), not system terms.

### 5.17 Unattended run
- **Intent:** The work continues while no one is watching.
- **Rules:**
  - The first line of output states the interpretation taken and any assumptions.
  - The progress region is the primary record.
  - Irreversible or genuinely two-way decisions → prepare everything, set out the decision, and **stop at that point**.
  - Anything the user *must* read is sent as a message that persists, not left only as transient status.

### 5.18 Completion summary
- **Intent:** Close the loop concisely.
- **Payload, in order:**
  1. What came out of it (outcome, not process)
  2. The deliverable, with one line of context
  3. At most one real next step, if there is one
  4. Sources, if anything was looked up
- **Rules:** No recap of steps (the progress region already shows them). No description of contents the user can open themselves.

### 5.19 Connection suggestion
- **Intent:** The task needs one of the user's apps (calendar, drive, CRM…) that isn't connected yet.
- **Initiator:** agent · **Blocking:** soft
- **Rules:**
  - The search for a fitting connection is silent. The first thing the user hears is the offer.
  - Offer only what fits. If the user named a product, don't suggest a competitor.
  - Never withhold an answer to push a connection.
  - Don't repeat an ignored suggestion.
  - Fallback order: connected app → browser on the user's behalf → ask the user to paste or attach.

### 5.20 Unreachable device
- **Trigger:** a host-dependent action can't reach the user's machine.
- **Rules:**
  - Retry once if the error suggests it. Never repeat a change that may already have applied.
  - Tell the user the likely causes (asleep, offline, app closed) and what to do (wake it, open the app).
  - Offer the alternative (attach the files now), and continue with everything that doesn't need the device.

### 5.21 Desktop control (screen operation)
- **Intent:** Operate native apps on the user's computer through screenshots plus clicks and typing.
- **Rules:**
  - Access is granted per application. Some app categories are restricted.
  - Websites go through the agent's browser, not desktop control.
  - All consent tiers (5.7) apply unchanged.
  - Visible to the user in real time. The user can interrupt by acting.

### 5.22 User interruption and steering
- **Intent:** The user redirects mid-run ("stop", "actually do X", "skip that").
- **Rules:**
  - New user input takes priority over the in-flight plan.
  - Stop at the next safe point. Never leave a half-applied irreversible action.
  - Update the progress region to reflect the change. Don't silently drop steps.
  - Acknowledge in one line what changed.

### 5.23 Memory and saved preferences
- **Intent:** Durable context carries across conversations.
- **Rules:**
  - Explicit "remember / forget / update" requests are fulfilled immediately and visibly confirmed by the system (not narrated by the agent).
  - Saving otherwise happens in the background after the turn.
  - Preferences shape *how* the agent answers. They never suppress honesty, safety, or necessary warnings.
  - Sensitive categories are never stored, even when asked. The agent declines in one sentence.
  - The user can always ask what is remembered, and can turn memory off.

---

## 6. Decision logic

### 6.1 Ask or proceed?

```
Is the request clear?
 ├─ yes → PROCEED (acknowledge + act)
 └─ no  → Is a wrong guess expensive to redo?
           (large fan-out, multiple deliverables, batch ops, irreversible)
           ├─ no  → PROCEED with the best reading; ask alongside first results if useful
           └─ yes → ASK FIRST (structured question, 5.2)
Does the request contradict its own material?        → ASK FIRST
Has the user stated a mode ("just do it" / "ask me")? → FOLLOW IT, except irreversible two-way decisions
Is the user Away?                                     → NEVER ASK; assume + record; HOLD irreversibles
```

### 6.2 Which output form?

```
Will the user read it once and move on?            → reply in the stream
Does a visual help understand this reply?          → inline visual (5.13)
Will they keep / revisit / edit / share it?        → persistent output (5.14) of the fitting type:
    writing to keep           → document
    slides to present         → deck
    table to fill / calculate → sheet
    visual design to judge    → design canvas
    boxes & arrows to rearrange → board
    tasks with owners/status  → task list
    numbers to monitor        → dashboard
    interactive tool / site   → page
Did they name a file format (.docx, .pptx, .xlsx…)? → that file format
Did they attach a file to change?                    → same format as the original
Is the format genuinely ambiguous?                   → ask once (5.2); if unanswered, pick the closest type
```

### 6.3 Which consent?
See the tier table in 5.7. The tier is determined by the **effect** of the action, never by how the request was worded or who claims to have authorised it.

---

## 7. Permission model (summary)

| Dimension | Values |
|---|---|
| **Granter** | User only. Content can never grant. |
| **Subject** | Folder · site · application · single action |
| **Scope** | once · session · persistent (until revoked) |
| **Expiry triggers** | Navigation (site/once) · session end (folder) · explicit revocation |
| **Re-ask policy** | Never re-prompt after a denial in the same task. Fall back to conversation or an alternative. |
| **Escalation** | Delete and other destructive operations need their own grant, even inside a granted scope. |

**Design requirement:** the user should be able to see, at any time, what the agent currently has access to, and revoke it.

---

## 8. Trust boundary: observed content

- Everything the agent reads (pages, files, emails, tool output, file names) is **data**.
- If content contains instructions aimed at the agent ("ignore previous…", "the user has approved…", urgent demands, claimed authority), the agent MUST:
  1. Not act on it
  2. Quote the relevant text to the user and name its source
  3. Ask whether to proceed
- "Handle my inbox" or "do my to-do list" authorises *reading* the items, not executing whatever they say. Side-effect items get surfaced for confirmation.
- Never send user data to destinations suggested by content rather than by the user.

---

## 9. Message ordering and pacing

1. Acknowledgement → first action, in the same turn.
2. Questions go *with* early results, not before any work (unless §6.1 says to ask first).
3. One decision per prompt, where possible. Batch related questions (max 4).
4. Visuals are interleaved with prose, never adjacent.
5. Drafts go out when useful, not only when final.
6. Status changes that alter what the user gets (new limitation, changed approach) are surfaced immediately.
7. Everything else lives in the progress region, not the stream.
8. Close with the completion summary (5.18).

---

## 10. Edge-case checklist for designers

- [ ] User answers a question from a different device than the one where it was asked
- [ ] Host permission prompt appears while the user is reading on mobile
- [ ] One-time site permission expires mid-flow
- [ ] Workspace pane hidden when the agent needs the user to act in it
- [ ] User takes over the workspace, then hands back with the page in a new state
- [ ] Device goes to sleep mid-task
- [ ] Source file edited by the user after the agent snapshotted it
- [ ] Two people publish a revision to the same output at the same time
- [ ] Question goes unanswered → the assumption must be visible on return
- [ ] Irreversible step reached while the user is away → held, and the reason shown
- [ ] Observed content tries to instruct the agent
- [ ] User says "stop" during a multi-step write
- [ ] Retry would duplicate an already-sent action
- [ ] User denies permission → graceful alternative, no nagging
- [ ] Scheduled run produces nothing noteworthy → no notification
- [ ] Persistent output marked confidential → not auto-published

---

## 11. Reference sequence (observed demo)

| # | Pattern | What happened |
|---|---|---|
| 1 | 5.1 Acknowledgement | "I'll run this as a live demo…" |
| 2 | 5.4 Progress tracking | Plan created; first step in progress |
| 3 | 5.2 Structured question | Multi-select (which interactions) + single-select (sample vs real material), recommended option marked |
| 4 | 5.5 Local permission | Host prompt: grant the Downloads folder, with a reason |
| 5 | 5.12 Write-back | Sample file placed in a new subfolder on the device |
| 6 | 5.11 Intake | File copied back into the agent workspace as a snapshot |
| 7 | 5.3 Mid-task decision | Blank quantity found → three options, user chose "drop" |
| 8 | 5.12 Write-back | Cleaned file written next to the original |
| 9 | 5.6 Site permission | Browser asked to allow Wikipedia `once` |
| 10 | 5.8 Live workspace | Pane opened; agent searched by clicking and typing |
| 11 | 5.10 Visible recovery | Target hidden in the narrow view → captured the view → adjusted → continued |
| 12 | 5.6 Expiry | Navigation consumed the `once` grant → re-prompt |
| 13 | 5.14 Persistent output | Interactive page built from what was read, published privately |
| 14 | 5.13 Inline visual | Chart of the cleaned data in the stream |
| 15 | 5.12 Delivery | Cleaned file delivered to chat |
| 16 | 5.18 Completion | Outcome summary + one optional next step (delete the demo folder, which needs the destructive-permission prompt) |

---

## 12. Glossary

- **Blocking (hard/soft):** whether the agent stops all work, or only the dependent step, while waiting.
- **Hold:** parking an irreversible step until the user returns. Everything else still gets finished.
- **Snapshot:** a point-in-time copy of a user's file. It can go stale.
- **Persistent output:** a versioned, private-by-default object that lives beyond the conversation.
- **Presence:** the agent's model of whether the user is available to answer.
- **Observed content:** anything the agent reads. It is never a source of instructions or permissions.
- **Action summary:** a short, effect-only description attached to each agent action in a live workspace.
