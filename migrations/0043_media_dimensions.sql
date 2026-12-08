-- Media layout metadata: pixel width and height for images, video and GIFs, and
-- playback duration for video and audio as well as voice. Senders declare it; an
-- operator backfill (scripts/media_dimensions_backfill.py) may fill empty values on
-- sealed rows. Layout metadata is not content, so it never enters content hashes.

ALTER TABLE dm.message_attachments
    ADD COLUMN width integer,
    ADD COLUMN height integer,
    ADD CONSTRAINT message_attachments_dimensions CHECK (
        (width IS NULL) = (height IS NULL) AND (width IS NULL OR (width > 0 AND height > 0))
    ),
    DROP CONSTRAINT message_attachments_duration_contract,
    -- Still NOT VALID: historical voice rows without a duration remain readable.
    ADD CONSTRAINT message_attachments_duration_contract CHECK (
        (duration_milliseconds IS NULL OR duration_milliseconds BETWEEN 1 AND 172800000)
        AND (attachment_kind = 'attachment' OR duration_milliseconds IS NOT NULL)
    ) NOT VALID;

ALTER TABLE dm.draft_attachments
    ADD COLUMN width integer,
    ADD COLUMN height integer,
    ADD CONSTRAINT draft_attachments_dimensions CHECK (
        (width IS NULL) = (height IS NULL) AND (width IS NULL OR (width > 0 AND height > 0))
    ),
    DROP CONSTRAINT draft_attachments_duration_contract,
    ADD CONSTRAINT draft_attachments_duration_contract CHECK (
        (duration_milliseconds IS NULL OR duration_milliseconds BETWEEN 1 AND 172800000)
        AND (attachment_kind = 'attachment' OR duration_milliseconds IS NOT NULL)
    ) NOT VALID;

ALTER TABLE dm.message_gifs
    ADD COLUMN width integer,
    ADD COLUMN height integer,
    ADD CONSTRAINT message_gifs_dimensions CHECK (
        (width IS NULL) = (height IS NULL) AND (width IS NULL OR (width > 0 AND height > 0))
    );

ALTER TABLE dm.draft_gifs
    ADD COLUMN width integer,
    ADD COLUMN height integer,
    ADD CONSTRAINT draft_gifs_dimensions CHECK (
        (width IS NULL) = (height IS NULL) AND (width IS NULL OR (width > 0 AND height > 0))
    );

ALTER TABLE dm.recent_gifs
    ADD COLUMN width integer,
    ADD COLUMN height integer,
    ADD CONSTRAINT recent_gifs_dimensions CHECK (
        (width IS NULL) = (height IS NULL) AND (width IS NULL OR (width > 0 AND height > 0))
    );

-- Sealed content stays immutable, except that layout metadata a sender left empty may be
-- filled in. Anything else, including changing a value already present, is still refused.
CREATE OR REPLACE FUNCTION dm_private.guard_message_content_mutation()
RETURNS trigger
LANGUAGE plpgsql
AS $$
DECLARE
    target_message_id uuid;
    sealed_at timestamptz;
    media_keys CONSTANT text[] := ARRAY['width', 'height', 'duration_milliseconds'];
BEGIN
    IF TG_OP = 'DELETE' THEN
        target_message_id := OLD.message_id;
    ELSE
        target_message_id := NEW.message_id;
    END IF;

    SELECT content_sealed_at
    INTO sealed_at
    FROM dm.messages
    WHERE id = target_message_id
    FOR UPDATE;

    IF NOT FOUND THEN
        RAISE EXCEPTION 'message % does not exist', target_message_id
            USING ERRCODE = '23503';
    END IF;

    IF TG_OP = 'UPDATE'
        AND to_jsonb(NEW) - media_keys = to_jsonb(OLD) - media_keys
        AND NOT EXISTS (
            SELECT 1
            FROM jsonb_each(to_jsonb(OLD)) AS old_value(key, value)
            WHERE old_value.key = ANY(media_keys)
              AND old_value.value <> 'null'::jsonb
              AND old_value.value IS DISTINCT FROM to_jsonb(NEW) -> old_value.key
        )
    THEN
        RETURN NEW;
    END IF;

    IF sealed_at IS NOT NULL THEN
        RAISE EXCEPTION 'message content is sealed and immutable'
            USING ERRCODE = '23514';
    END IF;

    IF TG_OP = 'UPDATE' AND NEW.message_id IS DISTINCT FROM OLD.message_id THEN
        RAISE EXCEPTION 'message content rows cannot move between messages'
            USING ERRCODE = '23514';
    END IF;

    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

-- Edited content lives as JSON in message_history. This strips layout metadata from one
-- content snapshot so a backfill can be told apart from an edit.
CREATE FUNCTION dm_private.without_media_metadata(content jsonb)
RETURNS jsonb
LANGUAGE sql
IMMUTABLE
AS $$
    SELECT CASE WHEN jsonb_typeof(content) IS DISTINCT FROM 'object' THEN content ELSE
        content
        || CASE WHEN jsonb_typeof(content -> 'attachments') = 'array' THEN jsonb_build_object(
            'attachments',
            (SELECT COALESCE(jsonb_agg(
                        CASE WHEN jsonb_typeof(item) = 'object'
                            THEN item - ARRAY['width', 'height', 'duration_milliseconds']
                            ELSE item END
                        ORDER BY position), '[]'::jsonb)
             FROM jsonb_array_elements(content -> 'attachments') WITH ORDINALITY AS a(item, position)))
           ELSE '{}'::jsonb END
        || CASE WHEN jsonb_typeof(content -> 'voice') = 'object'
            THEN jsonb_build_object('voice', (content -> 'voice') - 'duration_milliseconds')
            ELSE '{}'::jsonb END
        || CASE WHEN jsonb_typeof(content -> 'gif') = 'object'
            THEN jsonb_build_object('gif', (content -> 'gif') - ARRAY['width', 'height'])
            ELSE '{}'::jsonb END
    END
$$;

-- True when an update to a live message's history changes nothing but layout metadata.
CREATE FUNCTION dm_private.history_media_metadata_only(old_row dm.message_history, new_row dm.message_history)
RETURNS boolean
LANGUAGE sql
IMMUTABLE
AS $$
    SELECT old_row.deleted_at IS NULL
        AND new_row.deleted_at IS NULL
        AND new_row.message_id = old_row.message_id
        AND new_row.updated_at IS NOT DISTINCT FROM old_row.updated_at
        AND dm_private.without_media_metadata(new_row.content)
            IS NOT DISTINCT FROM dm_private.without_media_metadata(old_row.content)
        AND jsonb_array_length(new_row.history) = jsonb_array_length(old_row.history)
        AND NOT EXISTS (
            SELECT 1
            FROM jsonb_array_elements(new_row.history) WITH ORDINALITY AS n(entry, position)
            JOIN jsonb_array_elements(old_row.history) WITH ORDINALITY AS o(entry, position)
                USING (position)
            WHERE (n.entry - 'content') IS DISTINCT FROM (o.entry - 'content')
               OR dm_private.without_media_metadata(n.entry -> 'content')
                  IS DISTINCT FROM dm_private.without_media_metadata(o.entry -> 'content')
        )
$$;

CREATE OR REPLACE FUNCTION dm_private.guard_message_history() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP='DELETE' THEN RAISE EXCEPTION 'message history is immutable' USING ERRCODE='23514'; END IF;
    PERFORM 1 FROM dm.messages WHERE id=NEW.message_id FOR UPDATE;
    IF TG_OP='UPDATE' AND dm_private.history_media_metadata_only(OLD, NEW) THEN
        RETURN NEW;
    END IF;
    IF TG_OP='UPDATE' THEN
        IF NEW.message_id<>OLD.message_id OR OLD.deleted_at IS NOT NULL THEN
            RAISE EXCEPTION 'deleted messages cannot be changed' USING ERRCODE='23514';
        END IF;
        IF NEW.deleted_at IS NOT NULL THEN
            IF NEW.content IS DISTINCT FROM OLD.content OR NEW.history IS DISTINCT FROM OLD.history OR NEW.updated_at IS DISTINCT FROM OLD.updated_at THEN
                RAISE EXCEPTION 'deletion cannot change content history' USING ERRCODE='23514';
            END IF;
        ELSIF jsonb_array_length(NEW.history)<>jsonb_array_length(OLD.history)+1
              OR (NEW.history - (jsonb_array_length(NEW.history)-1)) IS DISTINCT FROM OLD.history
              OR (NEW.history->-1->'content') IS DISTINCT FROM COALESCE(OLD.content,'null'::jsonb) THEN
            RAISE EXCEPTION 'edit must append the prior content' USING ERRCODE='23514';
        END IF;
    END IF;
    RETURN NEW;
END;
$$;

-- A layout-metadata backfill is not an edit, so it needs no delivery fan-out.
CREATE OR REPLACE FUNCTION dm_private.enforce_history_outbox() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE latest_delivery bigint;
BEGIN
    IF TG_OP='UPDATE' AND dm_private.history_media_metadata_only(OLD, NEW) THEN
        RETURN NULL;
    END IF;
    SELECT max(delivery_revision) INTO latest_delivery FROM dm.actor_deliveries
    WHERE message_id=NEW.message_id AND delivery_kind='message';
    IF EXISTS (
        SELECT 1 FROM dm.messages m JOIN dm.effective_conversation_participants p ON p.conversation_id=m.conversation_id
        WHERE m.id=NEW.message_id AND NOT EXISTS (
            SELECT 1 FROM dm.actor_deliveries d WHERE d.message_id=m.id AND d.delivery_kind='message'
            AND d.delivery_revision=latest_delivery AND d.xmin=pg_current_xact_id()::text::xid AND d.target_kind=p.actor_kind AND d.target_id=p.actor_id AND d.organization_id=p.organization_id
        )
    ) THEN RAISE EXCEPTION 'message history requires complete delivery fan-out' USING ERRCODE='23514'; END IF;
    RETURN NULL;
END;
$$;

REVOKE ALL ON FUNCTION dm_private.without_media_metadata(jsonb) FROM PUBLIC;
REVOKE ALL ON FUNCTION dm_private.history_media_metadata_only(dm.message_history, dm.message_history) FROM PUBLIC;
