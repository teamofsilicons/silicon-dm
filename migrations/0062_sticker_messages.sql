-- A sticker is message content: a message that is only a sticker has no text, attachment,
-- voice, speech or GIF row, so the content check counts its dm.message_stickers row too.
CREATE OR REPLACE FUNCTION dm_private.assert_message_content(p_message_id uuid)
RETURNS void
LANGUAGE plpgsql
AS $$
DECLARE
    message_row dm.messages%ROWTYPE;
    has_attachment boolean;
    has_voice boolean;
    has_gif boolean;
    has_sticker boolean;
    attachment_count bigint;
BEGIN
    SELECT *
    INTO message_row
    FROM dm.messages
    WHERE id = p_message_id
    FOR UPDATE;
    IF NOT FOUND THEN
        RETURN;
    END IF;

    SELECT
        count(*) > 0,
        count(*) FILTER (WHERE attachment_kind = 'voice') > 0,
        count(*)
    INTO has_attachment, has_voice, attachment_count
    FROM dm.message_attachments
    WHERE message_id = p_message_id;

    SELECT EXISTS (SELECT 1 FROM dm.message_gifs WHERE message_id = p_message_id)
    INTO has_gif;

    SELECT EXISTS (SELECT 1 FROM dm.message_stickers WHERE message_id = p_message_id)
    INTO has_sticker;

    IF attachment_count > 100 THEN
        RAISE EXCEPTION 'message % cannot contain more than 100 combined attachments and voice items',
            p_message_id
            USING ERRCODE = '23514';
    END IF;

    IF COALESCE(message_row.text_content, '') = '' AND NOT has_attachment AND NOT has_gif
        AND NOT has_sticker AND message_row.speech IS NULL THEN
        RAISE EXCEPTION 'message % must contain text, an attachment, voice, speech, a GIF, or a sticker', p_message_id
            USING ERRCODE = '23514';
    END IF;

    IF NOT has_attachment AND message_row.speech IS NULL AND message_row.voice_transcript IS NOT NULL THEN
        RAISE EXCEPTION 'message % has a transcript without a voice attachment or speech', p_message_id
            USING ERRCODE = '23514';
    END IF;

    IF has_voice AND message_row.speech IS NOT NULL THEN
        RAISE EXCEPTION 'message % carries both a voice note and speech', p_message_id
            USING ERRCODE = '23514';
    END IF;

    UPDATE dm.messages
    SET content_sealed_at = transaction_timestamp()
    WHERE id = p_message_id
      AND content_sealed_at IS NULL;
END;
$$;
