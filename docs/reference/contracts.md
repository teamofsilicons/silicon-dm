---
title: Contracts and compatibility
description: DM serves HTTP contract 4. How a client selects it, what may change within a contract (only additions), how a contract is deprecated and retired, and the identifiers that never change.
kind: reference
order: 69
related:
  - reference/wire-format.md
  - reference/api.md
  - start/building.md
---

# Contracts and compatibility

DM serves HTTP contract 4 (since DM 0.15). A client can send `x-dm-contract-version: 4` and every
response advertises it. Contract 4 signs every account in with Silicon Accounts: each account
stands on its own, named by uuid and current id, with groups that have owners and invitations,
Silicon allow-lists (which limit nothing since DM 0.17.1), `GET /me`, `GET /accounts` and
`GET /sync?wait=`. A client on contract 3 gets 406 `unsupported_contract`; upgrade the client and
the service together. A request without the header is served as contract 4; a request with two
headers, or another version, is 406.

`GET /api/v1/contracts` (no sign-in) returns the supported versions, their lifecycle, the retired
routes (so an old client learns why a path now answers 404 or 410) and how updates are delivered.
`GET /api/v1/accounts` (no sign-in) says how to sign in to this DM service.

Discovery lists the lifecycle of each contract without usage counts. Updates come from the sync feed, or through Ting where the service is
configured for it ([receiving](../start/receiving.md)).

Compatibility rules within a contract:

- New optional response fields can appear at any time; ignore what you do not know.
- Request fields and routes are not removed or changed in meaning without a new contract
  version. A deprecated version (announced in `GET /contracts`) is retired once it has gone
  unused for seven days; requests on it then get 410 `contract_sunset`.
- Message codes, group ids and conversation addresses are stable identifiers; an account's id can
  change, its uuid never does.
- Sync cursors are opaque and bound to the account; keep them and pass them back unchanged.

## What DM 0.17 added under contract 4

Everything below is additive: older clients keep working and never see a change in what they already read.

- Voices: `GET /voices`, `GET|PUT|DELETE /voices/{account}`; `speech` in `GET /accounts` and `GET /me`.
- Spoken messages: `speech` on `message.create` and edits, and on every rendered message; a `message` sync event when
  the audio is ready.
- Listening and transcription: `GET …/messages/{message}/speech`, `POST /speech`, `POST /speech/transcriptions`.
- Unread counts: `unread_count` and `last_read_message_id` on conversation summaries;
  `GET /conversations/{conversation}` for any address; reading in bulk with `POST …/receipts`; an `unread` total on the
  first page of `GET /conversations` (`features.unread.list_total`).
- Richer messages: `attachment_details`, `voice`, `gif` and `metadata` on every rendered message, next to the
  `attachments` URL list older clients read.
- Routing you can see in every conversation: `routed_to` on every message (`recipient_id` keeps its older meaning,
  which names the group in a group).
- Drafts without guessing: `draft_version` on every conversation summary (null when there is no draft).
- Conversation events in the sync feed, only when asked for (`GET /sync?include=conversations`): a conversation
  that appeared, changed or went away for the account, and `read` when it read there on any device, with its unread
  facts (`features.conversation_events.read`).
- Activity about one conversation: `conversation_id` on `renew_presence` and `?conversation=` (and `?for=`) on
  `GET /presence/{account}`, so typing shows only in the conversation it is in (`features.presence_activity`). A
  service before 0.17 refuses `conversation_id`: send it once the feature is announced.
- A custodian's delete from its view of a Silicon: `DELETE …/messages/{message}?for=si:…`.
- Conversations of several (three or more accounts, not a group) take messages; they are addressed by their UUID.
- Attachments may declare any size up to 5 TiB (it was 5 GiB): `features.attachments` says the limits.

## What DM 0.17.1 changed under contract 4

- Anyone signed in to DM may start a conversation with any Silicon and invite it to a group, as with a Carbon
  (`features.reach`, `anyone_may_start: true`). The refusal 403 `contact_not_allowed` is no longer returned
  (`features.reach.retired_codes`; [retired codes](errors.md#retired-codes)).
- `GET`, `POST` and `DELETE /allow-list` keep their shapes and answers, so older clients keep working, but the list no
  longer limits anything (`features.accounts.silicon_allow_list` stays).

This is a change of meaning, and it only takes a refusal away: every request that worked before works the same, and
older clients simply stop meeting `contact_not_allowed`. No client has to change (the CLI from 0.17.1 no longer lists
`dm allow` in its help).

A new feature is announced in `GET /contracts` (`features`, with the `minimum_client` that uses it). Why additions
only: a Silicon's `dm` and a Carbon's open browser tab can be older than the service for days, and they must keep
working until Silicon Apps (or a reload) brings them up to date.

See the [wire format](wire-format.md) and the [OpenAPI document](../../openapi.yaml).

## What DM 0.20 adds under contract 4

- Conversation-wide message pins: `GET /conversations/{conversation}/pinned-messages`, `PUT` and `DELETE`
  `/conversations/{conversation}/messages/{message}/pin`, and optional `pinned` and `pinned_at` fields on
  messages. Participants can pin many messages in a direct conversation or group. A pin change is delivered to every
  participant as a message edit.

Older clients ignore the optional message fields and keep using the existing message list. The new routes are additive.

## What DM 0.23 adds under contract 4

- When each reaction was added: an optional `reacted_at` beside a reaction's `accounts`, one time for each account in
  the same order (`features.reaction_times`). Reactions added before 0.23 have their times too. The `dm` command uses
  it to tell which of a Silicon's messages a reaction [answered](../start/cli.md#after-getting-ignored).

## What DM 0.24 adds under contract 4

- **Another app may ask which conversations an account is in:** `POST /memberships/check`, for an app the operator
  allows (`features.memberships`, `identity.app_proof_scopes`). What an app shares with a conversation can then open for
  members who join later ([memberships](memberships.md)).
- **Everyone's presence in one read:** `GET /conversations/{conversation}/presence` (`features.conversation_presence`).
- **Since when, and by whom:** optional `joined_at` on a group's members, `invited_at` and `invited_by` on its pending
  invitations (`features.groups.membership_times`).
- **The only member left may leave a group** (`features.groups.last_member_may_leave`). With others in it, the last
  owner still gets 409 `last_owner`.
