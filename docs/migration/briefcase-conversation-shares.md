---
title: What Silicon Briefcase needs to share with a conversation
description: The change to Silicon Briefcase that lets a file be shared with a DM conversation, so members who join later can open it. Not built yet.
kind: reference
order: 97
related:
  - reference/memberships.md
---

# What Silicon Briefcase needs to share with a conversation

Written 2 January 2027 for DM 0.24. **Not built in Briefcase yet.** DM's half is
[`POST /memberships/check`](../reference/memberships.md).

## What was wrong

A Carbon who joins a group late reads its messages but cannot open files sent from Beetle before that day. Beetle
saves a file in the sender's own Briefcase and shares it, read only, with each member there is at that moment.
Briefcase answers 404 to anyone who joins later. Files sent from DM's website open for them, because the website opens
each file to anyone who has the link. The `dm` command sends whatever link it is given: one opened with `briefcase link`
opens for members who join later, one shared with `briefcase share FILE c:ada` opens only for c:ada.

Until Briefcase can do the following, Beetle's server shares an old file with a newcomer when they ask for it, with the
sign-in of its sender. That covers Beetle only, and only while it still has a sign-in of that sender.

## The change

Briefcase already knows recipients that stand for several accounts: `briefcase.group_permission_grants` keeps the
share, and the transaction setting `briefcase.groups` says which of them the account in front of it belongs to
(migration 0053). A conversation is one more kind of them.

1. **A recipient `{"type": "conversation", "id": "g:product-design"}`** on `POST /entries/{entry_id}/invitations`. The
   id may be a group id, a direct address or the conversation's UUID.
   - Widen the check on `principal_type` with `conversation`.
   - Store DM's `conversation_uuid` as `principal_id`, never the address, and the group's name, or the address of a
     conversation without one, as `display_name`.
   - It is read only. Refuse any other right, as for an expiring share.
   - A share on a folder covers what is in it (`inherit: true`), so an app can keep one folder for a conversation
     and share it once.
2. **When it is shared,** ask DM about the account that shares. `member: false` is refused as a recipient that does not
   exist. Who may share stays as it is: `manage_permissions` on the entry.
3. **When it is opened,** find the conversations the entry and its parents are shared with. Ask DM about the reader and
   those conversations only, and add `conversation:` and the UUID to `briefcase.groups` for each one answered with
   `member: true`. Ask only when nothing else lets the reader in, so files without such a share cost nothing.
   - It applies to every way of reading: the file, its preview, its bytes in parts, its facts, and a folder's list.
   - Keep an answer 60 seconds at most, as for the memberships Briefcase asks about today.
   - When DM does not answer, or refuses: 503 with words saying that access cannot be checked now, and nothing opens.
   - At most 100 conversations fit in one question. Ask again for the rest.
4. **Taking it back** is `DELETE /entries/{entry_id}/invitations/{grant_id}`, as for any share. A deleted file is gone
   for everyone. Briefcase never brings a share back by itself.
5. **Lists and search.** Leave files shared with a conversation out of **Shared with me** and search at first. Finding
   them would mean asking DM about every conversation there is a share with.
6. **Who sees what.** The owner sees the share under the conversation's name. Nobody outside the conversation learns
   that it exists.

### Asking DM

- An App verification proof for the receiving app `dm`, valid for 60 seconds, with the scopes `dm.memberships.check`
  and `account:` and the uuid of the account asked about. It is issued as the proof for Silicon Contacts'
  `share-check` is (`share_check_proof`).
- `POST {DM}/api/v1/memberships/check`, with DM's address as a setting: `SILICON_DM_BACKEND_URL`, by default
  `https://backend.dm.teamofsilicons.com`.
- An account without a uuid never gets in this way.

### Tests it needs

- A member who joins after the file was shared opens it, while its owner is signed out everywhere.
- Someone taken out of the group does not open it after 60 seconds, nor does someone only invited, a custodian reading
  along, or a stranger with the link.
- A share taken back, and a deleted file, stay closed to members.
- DM away: 503, and the owner and the accounts it was shared with by name still open it.
- An account that is not in the conversation cannot share with it, and nor can one that may not manage the file.

## The order

1. Deploy DM 0.24 everywhere.
2. Then set `DM_PROOF_ISSUERS` to also hold `dm.memberships.check=briefcase`. A DM before 0.24 does not know that scope
   and refuses to start with it.
3. Deploy Briefcase with the change above. It can go out earlier too: until step 2 a share with a conversation is
   refused or answers 503, and nothing else changes.
4. Then Beetle shares a new file with the conversation instead of with each member. Files sent before keep the shares
   they have; for those, Beetle's server adds the conversation's share the first time the sender is there, or goes on
   sharing them one by one.
5. DM's website could then do the same in place of opening its files to anyone who has the link. That is the Carbon's
   decision, since it changes what a link sent on to someone else does.
