-- Who may change a group's name, description and picture, and who may invite: everyone in it, or
-- its owners (plus, for inviting, members the owners chose). Every group lets everyone, the ones
-- that already exist included (they were owners only before), until an owner narrows it.
ALTER TABLE dm.groups ADD COLUMN permissions jsonb NOT NULL
    DEFAULT '{"name":"everyone","description":"everyone","picture":"everyone","invite":"everyone","invite_members":[]}';
ALTER TABLE dm.conversation_events DROP CONSTRAINT conversation_events_change;
ALTER TABLE dm.conversation_events ADD CONSTRAINT conversation_events_change CHECK (change IN (
    'created', 'invited', 'added', 'invitation_accepted', 'invitation_declined',
    'invitation_cancelled', 'left', 'removed', 'renamed', 'description_changed',
    'picture_changed', 'permissions_changed', 'members_changed', 'owners_changed', 'read'
));
