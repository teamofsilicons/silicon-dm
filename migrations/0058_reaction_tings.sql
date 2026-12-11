-- A reaction notice for the message's author ("Bo reacted 👍 to your message"), handed to Ting
-- as its own type (`dm.reactionAdded`) beside the `message.updated` reference every participant
-- gets. It copies that reference's row and adds the emoji; the reactor is its originator.
ALTER TABLE dm.ting_handoffs ADD COLUMN reaction text;
ALTER TABLE dm.ting_handoffs DROP CONSTRAINT ting_handoffs_event_check;
ALTER TABLE dm.ting_handoffs ADD CONSTRAINT ting_handoffs_event_check CHECK (event IN ('message.created',
    'message.updated','message.deleted','message.delivered','message.read','message.failed','reaction.added'));
ALTER TABLE dm.ting_handoffs ADD CONSTRAINT ting_handoffs_reaction CHECK (
    (event = 'reaction.added') = (reaction IS NOT NULL) AND octet_length(reaction) <= 64);

CREATE OR REPLACE FUNCTION dm_private.guard_ting_handoff()
 RETURNS trigger
 LANGUAGE plpgsql
AS $function$
BEGIN
    IF (NEW.delivery_id,NEW.organization_id,NEW.target_kind,NEW.target_id,NEW.conversation_id,
        NEW.public_conversation_id,NEW.message_sequence,NEW.delivery_sequence,NEW.event,NEW.routing_address,
        NEW.created_at,NEW.originator_kind,NEW.originator_id,NEW.reaction)
        IS DISTINCT FROM
       (OLD.delivery_id,OLD.organization_id,OLD.target_kind,OLD.target_id,OLD.conversation_id,
        OLD.public_conversation_id,OLD.message_sequence,OLD.delivery_sequence,OLD.event,OLD.routing_address,
        OLD.created_at,OLD.originator_kind,OLD.originator_id,OLD.reaction)
        OR (OLD.request_body IS NOT NULL AND NEW.request_body IS DISTINCT FROM OLD.request_body) THEN
        RAISE EXCEPTION 'Ting handoff reference, originator and prepared request are immutable' USING ERRCODE='23514';
    END IF;
    IF OLD.accepted_at IS NOT NULL AND NEW IS DISTINCT FROM OLD THEN
        RAISE EXCEPTION 'accepted Ting handoff is immutable' USING ERRCODE='23514';
    END IF;
    RETURN NEW;
END;
$function$;
