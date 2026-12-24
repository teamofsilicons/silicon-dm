//! Typed commands for the local CLI relay. This module does not persist state.
use crate::{Client, GifList, Result, models::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

/// Public DM operations accepted by the local daemon, without auth secrets.
/// Mutations include their retry key in the command so crash recovery preserves it.
/// `for` names one of the custodian's Silicons where the service allows it.
///
/// A spoken message travels as `send_spoken_message` (or `edit_spoken_message`), never as
/// `send_message` with `speech`: a relay from before DM 0.17 cannot parse those operations,
/// so it leaves them queued for the newer relay that replaces it, instead of sending the
/// message without its speech. [`Operation::send_message`] picks the right one.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Operation {
    CreateChatInvitation {
        to: String,
        with: Option<String>,
        idempotency_key: String,
    },
    ListChatInvitations,
    GetChatInvitation {
        id: uuid::Uuid,
    },
    AcceptChatInvitation {
        id: uuid::Uuid,
        idempotency_key: String,
    },
    DeclineChatInvitation {
        id: uuid::Uuid,
        idempotency_key: String,
    },
    Me,
    Delivery,
    ListGroups {
        #[serde(default)]
        page: PageRequest,
    },
    GetGroup {
        group_id: String,
    },
    CreateGroup {
        group: GroupCreate,
        idempotency_key: String,
    },
    UpdateGroup {
        group_id: String,
        settings: GroupSettings,
        version: i64,
        idempotency_key: String,
    },
    InviteGroupMembers {
        group_id: String,
        member_ids: Vec<String>,
        idempotency_key: String,
    },
    RemoveGroupMembers {
        group_id: String,
        member_ids: Vec<String>,
        idempotency_key: String,
    },
    AddGroupOwners {
        group_id: String,
        member_ids: Vec<String>,
        idempotency_key: String,
    },
    RemoveGroupOwners {
        group_id: String,
        member_ids: Vec<String>,
        idempotency_key: String,
    },
    ListInvitations {
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    AcceptInvitation {
        group_id: String,
    },
    DeclineInvitation {
        group_id: String,
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    LeaveGroup {
        group_id: String,
    },
    GetAllowList {
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    Allow {
        account_ids: Vec<String>,
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    Disallow {
        account_ids: Vec<String>,
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    ListConversations {
        #[serde(default)]
        page: PageRequest,
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    CreateConversation {
        participant_ids: Vec<String>,
        idempotency_key: String,
    },
    /// One conversation's summary (DM 0.17).
    GetConversation {
        conversation_id: String,
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    ListMessages {
        conversation_id: String,
        #[serde(default)]
        page: PageRequest,
        #[serde(default)]
        include_bundled_members: bool,
    },
    ListPinnedMessages {
        conversation_id: String,
        #[serde(default)]
        page: PageRequest,
    },
    GetMessage {
        conversation_id: String,
        message_id: String,
    },
    SendMessage {
        conversation_id: String,
        message: MessageCreate,
        idempotency_key: String,
    },
    EditMessage {
        conversation_id: String,
        message_id: String,
        message: MessageCreate,
        idempotency_key: String,
    },
    DeleteMessage {
        conversation_id: String,
        message_id: String,
        idempotency_key: String,
    },
    PinMessage {
        conversation_id: String,
        message_id: String,
        idempotency_key: String,
    },
    UnpinMessage {
        conversation_id: String,
        message_id: String,
        idempotency_key: String,
    },
    Receipt {
        conversation_id: String,
        message_id: String,
        status: ReceiptStatus,
        device_id: String,
    },
    GetDraft {
        conversation_id: String,
    },
    PutDraft {
        conversation_id: String,
        draft: DraftInput,
        version: i64,
    },
    DeleteDraft {
        conversation_id: String,
    },
    CreateBundle {
        conversation_id: String,
        bundle: BundleCreate,
        idempotency_key: String,
    },
    GetBundle {
        conversation_id: String,
        bundle_id: String,
    },
    GetPresence {
        actor_id: String,
    },
    /// [`Operation::GetPresence`] with one conversation's activity (`conversation_id`), or as
    /// a Silicon its custodian looks after sees it (`for`): DM 0.17. A relay before it cannot
    /// parse this operation, so it waits for the newer relay instead of answering without them.
    GetScopedPresence {
        actor_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        conversation_id: Option<String>,
        #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
        for_account: Option<String>,
    },
    /// Transient activity renews the local daemon's account-owned HTTP device lease.
    SetPresence {
        activity: Option<Activity>,
    },
    /// [`Operation::SetPresence`] about one conversation (DM 0.17): only accounts in it see
    /// the activity. A relay before it cannot parse this operation, so it waits for the newer
    /// relay instead of saying the activity about no conversation.
    SetScopedPresence {
        activity: Option<Activity>,
        conversation_id: String,
    },
    TrendingGifs,
    SearchGifs {
        query: String,
    },
    RecentGifs,
    /// A message with `speech` (DM 0.17).
    SendSpokenMessage {
        conversation_id: String,
        message: MessageCreate,
        idempotency_key: String,
    },
    /// An edit whose content has `speech` (DM 0.17).
    EditSpokenMessage {
        conversation_id: String,
        message_id: String,
        message: MessageCreate,
        idempotency_key: String,
    },
    /// A message with a voice note, a GIF, attachment details or metadata (DM 0.17). Relays
    /// before it flattened those parts to links and dropped metadata; they cannot read this
    /// operation, so it waits for a newer relay instead.
    SendRichMessage {
        conversation_id: String,
        message: MessageCreate,
        idempotency_key: String,
    },
    /// An edit whose content has a voice note, a GIF, attachment details or metadata (DM 0.17).
    EditRichMessage {
        conversation_id: String,
        message_id: String,
        message: MessageCreate,
        idempotency_key: String,
    },
    /// Marks every message from others up to `up_to` (inclusive) read or delivered.
    ReceiptsUpTo {
        conversation_id: String,
        up_to: String,
        status: ReceiptStatus,
    },
    ListVoices,
    /// `account`: a `c:`/`si:` id or uuid.
    GetVoice {
        account: String,
    },
    SetVoice {
        account: String,
        voice: String,
        idempotency_key: String,
    },
    ResetVoice {
        account: String,
    },
    /// Adds a reaction (DM 0.18): one Unicode emoji, or a custom emoji's `:name:` (with the
    /// picture `image_url` of one seen, else from the account's own collection).
    React {
        conversation_id: String,
        message_id: String,
        emoji: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image_url: Option<String>,
        /// Make it the account's only reaction on the message.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        replace: bool,
    },
    /// Takes a reaction off (DM 0.18).
    Unreact {
        conversation_id: String,
        message_id: String,
        emoji: String,
    },
    /// The account's custom emoji (DM 0.18).
    ListCustomEmoji,
    /// Adds a custom emoji, or saves one seen (DM 0.18); a taken name gets a number.
    AddCustomEmoji {
        name: String,
        image_url: String,
    },
    /// Takes a custom emoji out of the account's collection (DM 0.18).
    RemoveCustomEmoji {
        name: String,
    },
    /// A message that is a sticker (DM 0.19). Relays before it do not know the field and
    /// would send the message without it; they cannot read this operation, so it waits for a
    /// newer relay instead.
    SendStickerMessage {
        conversation_id: String,
        message: MessageCreate,
        idempotency_key: String,
    },
    /// The sticker packs the account has added (DM 0.19).
    ListStickerPacks,
    /// A page of the sticker store, or of the packs the account made.
    ListStickerStore {
        query: Option<String>,
        mine: bool,
        limit: u32,
        offset: u64,
    },
    GetStickerPack {
        pack_id: String,
    },
    AddStickerPack {
        pack_id: String,
    },
    RemoveStickerPack {
        pack_id: String,
    },
    CreateStickerPack {
        name: String,
        description: Option<String>,
        published: bool,
        stickers: Vec<StickerInput>,
        idempotency_key: String,
    },
    UpdateStickerPack {
        pack_id: String,
        name: Option<String>,
        description: Option<String>,
        published: Option<bool>,
    },
    DeleteStickerPack {
        pack_id: String,
    },
    AddSticker {
        pack_id: String,
        sticker: StickerInput,
    },
    RemoveSticker {
        pack_id: String,
        sticker_id: String,
    },
}
impl Operation {
    /// The operation that sends `message`: `send_sticker_message` when it is a sticker
    /// (DM 0.19), `send_spoken_message` when it has speech,
    /// `send_rich_message` when it has other parts of DM 0.17
    /// ([`MessageCreate::needs_dm_0_17`]), else `send_message`.
    pub fn send_message(
        conversation_id: impl Into<String>,
        message: MessageCreate,
        idempotency_key: impl Into<String>,
    ) -> Self {
        let (conversation_id, idempotency_key) = (conversation_id.into(), idempotency_key.into());
        if message.sticker.is_some() {
            Self::SendStickerMessage {
                conversation_id,
                message,
                idempotency_key,
            }
        } else if message.speech.is_some() {
            Self::SendSpokenMessage {
                conversation_id,
                message,
                idempotency_key,
            }
        } else if message.needs_dm_0_17() {
            Self::SendRichMessage {
                conversation_id,
                message,
                idempotency_key,
            }
        } else {
            Self::SendMessage {
                conversation_id,
                message,
                idempotency_key,
            }
        }
    }
    /// The operation that edits a message to `message`: `edit_spoken_message` when the new
    /// content has speech, `edit_rich_message` when it has other parts of DM 0.17, else
    /// `edit_message`.
    pub fn edit_message(
        conversation_id: impl Into<String>,
        message_id: impl Into<String>,
        message: MessageCreate,
        idempotency_key: impl Into<String>,
    ) -> Self {
        let (conversation_id, message_id, idempotency_key) = (
            conversation_id.into(),
            message_id.into(),
            idempotency_key.into(),
        );
        if message.speech.is_some() {
            Self::EditSpokenMessage {
                conversation_id,
                message_id,
                message,
                idempotency_key,
            }
        } else if message.needs_dm_0_17() {
            Self::EditRichMessage {
                conversation_id,
                message_id,
                message,
                idempotency_key,
            }
        } else {
            Self::EditMessage {
                conversation_id,
                message_id,
                message,
                idempotency_key,
            }
        }
    }
    /// Whether execution changes backend state (presence is transient).
    pub fn is_mutation(&self) -> bool {
        matches!(
            self,
            Self::SendSpokenMessage { .. }
                | Self::EditSpokenMessage { .. }
                | Self::SendRichMessage { .. }
                | Self::EditRichMessage { .. }
                | Self::ReceiptsUpTo { .. }
                | Self::React { .. }
                | Self::Unreact { .. }
                | Self::AddCustomEmoji { .. }
                | Self::RemoveCustomEmoji { .. }
                | Self::SendStickerMessage { .. }
                | Self::AddStickerPack { .. }
                | Self::RemoveStickerPack { .. }
                | Self::CreateStickerPack { .. }
                | Self::UpdateStickerPack { .. }
                | Self::DeleteStickerPack { .. }
                | Self::AddSticker { .. }
                | Self::RemoveSticker { .. }
                | Self::SetVoice { .. }
                | Self::ResetVoice { .. }
                | Self::CreateGroup { .. }
                | Self::CreateChatInvitation { .. }
                | Self::AcceptChatInvitation { .. }
                | Self::DeclineChatInvitation { .. }
                | Self::UpdateGroup { .. }
                | Self::InviteGroupMembers { .. }
                | Self::RemoveGroupMembers { .. }
                | Self::AddGroupOwners { .. }
                | Self::RemoveGroupOwners { .. }
                | Self::AcceptInvitation { .. }
                | Self::DeclineInvitation { .. }
                | Self::LeaveGroup { .. }
                | Self::Allow { .. }
                | Self::Disallow { .. }
                | Self::CreateConversation { .. }
                | Self::SendMessage { .. }
                | Self::EditMessage { .. }
                | Self::DeleteMessage { .. }
                | Self::PinMessage { .. }
                | Self::UnpinMessage { .. }
                | Self::Receipt { .. }
                | Self::PutDraft { .. }
                | Self::DeleteDraft { .. }
                | Self::CreateBundle { .. }
                | Self::SetPresence { .. }
                | Self::SetScopedPresence { .. }
        )
    }
    /// Whether this is a presence change: transient, so never replayed after a failure.
    pub fn is_presence_change(&self) -> bool {
        matches!(
            self,
            Self::SetPresence { .. } | Self::SetScopedPresence { .. }
        )
    }
    /// Executes a command with the caller's stable HTTP presence device identity.
    pub async fn execute_with_device(&self, client: &Client, device_id: &str) -> Result<Value> {
        match self {
            Self::SetPresence { activity } => Ok(serde_json::to_value(
                client.renew_presence(device_id, *activity).await?,
            )?),
            Self::SetScopedPresence {
                activity,
                conversation_id,
            } => Ok(serde_json::to_value(
                client
                    .renew_presence_in(device_id, *activity, Some(conversation_id))
                    .await?,
            )?),
            _ => self.execute(client).await,
        }
    }
    /// Calls only the public DM client. Presence writes additionally need a device ID.
    pub async fn execute(&self, client: &Client) -> Result<Value> {
        Ok(match self {
            Self::CreateChatInvitation {
                to,
                with,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .invite_to_chat(to, with.as_deref(), idempotency_key)
                    .await?,
            )?,
            Self::ListChatInvitations => serde_json::to_value(client.chat_invitations().await?)?,
            Self::GetChatInvitation { id } => {
                serde_json::to_value(client.chat_invitation(*id).await?)?
            }
            Self::AcceptChatInvitation {
                id,
                idempotency_key,
            } => serde_json::to_value(client.accept_chat_invitation(*id, idempotency_key).await?)?,
            Self::DeclineChatInvitation {
                id,
                idempotency_key,
            } => serde_json::to_value(client.decline_chat_invitation(*id, idempotency_key).await?)?,
            Self::ListGroups { page } => serde_json::to_value(client.groups(page).await?)?,
            Self::GetGroup { group_id } => serde_json::to_value(client.group(group_id).await?)?,
            Self::CreateGroup {
                group,
                idempotency_key,
            } => serde_json::to_value(client.create_group(group, idempotency_key).await?)?,
            Self::UpdateGroup {
                group_id,
                settings,
                version,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .update_group(group_id, settings, *version, idempotency_key)
                    .await?,
            )?,
            Self::InviteGroupMembers {
                group_id,
                member_ids,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .invite_group_members(group_id, member_ids, idempotency_key)
                    .await?,
            )?,
            Self::RemoveGroupMembers {
                group_id,
                member_ids,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .remove_group_members(group_id, member_ids, idempotency_key)
                    .await?,
            )?,
            Self::AddGroupOwners {
                group_id,
                member_ids,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .add_group_owners(group_id, member_ids, idempotency_key)
                    .await?,
            )?,
            Self::RemoveGroupOwners {
                group_id,
                member_ids,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .remove_group_owners(group_id, member_ids, idempotency_key)
                    .await?,
            )?,
            Self::ListInvitations { for_account } => {
                serde_json::to_value(client.invitations(for_account.as_deref()).await?)?
            }
            Self::AcceptInvitation { group_id } => {
                serde_json::to_value(client.accept_invitation(group_id).await?)?
            }
            Self::DeclineInvitation {
                group_id,
                for_account,
            } => {
                client
                    .decline_invitation(group_id, for_account.as_deref())
                    .await?;
                json!({"declined":true,"group_id":group_id})
            }
            Self::LeaveGroup { group_id } => {
                client.leave_group(group_id).await?;
                json!({"left":true,"group_id":group_id})
            }
            Self::GetAllowList { for_account } => {
                serde_json::to_value(client.allow_list(for_account.as_deref()).await?)?
            }
            Self::Allow {
                account_ids,
                for_account,
            } => serde_json::to_value(client.allow(account_ids, for_account.as_deref()).await?)?,
            Self::Disallow {
                account_ids,
                for_account,
            } => serde_json::to_value(client.disallow(account_ids, for_account.as_deref()).await?)?,
            Self::Me => serde_json::to_value(client.me().await?)?,
            Self::Delivery => serde_json::to_value(client.delivery().await?)?,
            Self::ListConversations { page, for_account } => serde_json::to_value(
                client
                    .conversations_for(page, for_account.as_deref())
                    .await?,
            )?,
            Self::CreateConversation {
                participant_ids,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .create_conversation(participant_ids, idempotency_key)
                    .await?,
            )?,
            Self::GetConversation {
                conversation_id,
                for_account,
            } => serde_json::to_value(
                client
                    .conversation(conversation_id, for_account.as_deref())
                    .await?,
            )?,
            Self::ListMessages {
                conversation_id,
                page,
                include_bundled_members,
            } => serde_json::to_value(
                client
                    .messages(conversation_id, page, *include_bundled_members)
                    .await?,
            )?,
            Self::ListPinnedMessages {
                conversation_id,
                page,
            } => serde_json::to_value(client.pinned_messages(conversation_id, page).await?)?,
            Self::GetMessage {
                conversation_id,
                message_id,
            } => serde_json::to_value(client.message(conversation_id, message_id).await?)?,
            Self::SendMessage {
                conversation_id,
                message,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .send_message(conversation_id, message, idempotency_key)
                    .await?,
            )?,
            Self::EditMessage {
                conversation_id,
                message_id,
                message,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .edit_message(conversation_id, message_id, message, idempotency_key)
                    .await?,
            )?,
            Self::DeleteMessage {
                conversation_id,
                message_id,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .delete_message(conversation_id, message_id, idempotency_key)
                    .await?,
            )?,
            Self::PinMessage {
                conversation_id,
                message_id,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .pin_message(conversation_id, message_id, idempotency_key)
                    .await?,
            )?,
            Self::UnpinMessage {
                conversation_id,
                message_id,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .unpin_message(conversation_id, message_id, idempotency_key)
                    .await?,
            )?,
            Self::Receipt {
                conversation_id,
                message_id,
                status,
                device_id,
            } => serde_json::to_value(
                client
                    .record_receipt(conversation_id, message_id, *status, device_id)
                    .await?,
            )?,
            Self::GetDraft { conversation_id } => {
                serde_json::to_value(client.draft(conversation_id).await?)?
            }
            Self::PutDraft {
                conversation_id,
                draft,
                version,
            } => serde_json::to_value(client.put_draft(conversation_id, draft, *version).await?)?,
            Self::DeleteDraft { conversation_id } => {
                client.delete_draft(conversation_id).await?;
                json!({"deleted":true})
            }
            Self::CreateBundle {
                conversation_id,
                bundle,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .create_bundle(conversation_id, bundle, idempotency_key)
                    .await?,
            )?,
            Self::GetBundle {
                conversation_id,
                bundle_id,
            } => serde_json::to_value(client.bundle(conversation_id, bundle_id).await?)?,
            Self::GetPresence { actor_id } => {
                serde_json::to_value(client.presence(actor_id).await?)?
            }
            Self::GetScopedPresence {
                actor_id,
                conversation_id,
                for_account,
            } => serde_json::to_value(
                client
                    .presence_in(actor_id, conversation_id.as_deref(), for_account.as_deref())
                    .await?,
            )?,
            Self::SetPresence { .. } | Self::SetScopedPresence { .. } => {
                return Err(crate::Error::Configuration(
                    "presence changes require execute_with_device() or Client::renew_presence() with a stable device ID".into(),
                ));
            }
            Self::TrendingGifs => serde_json::to_value(client.gifs(GifList::Trending).await?)?,
            Self::SearchGifs { query } => {
                serde_json::to_value(client.gifs(GifList::Search(query)).await?)?
            }
            Self::RecentGifs => serde_json::to_value(client.gifs(GifList::Recent).await?)?,
            Self::SendSpokenMessage {
                conversation_id,
                message,
                idempotency_key,
            }
            | Self::SendRichMessage {
                conversation_id,
                message,
                idempotency_key,
            }
            | Self::SendStickerMessage {
                conversation_id,
                message,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .send_message(conversation_id, message, idempotency_key)
                    .await?,
            )?,
            Self::EditSpokenMessage {
                conversation_id,
                message_id,
                message,
                idempotency_key,
            }
            | Self::EditRichMessage {
                conversation_id,
                message_id,
                message,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .edit_message(conversation_id, message_id, message, idempotency_key)
                    .await?,
            )?,
            Self::ReceiptsUpTo {
                conversation_id,
                up_to,
                status,
            } => serde_json::to_value(
                client
                    .receipts_up_to(conversation_id, up_to, *status)
                    .await?,
            )?,
            Self::ListVoices => serde_json::to_value(client.voices().await?)?,
            Self::GetVoice { account } => serde_json::to_value(client.voice(account).await?)?,
            Self::SetVoice {
                account,
                voice,
                idempotency_key,
            } => serde_json::to_value(client.set_voice(account, voice, idempotency_key).await?)?,
            Self::ResetVoice { account } => {
                serde_json::to_value(client.reset_voice(account).await?)?
            }
            Self::React {
                conversation_id,
                message_id,
                emoji,
                image_url,
                replace,
            } => serde_json::to_value(
                client
                    .react(
                        conversation_id,
                        message_id,
                        emoji,
                        image_url.as_deref(),
                        *replace,
                    )
                    .await?,
            )?,
            Self::Unreact {
                conversation_id,
                message_id,
                emoji,
            } => serde_json::to_value(client.unreact(conversation_id, message_id, emoji).await?)?,
            Self::ListCustomEmoji => serde_json::to_value(client.custom_emojis().await?)?,
            Self::AddCustomEmoji { name, image_url } => {
                serde_json::to_value(client.add_custom_emoji(name, image_url).await?)?
            }
            Self::RemoveCustomEmoji { name } => {
                client.remove_custom_emoji(name).await?;
                json!({"removed": true, "name": name.trim_matches(':')})
            }
            Self::ListStickerPacks => serde_json::to_value(client.sticker_packs().await?)?,
            Self::ListStickerStore {
                query,
                mine,
                limit,
                offset,
            } => serde_json::to_value(
                client
                    .sticker_store(query.as_deref(), *mine, *limit, *offset)
                    .await?,
            )?,
            Self::GetStickerPack { pack_id } => {
                serde_json::to_value(client.sticker_pack(pack_id).await?)?
            }
            Self::AddStickerPack { pack_id } => {
                serde_json::to_value(client.add_sticker_pack(pack_id).await?)?
            }
            Self::RemoveStickerPack { pack_id } => {
                client.remove_sticker_pack(pack_id).await?;
                json!({"removed": true, "pack_id": pack_id})
            }
            Self::CreateStickerPack {
                name,
                description,
                published,
                stickers,
                idempotency_key,
            } => serde_json::to_value(
                client
                    .create_sticker_pack(
                        name,
                        description.as_deref(),
                        *published,
                        stickers,
                        idempotency_key,
                    )
                    .await?,
            )?,
            Self::UpdateStickerPack {
                pack_id,
                name,
                description,
                published,
            } => serde_json::to_value(
                client
                    .update_sticker_pack(
                        pack_id,
                        name.as_deref(),
                        description.as_deref(),
                        *published,
                    )
                    .await?,
            )?,
            Self::DeleteStickerPack { pack_id } => {
                client.delete_sticker_pack(pack_id).await?;
                json!({"deleted": true, "pack_id": pack_id})
            }
            Self::AddSticker { pack_id, sticker } => {
                serde_json::to_value(client.add_sticker(pack_id, sticker).await?)?
            }
            Self::RemoveSticker {
                pack_id,
                sticker_id,
            } => serde_json::to_value(client.remove_sticker(pack_id, sticker_id).await?)?,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RelayRequest {
    pub request_id: Uuid,
    /// Local profile name (see `dm profiles list`).
    pub profile: String,
    /// Retired with test environments. Requests that name one are refused instead of
    /// running against the signed-in account; requests queued by older releases carry null.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub testing_environment_id: Option<Uuid>,
    /// Retired with test environments; ignored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub testing_generation: Option<i64>,
    pub request: Operation,
}
impl RelayRequest {
    pub fn new(profile: impl Into<String>, request: Operation) -> Self {
        Self {
            request_id: Uuid::new_v4(),
            profile: profile.into(),
            testing_environment_id: None,
            testing_generation: None,
            request,
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RelayAcknowledgement {
    pub acknowledged: bool,
    pub request_id: Uuid,
    /// Exact original JSON supplied to the local relay.
    pub request: Value,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RelayResult {
    pub request_id: Uuid,
    pub state: String,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<Value>,
    pub request: Value,
}
/// Lightweight progress information; the exact request and response remain in
/// [`RelayResult`] and need only be fetched after waiting finishes.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RelayRequestStatus {
    pub request_id: Uuid,
    pub state: String,
}
/// Loopback-only HTTP relay client; its bearer is a local credential of this DM home, never
/// a DM access token.
#[derive(Clone)]
pub struct RelayClient {
    http: reqwest::Client,
    base: url::Url,
    token: String,
}
impl RelayClient {
    pub fn new(base: &str, token: impl Into<String>) -> Result<Self> {
        let base = url::Url::parse(base).map_err(|e| crate::Error::Configuration(e.to_string()))?;
        crate::validate_endpoint(&base)?;
        if !matches!(
            base.host_str(),
            Some("127.0.0.1" | "localhost" | "dm.localhost" | "[::1]" | "::1")
        ) {
            return Err(crate::Error::Configuration(
                "relay must use a loopback URL".into(),
            ));
        }
        Ok(Self {
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(15))
                .no_proxy()
                .build()?,
            base,
            token: token.into(),
        })
    }
    pub async fn submit(&self, request: &RelayRequest) -> Result<RelayAcknowledgement> {
        self.submit_json(&crate::Envelope::new("request", request))
            .await
    }
    /// Preserves unknown JSON properties when acknowledging the caller's exact request.
    pub async fn submit_value(&self, request: &Value) -> Result<RelayAcknowledgement> {
        self.submit_json(request).await
    }
    async fn submit_json<T: Serialize + ?Sized>(
        &self,
        request: &T,
    ) -> Result<RelayAcknowledgement> {
        let url = self
            .base
            .join("requests")
            .map_err(|e| crate::Error::Configuration(e.to_string()))?;
        Ok(crate::checked(
            self.http
                .post(url)
                .bearer_auth(&self.token)
                .json(request)
                .send()
                .await?,
        )
        .await?
        .json::<crate::Envelope<RelayAcknowledgement>>()
        .await?
        .data)
    }
    pub async fn result(&self, id: Uuid) -> Result<RelayResult> {
        let url = self
            .base
            .join(&format!("requests/{id}"))
            .map_err(|e| crate::Error::Configuration(e.to_string()))?;
        Ok(
            crate::checked(self.http.get(url).bearer_auth(&self.token).send().await?)
                .await?
                .json::<crate::Envelope<RelayResult>>()
                .await?
                .data,
        )
    }
    /// Reads progress without transferring the queued request or result body.
    /// Daemons released before this route existed return HTTP 404; callers can
    /// fall back to [`Self::result`] for those installations.
    pub async fn request_status(&self, id: Uuid) -> Result<RelayRequestStatus> {
        let url = self
            .base
            .join(&format!("requests/{id}/status"))
            .map_err(|e| crate::Error::Configuration(e.to_string()))?;
        Ok(
            crate::checked(self.http.get(url).bearer_auth(&self.token).send().await?)
                .await?
                .json::<crate::Envelope<RelayRequestStatus>>()
                .await?
                .data,
        )
    }
    pub async fn status(&self) -> Result<Value> {
        let url = self
            .base
            .join("status")
            .map_err(|e| crate::Error::Configuration(e.to_string()))?;
        Ok(
            crate::checked(self.http.get(url).bearer_auth(&self.token).send().await?)
                .await?
                .json::<crate::Envelope<Value>>()
                .await?
                .data,
        )
    }
    pub async fn stop(&self) -> Result<()> {
        let url = self
            .base
            .join("shutdown")
            .map_err(|e| crate::Error::Configuration(e.to_string()))?;
        crate::checked(self.http.post(url).bearer_auth(&self.token).send().await?).await?;
        Ok(())
    }
    /// Asks the shared relay to serve a DM home; requires the relay's own token
    /// from its private host record. Returns that home's status.
    pub async fn attach(&self, directory: &std::path::Path) -> Result<Value> {
        let url = self
            .base
            .join("homes")
            .map_err(|e| crate::Error::Configuration(e.to_string()))?;
        let body = crate::Envelope::new("attach", json!({ "directory": directory }));
        Ok(crate::checked(
            self.http
                .post(url)
                .bearer_auth(&self.token)
                .json(&body)
                .send()
                .await?,
        )
        .await?
        .json::<crate::Envelope<Value>>()
        .await?
        .data)
    }
}
