-- Reactions and custom emoji (DM 0.18).
--
-- A reaction is one account's emoji on one message: any Unicode emoji, or a custom emoji
-- (`:name:` with its picture). Custom emoji belong to an account, each under a name unique
-- in that account's collection; a message's text names them as `:name:`, and DM keeps the
-- pictures the text used with the message, so a later change to the collection never
-- changes a message already sent. Nothing here is message content: none of it enters a
-- content hash, and a sealed message still takes reactions.

CREATE TABLE dm.custom_emojis (
    id uuid PRIMARY KEY,
    account_uuid text COLLATE "C" NOT NULL,
    name text COLLATE "C" NOT NULL,
    image_url text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT custom_emojis_account_fk FOREIGN KEY (account_uuid) REFERENCES dm.accounts (uuid),
    CONSTRAINT custom_emojis_name_format CHECK (name ~ '^[a-z0-9_]{2,32}$'),
    CONSTRAINT custom_emojis_image_url CHECK (image_url ~ '^https://' AND char_length(image_url) <= 2048),
    CONSTRAINT custom_emojis_name_unique UNIQUE (account_uuid, name)
);
COMMENT ON TABLE dm.custom_emojis IS
    'Each account''s own emoji collection: a picture under a name (`:name:` in a message).';

CREATE TABLE dm.message_reactions (
    message_id uuid NOT NULL REFERENCES dm.messages (id) ON DELETE CASCADE,
    account_kind dm.actor_kind NOT NULL,
    account_uuid text COLLATE "C" NOT NULL,
    -- A Unicode emoji (one grapheme), or `:name:` for a custom one.
    emoji text NOT NULL,
    -- A custom emoji's picture; NULL for a Unicode emoji.
    image_url text,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (message_id, account_uuid, emoji),
    CONSTRAINT message_reactions_emoji CHECK (
        (emoji ~ '^:[a-z0-9_]{2,32}:$') = (image_url IS NOT NULL) AND octet_length(emoji) <= 64
    ),
    CONSTRAINT message_reactions_image_url CHECK (
        image_url IS NULL OR (image_url ~ '^https://' AND char_length(image_url) <= 2048)
    )
);
COMMENT ON TABLE dm.message_reactions IS
    'One account''s emoji on one message; the message is delivered again to every participant when it changes.';

CREATE TABLE dm.message_custom_emojis (
    message_id uuid NOT NULL REFERENCES dm.messages (id) ON DELETE CASCADE,
    name text COLLATE "C" NOT NULL,
    image_url text NOT NULL,
    PRIMARY KEY (message_id, name),
    CONSTRAINT message_custom_emojis_name_format CHECK (name ~ '^[a-z0-9_]{2,32}$'),
    CONSTRAINT message_custom_emojis_image_url CHECK (image_url ~ '^https://' AND char_length(image_url) <= 2048)
);
COMMENT ON TABLE dm.message_custom_emojis IS
    'The sender''s custom emoji a message''s text (or an earlier edit of it) names as :name:, as they were when sent.';
