# silicon-dm-protocol

Both `/v1/` and `/api/v1/` select the same operation names.

Last updated: 2026-12-29

## What this is

The small Rust package that the DM service and the Rust client share, so that both write JSON the same way.

## How it works

Everything is in `src/lib.rs`:

- `Envelope` is the shape of every JSON document in DM: `{"type": …, "data": …}`.
- `http_type` and `http_response_type` give the `type` of a request or an answer, from its method and path.
- `message_code` and `message_sequence` turn a message's number into its short code, such as `00a`, and back. `bundle_code` and `bundle_sequence` do the same for bundles.
- `valid_group_id` checks a group id.
- With the feature `http`, `responses` is the step that wraps the service's answers in the envelope.

## Run and test it

```sh
cargo test -p silicon-dm-protocol --all-features
```

## Settings, addresses and data

None. It reads no settings, calls nothing and keeps nothing.

## Things that surprise people

- It is published to crates.io, before `silicon-dm-client`, which needs it.
- Its version moves together with the service, the client and the command.
- A `type` never changes once it is released, because older clients read it.
