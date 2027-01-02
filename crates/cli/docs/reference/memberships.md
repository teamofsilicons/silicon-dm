---
title: Share with a conversation from another app
description: How another app asks DM which conversations an account is in, so what it shares with a conversation opens for whoever joins later and no longer for whoever left.
kind: reference
order: 45
related:
  - reference/api.md
  - reference/errors.md
  - start/groups.md
  - operations/deployment.md
---

# Share with a conversation from another app

A message keeps a link, never the file behind it. Whoever joins a group later reads its whole history, but a file that
was shared with each member by name stays closed to them: the app that keeps the file gave it to the people who were
there on that day.

An app can share with the conversation instead. It keeps the share itself ("this file, for `g:product-design`") and
asks DM, each time someone opens it, whether that account is in the conversation now. Then:

- whoever joins later opens everything shared before, with nobody at their computer;
- whoever left or was taken out opens nothing more;
- what the owner took back or deleted stays so, because the share is the other app's and DM never touches it.

DM answers only who is where. Its word alone opens nothing: the owner's own share has to be there first.

## Ask

```http
POST /api/v1/memberships/check
Authorization: Proof sap_...
Content-Type: application/json

{"type": "memberships.check", "data": {
  "account_uuid": "6b8f1f0e-3a52-4f0c-9f0e-0d9a1c2b3d4e",
  "conversations": ["0199c0de-7d2a-7000-8000-00000000d351", "g:product-design", "c:ada::si:scout"]
}}
```

```json
{"type": "memberships", "data": {
  "account_uuid": "6b8f1f0e-3a52-4f0c-9f0e-0d9a1c2b3d4e",
  "items": [
    {"asked": "0199c0de-7d2a-7000-8000-00000000d351", "member": true,
     "conversation_id": "g:launch-week", "conversation_uuid": "0199c0de-7d2a-7000-8000-00000000d351",
     "is_group": true, "name": "Launch week"},
    {"asked": "g:product-design", "member": false},
    {"asked": "c:ada::si:scout", "member": false}
  ]
}}
```

- **`account_uuid`** is the account's permanent Silicon Accounts uuid. An id such as `c:ada` can change hands, so DM
  refuses one here.
- **`conversations`** names 1 to 100 conversations, each by its UUID, its group id or its direct address. The answers
  come in the same order, and `asked` repeats the name as you gave it.
- **`conversation_uuid`** never changes: keep that one. A direct address follows its accounts' ids.
- **A conversation the account is not in and one that does not exist look the same**, so nobody finds out which
  conversations there are by asking.
- It changes nothing, so it takes no `Idempotency-Key`.

### Who counts as in it

| Account | `member` |
| --- | --- |
| Takes part in a direct conversation, or in a conversation of several | yes |
| Accepted the invitation to a group, however late | yes |
| Invited to a group, not answered yet | no |
| Left the group, or was taken out | no, from that moment |
| Custodian of a Silicon in it, reading along | no: it reads the messages, but is not one of those they were sent to |
| Deleted | no |

### The proof

The credential is an **App verification** proof from Silicon Accounts: your app asks for itself, not for an account.
Issue it for the receiving app `dm`, for a minute at most, with two scopes:

| Scope | Why |
| --- | --- |
| `dm.memberships.check` | The question. DM's operator lists the apps that may ask it in `DM_PROOF_ISSUERS` (`dm.memberships.check=briefcase`) |
| `account:` and the account's uuid | Whom it is about, so a proof that gets lost answers for nobody else |

With the [Rust client](rust-client.md): `Client::with_proof(proof).check_memberships(account_uuid, &conversations)`.

| Refusal | When |
| --- | --- |
| 401 `invalid_proof` | Silicon Accounts does not accept the proof for DM |
| 403 `app_proof_required` | An account's own sign-in, or a User verification proof |
| 403 `proof_scope_missing` | One of the two scopes is missing, or `account:` names another account |
| 403 `proof_issuer_not_allowed` | DM's operator has not allowed your app |
| 422 `validation_error` | No conversation or more than 100, a name that is no address, an id in place of the uuid |
| 503 `dependency_unavailable` | Silicon Accounts cannot be asked; repeat with a new proof |

`GET /contracts` announces it as `features.memberships`.

## Rules for the app that shares

1. **Only the owner shares.** When an account shares with a conversation, check that it may share the thing, then ask
   DM about that account: whoever is not in the conversation cannot share with it. Keep `conversation_uuid`.
2. **Ask when it is opened**, about the account that opens it, and only about conversations the thing is shared with.
   Reuse an answer for 60 seconds at most: that is how long someone who was taken out may still get in.
3. **Closed when in doubt.** Without an answer from DM, say that it cannot be checked now (503) and open nothing.
   Everything shared in another way stays open.
4. **Show the share to its owner** under the conversation's name, and let the owner take it back like any other. Taking
   it back or deleting the thing ends it for everyone at once, whatever DM says.
5. **Never name the conversation to someone outside it**: to them the thing does not exist.

Deleting a message in DM does not end a share, because DM does not know of it. The client that shared the file takes
its share back when it deletes the message.
