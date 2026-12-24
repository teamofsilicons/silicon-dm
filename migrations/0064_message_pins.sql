-- Messages pinned inside a conversation, visible to every participant.
-- This is separate from the per-account inbox pins in 0063.

CREATE TABLE dm.message_pins (
    message_id uuid PRIMARY KEY REFERENCES dm.messages (id) ON DELETE CASCADE,
    conversation_id uuid NOT NULL REFERENCES dm.conversations (id) ON DELETE CASCADE,
    pinned_at timestamptz NOT NULL DEFAULT clock_timestamp()
);

COMMENT ON TABLE dm.message_pins IS
    'Messages kept in the pinned-message list of their conversation. One message can be pinned once.';

CREATE INDEX message_pins_conversation_recent_idx
    ON dm.message_pins (conversation_id, pinned_at DESC, message_id DESC);
