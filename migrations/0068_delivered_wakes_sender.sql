-- When Ting's acceptance makes a message delivered, its sender hears of it at once. The event was
-- written without waking anybody, so a waiting client found it only at the next check of the
-- streams, up to three seconds later. The rest of the function is as in 0052.
CREATE OR REPLACE FUNCTION dm_private.advance_message_on_ting_acceptance()
RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE
    message record;
    all_accepted boolean;
BEGIN
    IF NEW.event <> 'message.created' OR NEW.accepted_at IS NULL
        OR OLD.accepted_at IS NOT NULL THEN
        RETURN NEW;
    END IF;

    -- Serialize with receipts and concurrent recipient acceptances. The next
    -- statement sees handoffs committed by the previous holder of this lock.
    SELECT id,organization_id,conversation_id,sequence,sender_kind,sender_id,status
    INTO message FROM dm.messages
    WHERE organization_id=NEW.organization_id
      AND conversation_id=NEW.conversation_id AND sequence=NEW.message_sequence
    FOR UPDATE;
    IF NOT FOUND OR message.status NOT IN ('waiting','sent') THEN
        RETURN NEW;
    END IF;

    -- Preserve the evidence beyond Ting handoff retention. Sender copies have no
    -- recipient row and cannot advance the aggregate.
    UPDATE dm.message_recipients
    SET outbound_accepted_at=COALESCE(outbound_accepted_at,NEW.accepted_at)
    WHERE message_id=message.id AND recipient_kind=NEW.target_kind AND recipient_id=NEW.target_id;

    SELECT count(*) > 0 AND bool_and(outbound_accepted_at IS NOT NULL)
    INTO all_accepted FROM dm.message_recipients WHERE message_id=message.id;

    IF all_accepted THEN
        UPDATE dm.messages SET status='delivered',
            delivered_at=COALESCE(delivered_at,clock_timestamp())
        WHERE id=message.id;
        -- Atomic sender notification, with no fabricated recipient receipt.
        -- Existing Ting insertion triggers wake the worker after commit.
        INSERT INTO dm.actor_deliveries(id,organization_id,target_kind,target_id,
            delivery_kind,conversation_id,message_id,aggregate_status)
        VALUES(gen_random_uuid(),message.organization_id,message.sender_kind,message.sender_id,
            'message_status',message.conversation_id,message.id,'delivered');
        -- The service wakes the sender itself when a receipt changes the status; here nobody else does.
        PERFORM pg_notify('dm_delivery', json_build_object('account', message.sender_id)::text);
    END IF;
    RETURN NEW;
END;
$$;
