-- Pinned conversations, searchable message context, and the interface a Carbon used.
-- Everything is additive. Older services and clients ignore these columns and table.

CREATE TABLE dm.conversation_pins (
    actor_kind dm.actor_kind NOT NULL,
    actor_id text COLLATE "C" NOT NULL,
    conversation_id uuid NOT NULL REFERENCES dm.conversations (id) ON DELETE CASCADE,
    pinned_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (actor_kind, actor_id, conversation_id),
    CONSTRAINT conversation_pins_actor_id_length
        CHECK (char_length(actor_id) BETWEEN 1 AND 255),
    CONSTRAINT conversation_pins_actor_id_no_control_characters
        CHECK (actor_id !~ '[[:cntrl:]]')
);

COMMENT ON TABLE dm.conversation_pins IS
    'Conversations each account chose to keep at the top of its inbox. An account may pin many.';
CREATE INDEX conversation_pins_actor_recent_idx
    ON dm.conversation_pins (actor_kind, actor_id, pinned_at DESC, conversation_id DESC);

ALTER TABLE dm.messages
    ADD COLUMN interface text,
    ADD COLUMN interface_url text,
    ADD CONSTRAINT messages_interface_length
        CHECK (interface IS NULL OR char_length(interface) <= 200),
    ADD CONSTRAINT messages_interface_no_control_characters
        CHECK (interface IS NULL OR interface !~ '[[:cntrl:]]'),
    ADD CONSTRAINT messages_interface_url_length
        CHECK (interface_url IS NULL OR char_length(interface_url) <= 2048),
    ADD CONSTRAINT messages_interface_url_https
        CHECK (interface_url IS NULL OR interface_url = '' OR interface_url ~ '^https://');

COMMENT ON COLUMN dm.messages.interface IS
    'Optional name of the interface through which the sender wrote the message.';
COMMENT ON COLUMN dm.messages.interface_url IS
    'Optional HTTPS address of that interface, supplied by the sender.';
