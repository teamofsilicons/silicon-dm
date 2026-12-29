-- Hints only. A reader compares current state under its own permissions, even
-- after a lost notification or a switch to another copy.
CREATE FUNCTION dm_private.wake_inbox() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE target text;
BEGIN
    IF TG_TABLE_NAME = 'chat_requests' THEN
        target := NEW.recipient;
    ELSE
        target := NEW.recipient_uuid;
    END IF;
    IF target IS NOT NULL THEN
        PERFORM pg_notify('dm_delivery', json_build_object('account', target)::text);
    END IF;
    RETURN NULL;
END $$;
CREATE TRIGGER wake_chat_requests AFTER INSERT OR UPDATE OF status ON dm.chat_requests
    FOR EACH ROW EXECUTE FUNCTION dm_private.wake_inbox();
CREATE TRIGGER wake_chat_invitations AFTER INSERT OR UPDATE OF status ON dm.chat_invitations
    FOR EACH ROW EXECUTE FUNCTION dm_private.wake_inbox();

CREATE FUNCTION dm_private.wake_presence() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    -- An ordinary heartbeat changes neither availability nor activity.
    IF TG_OP = 'UPDATE' AND OLD.disconnected_at IS NOT DISTINCT FROM NEW.disconnected_at
        AND OLD.lease_expires_at > NEW.heartbeat_at
        AND OLD.activity IS NOT DISTINCT FROM NEW.activity
        AND OLD.activity_conversation_id IS NOT DISTINCT FROM NEW.activity_conversation_id
        AND (OLD.activity IS NULL OR OLD.activity_expires_at > NEW.heartbeat_at) THEN
        RETURN NULL;
    END IF;
    PERFORM pg_notify('dm_delivery', json_build_object('presence', NEW.actor_id)::text);
    RETURN NULL;
END $$;
CREATE TRIGGER wake_presence AFTER INSERT OR UPDATE ON dm.client_presence_leases
    FOR EACH ROW EXECUTE FUNCTION dm_private.wake_presence();
