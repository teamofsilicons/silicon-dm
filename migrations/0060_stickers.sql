-- Stickers (DM 0.19).
--
-- A sticker is a picture sent as a message of its own. Stickers come in packs: DM offers
-- packs of its own (no owner), and any account makes packs, of one sticker or many. A pack
-- an account has added shows in its picker; a published pack is listed in the store, and any
-- pack can be read and added by whoever has its id, which is how a sticker received from
-- someone else leads to its pack. A message keeps its sticker as it was when sent, so a pack
-- changed or deleted later never changes a message.

CREATE TABLE dm.sticker_packs (
    id uuid PRIMARY KEY,
    -- Both NULL for the packs DM itself offers.
    owner_kind dm.actor_kind,
    owner_uuid text COLLATE "C",
    name text NOT NULL,
    description text NOT NULL DEFAULT '',
    -- Listed in the store.
    published boolean NOT NULL DEFAULT false,
    -- DM's own packs: their place in the store, and whether every account starts with them.
    position integer,
    starter boolean NOT NULL DEFAULT false,
    -- DM's own packs: who drew the pictures and under which licence.
    credit text,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    updated_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT sticker_packs_owner_fk FOREIGN KEY (owner_uuid) REFERENCES dm.accounts (uuid),
    CONSTRAINT sticker_packs_owner CHECK ((owner_kind IS NULL) = (owner_uuid IS NULL)),
    CONSTRAINT sticker_packs_own CHECK (owner_uuid IS NULL OR (position IS NULL AND NOT starter AND credit IS NULL)),
    CONSTRAINT sticker_packs_name CHECK (char_length(name) BETWEEN 1 AND 64),
    CONSTRAINT sticker_packs_description CHECK (char_length(description) <= 280)
);
CREATE INDEX sticker_packs_owner ON dm.sticker_packs (owner_uuid) WHERE owner_uuid IS NOT NULL;
CREATE INDEX sticker_packs_published ON dm.sticker_packs (position, created_at) WHERE published;
COMMENT ON TABLE dm.sticker_packs IS
    'Sticker packs: DM''s own (no owner) and the ones accounts make.';

CREATE TABLE dm.stickers (
    id uuid PRIMARY KEY,
    pack_id uuid NOT NULL REFERENCES dm.sticker_packs (id) ON DELETE CASCADE,
    position integer NOT NULL,
    image_url text NOT NULL,
    -- The Unicode emoji the sticker stands for, when it has one.
    emoji text,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT stickers_image_url CHECK (image_url ~ '^https://' AND char_length(image_url) <= 2048),
    CONSTRAINT stickers_emoji CHECK (emoji IS NULL OR octet_length(emoji) BETWEEN 1 AND 64)
);
CREATE INDEX stickers_pack ON dm.stickers (pack_id, position);
COMMENT ON TABLE dm.stickers IS 'The stickers of each pack, in the pack''s order.';

CREATE TABLE dm.sticker_pack_installs (
    account_uuid text COLLATE "C" NOT NULL,
    pack_id uuid NOT NULL REFERENCES dm.sticker_packs (id) ON DELETE CASCADE,
    installed_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    PRIMARY KEY (account_uuid, pack_id),
    CONSTRAINT sticker_pack_installs_account_fk FOREIGN KEY (account_uuid) REFERENCES dm.accounts (uuid)
);
CREATE INDEX sticker_pack_installs_pack ON dm.sticker_pack_installs (pack_id);
COMMENT ON TABLE dm.sticker_pack_installs IS 'The packs each account has added to its stickers.';

CREATE TABLE dm.sticker_collections (
    account_uuid text COLLATE "C" PRIMARY KEY,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    CONSTRAINT sticker_collections_account_fk FOREIGN KEY (account_uuid) REFERENCES dm.accounts (uuid)
);
COMMENT ON TABLE dm.sticker_collections IS
    'Accounts that were given the starter packs, so a starter pack an account removed stays removed.';

CREATE TABLE dm.message_stickers (
    message_id uuid PRIMARY KEY REFERENCES dm.messages (id) ON DELETE CASCADE,
    sticker_id uuid NOT NULL,
    pack_id uuid NOT NULL,
    image_url text NOT NULL,
    emoji text,
    CONSTRAINT message_stickers_image_url CHECK (image_url ~ '^https://' AND char_length(image_url) <= 2048)
);
COMMENT ON TABLE dm.message_stickers IS
    'The sticker a message is, as it was when sent (its pack may have changed or gone since).';
