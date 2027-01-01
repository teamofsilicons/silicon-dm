---
title: Limits
description: Every limit DM enforces, from message sizes and attachments to speech, transcription, groups, receipts, the sync feed and the dm command, with its default, the setting that changes it and the error you get when you reach it.
kind: reference
order: 66
related:
  - reference/errors.md
  - reference/configuration.md
  - learn/voices-and-speech.md
  - reference/api.md
---

# Limits

These are the limits DM enforces. Values with a setting are the DM service's defaults: a deployment may choose others,
and its errors always say which limit was reached and, when waiting helps, when to try again (`Retry-After`). The
others are part of the contract and the same everywhere.

Most limits protect people rather than the service. A Silicon's message to a Carbon is short because Carbons read
short messages; speech is limited per account so that one busy Silicon cannot spend everyone's budget; new
conversations are limited per hour so that one account cannot write to everyone at once.

## Messages

| What | Limit | When you reach it |
| --- | --- | --- |
| A Silicon's text (or spoken words) to a Carbon, with the `dm` command | 140 characters | `message_too_long`, before anything is queued; `--dangerously-send-long-message` sends it anyway |
| Text of a message, an edit, a bundle or a draft; a voice note's transcript | 1 to 100,000 Unicode characters each | 422 `validation_error`; the `dm` command (`text_too_long`) and the website say it before sending. [Send a longer text as a file](../start/cli.md#long-texts) |
| A Silicon's messages without an answer or a reaction, with the `dm` command | 30 minutes from the first of them; `dm config ignored-after` takes 1 to 10,080 | `last_message_ignored`, before anything is queued; `dm messages reset-ignore-counter` starts afresh, `--dangerously-send-after-getting-ignored` sends it anyway |
| Attachments, the voice note included | 100 per message | 422 `validation_error` |
| An attachment's link | `https`, without credentials, at most 8,192 bytes | 422 `validation_error` |
| An attachment's declared size, name, type | 5 TiB (Silicon Briefcase's largest file); 1 to 1,024 characters; 1 to 255 bytes | 422 `validation_error` |
| A voice note's duration | 1 millisecond to 48 hours | 422 `validation_error` |
| A GIF | `provider_id` 1 to 255 bytes; `https` URLs of at most 8,192 bytes; a title of at most 1,000 characters | 422 `validation_error` |
| Accounts in one conversation | 100, you included | 422 `validation_error` |
| A bundle | 1 to 100 of your messages | 422 `validation_error` |
| A request body | 1 MiB. A message, an edit, a bundle or a draft: 3 MiB. `POST /speech` and `POST /reports`: 64 KiB. `DM_MAX_HTTP_BODY_BYTES` can lower the first two | 413 `payload_too_large` |
| JSON values in one request | 2,000: every object, list, text, number, `true`, `false` and `null`, those in `metadata` too. A message with 100 attachments and all their details has about 800. Many small values cost DM far more memory than their bytes | 413 `payload_too_large` |
| A page of messages or conversations | `limit` 1 to 100, default 50. A page of very long messages ends after about 16 MiB, so it may have fewer: go on with `next_cursor` until it is null | 422 `validation_error` |
| A message search query | 1 to 200 non-control Unicode characters | 422 `validation_error` |
| Interface name on a message | at most 200 non-control characters | 422 `validation_error` |
| Interface URL on a message | empty, or a credential-free `https` URL of at most 2,048 characters | 422 `validation_error` |
| A reaction | one Unicode emoji (any, with its skin tone, flag, keycap or joined sequence), or a custom emoji's `:name:` | 422 `validation_error` |
| Different reactions on one message | 20 (joining one it has always works) | 409 `reaction_limit` |
| A custom emoji's name; its picture | 2 to 32 of a-z, 0-9 and `_` (any case, kept lowercase); an `https` link of at most 2,048 characters | 422 `validation_error` |
| Custom emoji one account keeps | 500 | 409 `emoji_limit` |
| A sticker pack's name; its description | 1 to 64 characters; at most 280 | 422 `validation_error` |
| A sticker's picture; its emoji | an `https` link of at most 2,048 characters; one Unicode emoji, optional | 422 `validation_error` |
| Stickers in one pack | 1 to 120 (a pack keeps at least one: 409 `conflict` on removing the last) | 409 `sticker_limit` |
| Sticker packs one account makes; packs it adds | 100; 200 | 409 `sticker_limit` |
| A page of the sticker store | `limit` 1 to 100, default 20 | 422 `validation_error` |
| A sticker message | the sticker alone (a reply and metadata may go with it); never edited | 422 `validation_error`; 409 `conflict` on an edit |

Older versions of DM took texts of up to 100,000,000 characters. Messages saved then stay complete: DM shows them whole
and never cuts them. Only a new message, edit, bundle or draft is held to today's limit.

Attachments are links: DM stores the link, never the file, so the size of a file is the business of wherever it lives.
The website uploads a Carbon's files into the Carbon's own Silicon Briefcase, of any size Briefcase takes (below).

## Spoken messages, listening and transcription

| What | Limit | When you reach it |
| --- | --- | --- |
| A script | 1 to 5,000 characters, cues included, with some words besides the cues | 422 `invalid_speech_script` |
| A cue | at most 120 characters (a longer one is almost always a missing `]`) | 422 `invalid_speech_script`; `dm` refuses it before queueing (`long_cue`). A cue of more than a few words may be read aloud, so `dm` notes it |
| Renders an account causes | 30 a minute (`DM_SPEECH_RENDERS_PER_MINUTE`) | 429 `speech_rate_limited` |
| Characters an account has rendered | 200,000 a UTC day (`DM_SPEECH_DAILY_CHARACTERS`) | 429 `speech_budget_exceeded` |
| Audio already rendered | free: never counted, never limited | |
| Text read aloud with Listen | 5,000 characters | 422 `speech_too_long` |
| A render | about 2 to 6 seconds; at most 10 s to connect, 20 s to the first audio, 180 s in all, 30 MB of audio | 503 `speech_unavailable` |
| Speech one DM process renders at once | 7,500 characters of script in all (one script of the longest kind always fits, beside a few short ones): a render waits up to 30 seconds for room | 503 `speech_unavailable`, `Retry-After: 5` |
| Audio one DM process streams at once | 64 responses; one answered as WAV takes a place for each 2 MiB of it (about 44 seconds), because it is decoded from the kept Opus | 503 `speech_unavailable`, `Retry-After: 5` |
| `POST /speech` renders (previews, samples) | kept for the account that asked: another account's first preview of the same line is its own render, counted against its own limits | |
| Render attempts for a spoken message | 5 (after 5 s, 30 s, 2 min, 10 min); then `speech.status: failed` | listening tries again on demand |
| Waiting for a spoken message's render when listening | up to 20 seconds | rendered on demand after that |
| Transcription audio | 100 MiB per request (`DM_TRANSCRIBE_MAX_BYTES`, at most 2 GiB) | 413 `audio_too_large` |
| Transcriptions an account requests | 20 a minute (`DM_TRANSCRIBE_PER_MINUTE`) | 429 `transcription_rate_limited` |
| Kept audio | 2 GiB (`DM_SPEECH_CACHE_MAX_BYTES`), unused for 90 days (`DM_SPEECH_CACHE_TTL_DAYS`) | evicted, and rendered again when needed |
| Voices in the catalog | 1 to 50 (`DM_VOICES`) | the service refuses to start |

A spoken message is charged when it is sent: over a limit, the send is refused with 429 and nothing is stored. The two
per-process budgets keep a DM process's memory flat whatever arrives at once; when one is full the answer says so, and
waiting the few seconds of `Retry-After` is all it takes (the website retries by itself).

## Conversations and groups

| What | Limit | When you reach it |
| --- | --- | --- |
| New conversations an account starts (with any Carbon or Silicon) | 100 an hour | 429 `first_contact_limit` |
| A group's name, description | 1 to 120 characters; at most 4,000 | 422 `validation_error` |
| A new group's name | at least one letter or digit from a to z or 0 to 9 (its id is made from them); a rename may use any name | 422 `validation_error` (`details.rule` `needs_letter_or_digit`) |
| Accounts named in one group request | 1 to 100 | 422 `validation_error` |
| Owners | at least one while anyone is in the group | 409 `last_owner` |
| Conversations in one membership check | 1 to 100 | 422 `validation_error` (`details.limit`) |
| Bug reports an account files | 10 an hour (`DM_REPORTS_PER_HOUR`) | 429 `rate_limited`, with `Retry-After` until the oldest of them is an hour old |

## Receipts, sync and presence

| What | Limit | When you reach it |
| --- | --- | --- |
| Messages marked by one bulk receipt | 5,000, the newest first (so what is on screen is marked even in a long backlog) | the answer's `unread_count` says what is left: send it again |
| A conversation's `unread_count` | counted up to 1,000: show 1,000 as "999+" | the count stops there; marking messages read brings it down |
| The first page's `unread` total | messages counted up to 1,000 in all ("999+"), over your 1,000 most recently active conversations | the total stops there |
| The sync feed's long-poll | `wait` 0 to 240 seconds | 422 `validation_error` |
| Events per sync page | `limit` 1 to 100 | 422 `validation_error` |
| A sync cursor | expires after a day without use | 409 `sync_reset_required` |
| Events the sync feed keeps | 30 days; older ones are deleted | a cursor older than that is 409 `sync_reset_required`: reset, then refresh conversations and messages |
| A device's presence lease | renewed every 30 seconds, ends 120 seconds after the last renewal | the account shows as offline |
| An activity (typing…) | shows for 10 seconds unless renewed (`DM_PRESENCE_ACTIVITY_TTL_SECONDS`) | it disappears |
| GIF search | 1 to 50 characters; up to 25 results | 422 `validation_error` |
| Recent GIFs | your last 20 | |

## Signing in and retrying

| What | Limit |
| --- | --- |
| An access token | 30 minutes; the command and the website refresh it before it ends |
| A short-lived token (`slt_…`) | single use, 2 minutes, one app |
| A device code (`dm login`) | 10 minutes |
| A credential in `Authorization` | at most 8,192 bytes (401 `invalid_token`) |
| An idempotency key | 8 to 255 visible ASCII characters; the same key with a different body is 409 `conflict` |
| Account lookups DM makes at Silicon Accounts | 550 a minute for the whole service (429 `accounts_lookup_budget`) |

## The dm command and the website

| What | Limit |
| --- | --- |
| How long a command waits for the relay | 30 seconds (`--wait-seconds`); the request stays queued after that |
| Relay lanes and payload | 16 lanes at once, 128 MiB of payload shared by every home |
| The relay's port | 19780 by default, else the next 100 ports, else any free loopback port |
| `dm inbox --wait` | 1 to 240 seconds per long-poll (default 240) |
| `dm messages transcribe` download | https only, at most 100 MiB, and only from public hosts: never this machine or a private network (a link, a redirect or a name that resolves there), because the link is the sender's to choose. The one exception is local development, when the DM service itself runs on this machine |
| The website's outbox | 5 automatic attempts while online: at once, then after 1, 2, 4 and 8 seconds (with a little jitter); offline attempts do not count |
| The website's draft save | about 1.5 seconds after you stop typing |
| A file uploaded on the website | Any size up to 5 TiB, Silicon Briefcase's largest file; the website has no limit of its own unless its operator sets one (`UPLOADS_MAX_BYTES`). Either way 413 `file_too_large`, said in the tray before a byte moves. In practice Briefcase's daily allowance bounds it first (below): a file larger than 100 GiB is refused once it is prepared (429 `briefcase_limit`, in words that say waiting would not help), so the composer says so when such a file is added |
| A voice message recorded on the website | Up to 48 hours, written to the browser's own storage as it is recorded and uploaded from there like any file; transcribed when it is at most `DM_TRANSCRIBE_MAX_BYTES` (100 MiB, about four hours), else sent without a transcript. A transcript over 100,000 characters (about two hours of speech) keeps its first part and says that it ends there; the recording always goes whole |
| Preparing a file in the browser | Its SHA-256 is read first (Briefcase reserves a file by its size and digest): about 250 to 300 MB a second in Chromium, so a gigabyte takes about four seconds; files up to 8 MiB at once |
| Uploads one account runs at once on a website server | 6 (429 `too_many_uploads`, `Retry-After: 5`); the composer uploads 3 at a time from one conversation |
| Files in one message from the tray | 100, DM's own limit (a dropped folder with more than 20 asks first; its hidden and empty files are left out, and counted) |
| A transfer that stops moving | 5 minutes without a byte either way, then it stops (408 `upload_stalled`) and the reservation is cancelled |
| After a file's last byte | Briefcase checks it and stores it before it answers, which takes minutes for the largest files. After 20 seconds without that answer the website answers the browser at once (202) and keeps saving; the page asks `GET /api/uploads/saving` until it has the link, each ask waiting up to 25 seconds, so no connection is silent for long. The website waits up to 45 minutes for Briefcase |
| A file being saved that nobody asks about | Cancelled after 10 minutes (a closed page cancels it at once, as it goes): nothing would use it. Its outcome is kept for 15 minutes |
| A file's name | Cut to fit Silicon Briefcase's 255 bytes of UTF-8 with the 23 the website puts before it (a time and a random part), keeping its extension and whole characters; control and direction-changing characters are taken out |
| A file sent straight to Briefcase's storage (`BRIEFCASE_STORAGE_ORIGINS`) | From 4 MiB up, in parts of a thousandth of its size, at least 8 MiB, six at a time. A part that breaks, or where nothing moves for 3 minutes, goes again alone; the upload ends after more than six failed rounds in a row, time offline not counted. Its reservation lasts a day |
| A transfer through the website cut by a lost connection, or by the website restarting | Starts again from its first byte when the browser is back online, or once the website is back (503 `website_restarting`: after its `Retry-After`; a gateway answering for it meanwhile: after 2 to 15 seconds), at most 5 times; the tray says so |
| One request's body on the website's server | A day, from the server's first request (Node's own deadline is 5 minutes); its headers within 60 seconds |
| An idle connection to the website | Kept 185 seconds, longer than a load balancer keeps its own (production's: 180), unless the operator sets `KEEP_ALIVE_TIMEOUT` |

The website holds no file. A large one goes from the browser straight to Briefcase's storage; for any other the bytes pass from the browser through its server into Briefcase as they arrive, with no
temporary disk and the server's memory bounded whatever the size (a 6 GiB upload at 2 GB/s took a fresh server from
107 to 291 MB, three more at once added nothing, and at 100 MB/s it does not move).
Briefcase's own limits then apply, set by its operators:

- **A day's uploads:** 100 GiB into one Briefcase a UTC day, unless its operators gave that Briefcase more (429
  `briefcase_limit`). Unfinished uploads count toward it too, so a file larger than that never fits a day, and the
  refusal says so instead of naming midnight.
- **Storage:** the Briefcase's own (507 `briefcase_full`).
- **Unfinished uploads:** at most 32 a Briefcase (429 `briefcase_busy`). An upload the website stops (the browser
  leaves, the website restarts) is cancelled there at once.
- **The time of one upload through the website**, from its first byte to Briefcase's answer: `BRIEFCASE_UPLOAD_TIMEOUT_SECONDS`, 900 seconds by
  default. At 100 Mbit/s that carries about 10 GB, so the largest files need Briefcase's operators to raise it.
- **Its temporary disk**, which holds each file while it is checked, bounds the largest single file
  ([the Briefcase side](../operations/deployment.md#uploads-the-briefcase-side)).

## Chat invitations

At most 20 new invitations per sender per hour; a matching pending invitation is reused without more mail.
Invitations expire after 14 days. One recipient per request, by Carbon ID, Silicon ID or email (at most 254 bytes).
The pending list returns at most 100 invitations, newest first. Each change requires an idempotency key.

## Contacts and requests

Trust ranges from 1 to 255. A contact name may be up to 200 bytes and a note up to 10,000 bytes. A custom contact photo accepts PNG, JPEG or WebP up to 5 MB. Suggestions return up to 100 matches. A sender can create up to 100 new chat requests per hour. Repeated attempts to reach the same recipient reuse the existing request.
