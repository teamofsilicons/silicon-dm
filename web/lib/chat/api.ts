/**
 * Typed calls to the DM service from the browser, one function per route the website uses (openapi.yaml, plus the
 * 0.17 additions in the build spec §4). They go to the service itself, or through this site's API proxy (`serviceFetch`
 * in lib/client/api.ts: `/api` + the service's own path, so `/api/v1/me` is fetched at `/api/api/v1/me`), unwrap the `{type, data}`
 * envelope, and throw ApiError with the service's code, message and hint.
 *
 * `view` is a custodian's read-only view of one of their Silicons (`?for=si:x`); the service refuses writes in it.
 */
import { ApiError, errorFromResponse, networkError } from "@/lib/errors";
import { request, seg, serviceFetch, type QueryValue, type RequestOptions } from "@/lib/client/api";
import { markSignedOut } from "@/lib/client/session";
import type {
  AccountVoice,
  ChatInvitation,
  Activity,
  CustomEmoji,
  BundleDetail,
  ConversationSummary,
  Draft,
  DraftInput,
  Gif,
  GroupDetails,
  GroupPermissions,
  Invitation,
  Me,
  Message,
  MessageCreate,
  Page,
  Presence,
  PresenceLease,
  ReceiptsResult,
  StickerPack,
  StickerPackPage,
  SyncPage,
  VoiceCatalog,
} from "./types";

/** DM's HTTP contract; the service answers 406 to any other explicit version. */
export const DM_CONTRACT = "4";
const HEADERS = { "x-dm-contract-version": DM_CONTRACT };

interface Envelope<T> {
  type: string;
  data: T;
}

type CallOptions = Omit<RequestOptions, "query"> & { query?: Record<string, QueryValue> };

/** One call to the service, returning the envelope's `data` (null for 204). */
export async function dm<T>(path: string, options: CallOptions = {}): Promise<T> {
  const reply = await request<Envelope<T> | null>(path, { ...options, headers: { ...HEADERS, ...options.headers } });
  return (reply?.data ?? null) as T;
}

const conversationPath = (address: string) => `/api/v1/conversations/${seg(address)}`;
const messagePath = (address: string, code: string) => `${conversationPath(address)}/messages/${seg(code)}`;
const forQuery = (view?: string | null) => (view ? { for: view } : undefined);

/* Accounts ---------------------------------------------------------------------------------------------------------- */

export const getMe = (signal?: AbortSignal) => dm<Me>("/api/v1/me", { signal });

export function inviteToChat(to: string, withAccount: string, idempotencyKey: string) {
  return dm<ChatInvitation>("/api/v1/chat-invitations", {
    method: "POST", body: { type: "chat_invitation.create", data: { to, with: withAccount } }, idempotencyKey,
  });
}
export const listChatInvitations = (signal?: AbortSignal) => dm<{ items: ChatInvitation[] }>("/api/v1/chat-invitations", { signal });
export const getChatInvitation = (id: string, signal?: AbortSignal) => dm<ChatInvitation>(`/api/v1/chat-invitations/${seg(id)}`, { signal });
export function answerChatInvitation(id: string, answer: "accept" | "decline") {
  return dm<ChatInvitation>(`/api/v1/chat-invitations/${seg(id)}/${answer}`, {
    method: "POST", body: { type: `chat_invitation.${answer}`, data: {} }, idempotencyKey: `chat-invitation:${id}:${answer}`,
  });
}

/* Conversations ----------------------------------------------------------------------------------------------------- */

export function listConversations(options: { view?: string | null; cursor?: string | null; limit?: number; pinned?: boolean; signal?: AbortSignal } = {}) {
  return dm<Page<ConversationSummary>>("/api/v1/conversations", {
    query: { limit: options.limit ?? 50, cursor: options.cursor ?? undefined, for: options.view ?? undefined, pinned: options.pinned || undefined },
    signal: options.signal,
  });
}

/** Lists only the conversations pinned by the listed account. */
export function listPinnedConversations(options: { view?: string | null; cursor?: string | null; limit?: number; signal?: AbortSignal } = {}) {
  return dm<Page<ConversationSummary>>("/api/v1/conversations", {
    query: { limit: options.limit ?? 50, cursor: options.cursor ?? undefined, for: options.view ?? undefined, pinned: true },
    signal: options.signal,
  });
}

/** Pins or unpins one conversation for this account. */
export function setConversationPinned(address: string, pinned: boolean, idempotencyKey: string | true = true) {
  return dm<ConversationSummary>(`${conversationPath(address)}/pin`, { method: pinned ? "PUT" : "DELETE", idempotencyKey });
}

/** Starts (or finds) the one conversation of exactly these accounts and you. */
export function createConversation(participantIds: string[], idempotencyKey: string | true = true) {
  return dm<ConversationSummary>("/api/v1/conversations", {
    method: "POST",
    body: { type: "create_conversation", data: { participant_ids: participantIds } },
    idempotencyKey,
  });
}

/**
 * One conversation by address. The service lists conversations and has a GET for groups; a newer one also answers
 * GET /api/v1/conversations/{address} (spec §4.5). This tries that first and falls back to the group route, or to
 * paging the list, so it works against either.
 */
export async function getConversation(address: string, options: { view?: string | null; signal?: AbortSignal; pages?: number } = {}): Promise<ConversationSummary> {
  try {
    const found = await dm<ConversationSummary>(conversationPath(address), { query: forQuery(options.view), signal: options.signal });
    if (found && Array.isArray(found.participants)) return found;
  } catch (error) {
    // 404/405: an older service without the route (or no such conversation); 403 is a real answer.
    if (!ApiError.is(error) || (error.status !== 404 && error.status !== 405)) throw error;
  }
  if (address.startsWith("g:")) return getGroup(address, { view: options.view, signal: options.signal });
  let cursor: string | null = null;
  for (let page = 0; page < (options.pages ?? 10); page++) {
    const result: Page<ConversationSummary> = await listConversations({ view: options.view, cursor, limit: 100, signal: options.signal });
    const match = result.items.find(item => item.id === address || item.supersedes?.includes(address));
    if (match) return match;
    if (!result.next_cursor) break;
    cursor = result.next_cursor;
  }
  throw new ApiError({
    status: 404,
    code: "conversation_not_found",
    message: `No conversation ${address} is visible to this account${options.view ? ` while viewing as ${options.view}` : ""}.`,
    hint: "Check the address (c:ada::si:scout, g:name), or start the conversation with New.",
  });
}

/* Messages ---------------------------------------------------------------------------------------------------------- */

export function listMessages(address: string, options: { view?: string | null; cursor?: string | null; limit?: number; signal?: AbortSignal } = {}) {
  return dm<Page<Message>>(`${conversationPath(address)}/messages`, {
    query: { limit: options.limit ?? 50, cursor: options.cursor ?? undefined, for: options.view ?? undefined },
    signal: options.signal,
  });
}

/** Searches visible messages, attachments and links. */
export function searchMessages(query: string, options: { conversation?: string | null; cursor?: string | null; limit?: number; signal?: AbortSignal } = {}) {
  return dm<Page<Message>>("/api/v1/search", {
    query: { q: query, conversation: options.conversation ?? undefined, cursor: options.cursor ?? undefined, limit: options.limit ?? 50 },
    signal: options.signal,
  });
}

/** Lists media messages in a conversation. `all` includes files, audio, GIFs, stickers and links. */
export function listMedia(address: string, kind: "all" | "files" | "audio" | "links" = "all", options: { cursor?: string | null; limit?: number; signal?: AbortSignal } = {}) {
  return dm<Page<Message>>(`${conversationPath(address)}/media`, {
    query: { kind, cursor: options.cursor ?? undefined, limit: options.limit ?? 50 },
    signal: options.signal,
  });
}

/** Lists the messages currently pinned in a conversation, newest pin first. */
export function listPinnedMessages(address: string, options: { view?: string | null; cursor?: string | null; limit?: number; signal?: AbortSignal } = {}) {
  return dm<Page<Message>>(`${conversationPath(address)}/pinned-messages`, {
    query: { cursor: options.cursor ?? undefined, limit: options.limit ?? 50, for: options.view ?? undefined },
    signal: options.signal,
  });
}

/** Pins or unpins one message for every participant in its conversation. */
export function setMessagePinned(address: string, code: string, pinned: boolean, idempotencyKey: string | true = true) {
  return dm<Message>(`${messagePath(address, code)}/pin`, { method: pinned ? "PUT" : "DELETE", idempotencyKey });
}

export const getMessage = (address: string, code: string, options: { view?: string | null; signal?: AbortSignal } = {}) =>
  dm<Message>(messagePath(address, code), { query: forQuery(options.view), signal: options.signal });

/** Sends a message. The same Idempotency-Key on a retry returns the original message instead of a second one. */
export const sendMessage = (address: string, body: MessageCreate, idempotencyKey: string, signal?: AbortSignal) =>
  dm<Message>(`${conversationPath(address)}/messages`, { method: "POST", body: { type: "message.create", data: body }, idempotencyKey, signal });

/** Replaces your message's content (the previous content goes to its history). Send the complete content. */
export const editMessage = (address: string, code: string, body: MessageCreate, idempotencyKey: string | true = true) =>
  dm<Message>(messagePath(address, code), { method: "PATCH", body: { type: "message.updated", data: body }, idempotencyKey });

/**
 * Turns a message into a tombstone: yours, or a Silicon's you look after. `view` is the Silicon whose conversation a
 * custodian reads (`?for=si:x`): sent, so the service's refusals name that Silicon.
 */
export const deleteMessage = (address: string, code: string, idempotencyKey: string | true = true, view?: string | null) =>
  dm<Message>(messagePath(address, code), { method: "DELETE", idempotencyKey, query: forQuery(view) });

/** A delivered or read receipt for one message from this device (receipts never move backwards). */
export const recordReceipt = (address: string, code: string, status: "delivered" | "read", deviceId: string) =>
  dm<Message>(`${messagePath(address, code)}/receipts`, { method: "POST", body: { type: "receipt", data: { status, device_id: deviceId } } });

/**
 * Marks every message from others up to `upTo` (inclusive) read or delivered, in one call (spec §4.5). A service
 * without the route answers 404; the caller falls back to single receipts (lib/chat/receipts.ts).
 */
export const receiptsUpTo = (address: string, upTo: string, status: "read" | "delivered") =>
  dm<ReceiptsResult>(`${conversationPath(address)}/receipts`, { method: "POST", body: { type: status === "read" ? "receipts.read" : "receipts.delivered", data: { up_to: upTo } } });

export const getBundle = (address: string, bundle: string, view?: string | null) =>
  dm<BundleDetail>(`${conversationPath(address)}/bundles/${seg(bundle)}`, { query: forQuery(view) });

/**
 * Adds your reaction: a Unicode emoji, or `:name:` for a custom one (yours, or the picture `imageUrl` of one already on
 * the message). Answers the message with its reactions; adding one you already have changes nothing.
 */
export const react = (address: string, code: string, emoji: string, imageUrl?: string | null) =>
  dm<Message>(`${messagePath(address, code)}/reactions`, { method: "PUT", body: { type: "reaction.add", data: { emoji, ...(imageUrl ? { image_url: imageUrl } : {}) } }, idempotencyKey: true });

/** Takes your reaction away (one you do not have changes nothing). */
export const unreact = (address: string, code: string, emoji: string) =>
  dm<Message>(`${messagePath(address, code)}/reactions`, { method: "DELETE", query: { emoji }, idempotencyKey: true });

/* Custom emoji ------------------------------------------------------------------------------------------------------ */

export const listCustomEmoji = (signal?: AbortSignal) => dm<{ items: CustomEmoji[] }>("/api/v1/emojis", { signal });

/**
 * Adds a picture to your emoji under `name`. A name you already use for another picture gets the first free number
 * (`party1`, `party2`…), and a picture you already have answers the one you have: read the name from the answer.
 */
export const addCustomEmoji = (name: string, imageUrl: string) =>
  dm<CustomEmoji>("/api/v1/emojis", { method: "POST", body: { type: "emoji.add", data: { name, image_url: imageUrl } }, idempotencyKey: true });

export const removeCustomEmoji = (name: string) => dm<null>(`/api/v1/emojis/${seg(name)}`, { method: "DELETE", idempotencyKey: true });

/* Drafts ------------------------------------------------------------------------------------------------------------ */

export const getDraft = (address: string, options: { view?: string | null; signal?: AbortSignal } = {}) =>
  dm<Draft>(`${conversationPath(address)}/draft`, { query: forQuery(options.view), signal: options.signal });

/** Saves your draft with compare-and-swap: `version` is the one you last read (0 when there is none yet). */
export const putDraft = (address: string, input: DraftInput, version: number) =>
  dm<Draft>(`${conversationPath(address)}/draft`, { method: "PUT", body: { type: "put_draft", data: input }, headers: { "If-Match": String(version) } });

export const deleteDraft = (address: string) => dm<null>(`${conversationPath(address)}/draft`, { method: "DELETE" });

/* Groups ------------------------------------------------------------------------------------------------------------ */

const groupPath = (id: string) => `/api/v1/groups/${seg(id)}`;

export const getGroup = (id: string, options: { view?: string | null; signal?: AbortSignal } = {}) =>
  dm<ConversationSummary & { group: GroupDetails }>(groupPath(id), { query: forQuery(options.view), signal: options.signal });

export const createGroup = (input: { name: string; description?: string; member_ids?: string[] }, idempotencyKey: string | true = true) =>
  dm<ConversationSummary & { group: GroupDetails }>("/api/v1/groups", { method: "POST", body: { type: "create_group", data: input }, idempotencyKey });

export const updateGroup = (id: string, input: { name: string; description?: string; picture_url?: string; permissions?: GroupPermissions }, version: number) =>
  dm<GroupDetails>(groupPath(id), { method: "PATCH", body: { type: "update_group", data: input }, headers: { "If-Match": String(version) }, idempotencyKey: true });

type MemberChange = "invite_group_members" | "remove_group_members" | "add_group_owners" | "remove_group_owners";
const changeMembers = (id: string, resource: "members" | "owners", method: "POST" | "DELETE", type: MemberChange, memberIds: string[]) =>
  dm<GroupDetails>(`${groupPath(id)}/${resource}`, { method, body: { type, data: { member_ids: memberIds } }, idempotencyKey: true });

export const inviteMembers = (id: string, memberIds: string[]) => changeMembers(id, "members", "POST", "invite_group_members", memberIds);
export const removeMembers = (id: string, memberIds: string[]) => changeMembers(id, "members", "DELETE", "remove_group_members", memberIds);
export const addOwners = (id: string, memberIds: string[]) => changeMembers(id, "owners", "POST", "add_group_owners", memberIds);
export const removeOwners = (id: string, memberIds: string[]) => changeMembers(id, "owners", "DELETE", "remove_group_owners", memberIds);
export const acceptInvitation = (id: string) => dm<ConversationSummary>(`${groupPath(id)}/accept`, { method: "POST" });
export const declineInvitation = (id: string, view?: string | null) => dm<null>(`${groupPath(id)}/decline`, { method: "POST", query: forQuery(view) });
export const leaveGroup = (id: string) => dm<null>(`${groupPath(id)}/leave`, { method: "POST" });

export const listInvitations = (options: { view?: string | null; signal?: AbortSignal } = {}) =>
  dm<{ items: Invitation[] }>("/api/v1/invitations", { query: forQuery(options.view), signal: options.signal });

/* Presence ---------------------------------------------------------------------------------------------------------- */

/**
 * Renews this device's presence lease, with what it is doing right now (or null), and where: `conversation` only for a
 * service that announces activity per conversation (lib/chat/features.ts; an older one refuses the unknown field).
 */
export const renewPresence = (deviceId: string, activity: Activity | null, conversation?: string | null) =>
  dm<PresenceLease>(`/api/v1/presence/devices/${seg(deviceId)}`, { method: "PUT", body: { type: "renew_presence", data: { activity, ...(conversation ? { conversation_id: conversation } : {}) } } });

/**
 * Closes this device's lease. `keepalive` lets it finish while the page unloads (pagehide); such a request cannot
 * wait for a session refresh, so it goes straight to the proxy.
 */
export function closePresence(deviceId: string, keepalive = false): Promise<unknown> {
  if (keepalive) {
    return fetch(`/api/api/v1/presence/devices/${seg(deviceId)}`, { method: "DELETE", keepalive: true, credentials: "same-origin", headers: HEADERS }).catch(() => undefined);
  }
  return dm<null>(`/api/v1/presence/devices/${seg(deviceId)}`, { method: "DELETE" });
}

/** An account's presence; with `conversation` (a service with activity per conversation), its activity there only. */
export const getPresence = (account: string, signal?: AbortSignal, conversation?: string | null) =>
  dm<Presence>(`/api/v1/presence/${seg(account)}`, { signal, query: conversation ? { conversation } : undefined });

/* Sync -------------------------------------------------------------------------------------------------------------- */

/** `conversations` adds conversation events to the page (DM 0.17, when the contracts announce them). */
export const syncPage = (options: { cursor?: string | null; wait?: number; reset?: boolean; limit?: number; include?: "conversations" | "conversations,updates"; watch?: string | null; since?: string; signal?: AbortSignal }) =>
  dm<SyncPage>("/api/v1/sync", {
    query: { cursor: options.cursor ?? undefined, wait: options.wait, reset: options.reset ? true : undefined, limit: options.limit, include: options.include, watch: options.watch, since: options.since },
    signal: options.signal,
  });

/** What GET /api/v1/contracts says this service offers; only the parts the website reads. */
export interface Contracts {
  features?: {
    /** Conversation events in the sync feed: `sync_query` is what to add to it (`include=conversations`). */
    conversation_events?: { sync_query?: string; event_type?: string; changes?: string[]; minimum_client?: string } | null;
    /** Activity said per conversation: renew_presence takes `conversation_id`, GET presence `?conversation=`. */
    presence_activity?: { scope?: string; renew_field?: string; query?: string } | null;
  } & Record<string, unknown>;
}

export const getContracts = (signal?: AbortSignal) => dm<Contracts>("/api/v1/contracts", { signal });

/* Stickers ---------------------------------------------------------------------------------------------------------- */

/** The packs you have added, newest first. Your first read gives you DM's starter packs. */
export const listStickerPacks = (signal?: AbortSignal) => dm<{ items: StickerPack[] }>("/api/v1/stickers", { signal });

/** A page of the store (published packs matching `q`), or with `mine` the packs you made. */
export const stickerStore = (options: { q?: string; mine?: boolean; offset?: number; limit?: number }, signal?: AbortSignal) =>
  dm<StickerPackPage>("/api/v1/sticker-packs", { query: { q: options.q || undefined, mine: options.mine ? "true" : undefined, offset: options.offset ?? 0, limit: options.limit ?? 20 }, signal });

/** One pack with its stickers: any pack, published or not, by its id (a sticker someone sent names its pack). */
export const getStickerPack = (id: string, signal?: AbortSignal) => dm<StickerPack>(`/api/v1/sticker-packs/${seg(id)}`, { signal });

export const addStickerPack = (id: string) => dm<StickerPack>(`/api/v1/stickers/${seg(id)}`, { method: "PUT", idempotencyKey: true });
export const removeStickerPack = (id: string) => dm<null>(`/api/v1/stickers/${seg(id)}`, { method: "DELETE", idempotencyKey: true });

/** Makes a pack of your own (one sticker is enough). `key` stays the same across retries, so a retry never makes two. */
export const createStickerPack = (pack: { name: string; description?: string; published: boolean; stickers: Array<{ image_url: string; emoji?: string }> }, key: string) =>
  dm<StickerPack>("/api/v1/sticker-packs", { method: "POST", body: { type: "sticker_pack.create", data: pack }, idempotencyKey: key });

export const updateStickerPack = (id: string, change: { name?: string; description?: string; published?: boolean }) =>
  dm<StickerPack>(`/api/v1/sticker-packs/${seg(id)}`, { method: "PATCH", body: { type: "sticker_pack.update", data: change }, idempotencyKey: true });

export const deleteStickerPack = (id: string) => dm<null>(`/api/v1/sticker-packs/${seg(id)}`, { method: "DELETE", idempotencyKey: true });

export const addSticker = (pack: string, sticker: { image_url: string; emoji?: string }) =>
  dm<StickerPack>(`/api/v1/sticker-packs/${seg(pack)}/stickers`, { method: "POST", body: { type: "sticker.add", data: sticker }, idempotencyKey: true });

export const removeSticker = (pack: string, sticker: string) =>
  dm<StickerPack>(`/api/v1/sticker-packs/${seg(pack)}/stickers/${seg(sticker)}`, { method: "DELETE", idempotencyKey: true });

/* GIFs -------------------------------------------------------------------------------------------------------------- */

export const trendingGifs = (signal?: AbortSignal) => dm<{ items: Gif[] }>("/api/v1/gifs/trending", { signal });
export const searchGifs = (query: string, signal?: AbortSignal) => dm<{ items: Gif[] }>("/api/v1/gifs/search", { query: { q: query }, signal });
export const recentGifs = (signal?: AbortSignal) => dm<{ items: Gif[] }>("/api/v1/gifs/recent", { signal });

/* Reports ----------------------------------------------------------------------------------------------------------- */

export const submitReport = (message: string, clientVersion: string, pr?: string | null) =>
  dm<{ id: string; submitted: true; notification: string; repository: string }>("/api/v1/reports", {
    method: "POST",
    body: { type: "report", data: { message, client_version: clientVersion, ...(pr ? { pr } : {}) } },
    idempotencyKey: true,
  });

/* Voices and speech (spec §4.2–4.4) --------------------------------------------------------------------------------- */

export const listVoices = (signal?: AbortSignal) => dm<VoiceCatalog>("/api/v1/voices", { signal });
export const getVoice = (account: string, signal?: AbortSignal) => dm<AccountVoice>(`/api/v1/voices/${seg(account)}`, { signal });
export const setVoice = (account: string, voice: string) =>
  dm<AccountVoice>(`/api/v1/voices/${seg(account)}`, { method: "PUT", body: { type: "voice.set", data: { voice } }, idempotencyKey: true });
export const resetVoice = (account: string) => dm<AccountVoice>(`/api/v1/voices/${seg(account)}`, { method: "DELETE" });

/** The service's path of a message's speech: WAV, or Ogg Opus when `opus`. */
export const messageSpeechPath = (address: string, code: string, view?: string | null, opus = false) => {
  const query = [view && `for=${encodeURIComponent(view)}`, opus && "format=opus"].filter(Boolean).join("&");
  return `${messagePath(address, code)}/speech${query && `?${query}`}`;
};

/** A binary answer (audio) with the same error handling as JSON calls. */
async function binary(path: string, init: RequestInit & { method: string }): Promise<{ blob: Blob; headers: Headers }> {
  let response: Response;
  try {
    response = await serviceFetch(path, { ...init, headers: { ...HEADERS, ...(init.headers as Record<string, string> | undefined) } });
  } catch (error) {
    throw networkError(error, init.method, path, "this site");
  }
  if (!response.ok) {
    const text = await response.text().catch(() => "");
    let body: unknown = null;
    try {
      body = text ? JSON.parse(text) : null;
    } catch {
      body = null;
    }
    const error = errorFromResponse(response, body, init.method, path);
    if (error.status === 401) markSignedOut();
    throw error;
  }
  return { blob: await response.blob(), headers: response.headers };
}

/** A message's speech as WAV: a speech message in its pinned voice, any other text in the sender's voice ("Listen"). */
export const fetchMessageSpeech = (address: string, code: string, options: { view?: string | null; signal?: AbortSignal } = {}) =>
  binary(`${messagePath(address, code)}/speech${options.view ? `?for=${encodeURIComponent(options.view)}` : ""}`, { method: "GET", signal: options.signal });

/** Renders a script in a voice (previews and samples). */
export const renderSpeech = (script: string, voice: string, signal?: AbortSignal) =>
  binary("/api/v1/speech", { method: "POST", body: JSON.stringify({ type: "speech.render", data: { script, voice } }), headers: { "Content-Type": "application/json", Accept: "audio/wav" }, signal });

export interface Transcription {
  transcript: string;
  language?: string;
  duration_milliseconds?: number;
  confidence?: number;
}

/** Transcribes recorded audio (spec §4.4). An empty transcript means no speech was heard. */
export const transcribe = (audio: Blob, options: { contentType?: string; language?: string; signal?: AbortSignal } = {}) =>
  dm<Transcription>("/api/v1/speech/transcriptions", {
    method: "POST",
    raw: audio,
    contentType: options.contentType ?? (audio.type || "audio/webm"),
    query: { language: options.language },
    signal: options.signal,
  });
