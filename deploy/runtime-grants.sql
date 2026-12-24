\if :{?runtime_role}
\else
\echo 'runtime_role psql variable is required'
\quit false
\endif

-- Run as the role that owns the migrated DM objects. psql identifier quoting
-- keeps the operator-supplied role name an identifier rather than SQL text.
GRANT USAGE ON SCHEMA dm TO :"runtime_role";
GRANT USAGE ON SCHEMA dm_private TO :"runtime_role";
GRANT EXECUTE ON FUNCTION dm.sync_group_participants(text) TO :"runtime_role";
GRANT EXECUTE ON FUNCTION dm.sync_group_conversation(uuid) TO :"runtime_role";
-- Trigger bodies call these invariant validators under the runtime role.
-- Trigger-only functions do not need to be callable directly by that role.
GRANT EXECUTE ON FUNCTION dm_private.assert_direct_conversation_participant_count(uuid) TO :"runtime_role";
GRANT EXECUTE ON FUNCTION dm_private.assert_conversation_participant_count(uuid) TO :"runtime_role";
GRANT EXECUTE ON FUNCTION dm_private.assert_message_content(uuid) TO :"runtime_role";
GRANT EXECUTE ON FUNCTION dm_private.assert_message_outbox_complete(uuid) TO :"runtime_role";
GRANT EXECUTE ON FUNCTION dm_private.assert_bundle_shape(uuid) TO :"runtime_role";
GRANT EXECUTE ON FUNCTION dm_private.assert_draft_attachment_limit(uuid, dm.actor_kind, text) TO :"runtime_role";
-- The message_history triggers of 0056 call these on every edit and tombstone.
GRANT EXECUTE ON FUNCTION dm_private.without_media_metadata(jsonb) TO :"runtime_role";
GRANT EXECUTE ON FUNCTION dm_private.history_media_metadata_only(dm.message_history, dm.message_history) TO :"runtime_role";
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA dm TO :"runtime_role";
GRANT SELECT, INSERT, UPDATE, DELETE ON dm.direct_preferences, dm.chat_requests TO :"runtime_role";
GRANT SELECT, INSERT, UPDATE, DELETE ON dm.chat_invitations TO :"runtime_role";
-- Named for review: the voice, speech and read-position tables of 0043 (covered above too).
GRANT SELECT, INSERT, UPDATE, DELETE ON dm.account_voices, dm.speech_audio, dm.speech_renders,
    dm.speech_usage, dm.conversation_read_states TO :"runtime_role";
-- Named for review: the reaction and custom emoji tables of 0057 (covered above too).
GRANT SELECT, INSERT, UPDATE, DELETE ON dm.custom_emojis, dm.message_reactions,
    dm.message_custom_emojis TO :"runtime_role";
-- Named for review: the sticker tables of 0060 (covered above too).
GRANT SELECT, INSERT, UPDATE, DELETE ON dm.sticker_packs, dm.stickers, dm.sticker_pack_installs,
    dm.sticker_collections, dm.message_stickers TO :"runtime_role";
-- Named for review: the per-account inbox pins of 0063 (covered above too).
GRANT SELECT, INSERT, UPDATE, DELETE ON dm.conversation_pins TO :"runtime_role";
-- Named for review: the conversation-wide message pins of 0064 (covered above too).
GRANT SELECT, INSERT, UPDATE, DELETE ON dm.message_pins TO :"runtime_role";
-- Historical Hook sources remain owner-readable for retention and audit, but
-- the API/worker role has no product path that may read or mutate them.
REVOKE ALL PRIVILEGES ON TABLE dm.system_events FROM :"runtime_role";
GRANT SELECT ON TABLE public._sqlx_migrations TO :"runtime_role";

ALTER DEFAULT PRIVILEGES IN SCHEMA dm
    GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO :"runtime_role";
ALTER DEFAULT PRIVILEGES IN SCHEMA dm_private
    REVOKE EXECUTE ON FUNCTIONS FROM PUBLIC;

-- Only the coordinated cutover operator may retire or remap identities.
REVOKE INSERT, UPDATE, DELETE ON dm.accounts_uuid128_map FROM :"runtime_role";
