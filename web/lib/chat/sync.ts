/**
 * The sync loop: one per browser tab, long-polling GET /api/v1/sync for event references and applying each
 * one to the cached state (the message is fetched once and put in place; the conversation's row moves up with its new
 * preview, time and unread count; a conversation the list does not have yet brings a refresh of the list, one for the
 * whole burst). The cursor is kept in sessionStorage, so a reload continues where the tab was; a new tab starts at the
 * head, and once the head is known asks again for the list and threads it already fetched (refetchAfterReset). 409
 * `sync_reset_required` starts again from the head and then refreshes everything. Failures back off (1 s … 30 s) and
 * retry at once when the browser comes back online, the tab comes back into view, or another request succeeds (the
 * service is back); once the loop is through again, whatever failed to load meanwhile is asked for again (a thread opened
 * during a restart said "It keeps trying" and never did). A 401 stops the loop (the session keeper signs the Carbon in
 * again).
 *
 * A page's messages are fetched four at a time and applied in the page's order (sync-plan.ts fetchInOrder): a message
 * that lands after a newer one is lost to Listen mode's queue and the unread count. One message whose fetch keeps
 * failing (the service answers it with an error three times) no longer holds the feed: it is left for the thread and
 * the list to load on their own, and the cursor moves on.
 *
 * Conversation events (DM 0.17): when GET /api/v1/contracts announces them, the loop asks for them too
 * (`include=conversations`), so a conversation created with you, an invitation, a group joined or left on another
 * device, a rename and a change of members or owners reach the list and the invitations within a second
 * (planConversationEvents, then applyConversationPlan). A read on any device of yours (`read`, with its unread count
 * as of its place in the feed) is applied in the feed's order among the messages (planFeed, applyRead): the row's
 * badge and the title's "(n)" follow at once, where they used to wait up to a minute for the list's refresh. Against
 * an older service it reads messages only, and the invitations' 15 s check and the list's own refresh keep things
 * complete (lib/chat/features.ts).
 *
 * Only your own account syncs: a custodian's view of a Silicon's conversations refreshes by polling instead
 * (lib/chat/hooks.ts).
 */
import type { QueryClient } from "@tanstack/react-query";
import { ApiError } from "@/lib/errors";
import { getConversation, getMessage, syncPage, type Contracts } from "./api";
import { applyMessageToSummaries, applyReadToSummaries, dropSummary, replaceSummary, summariesOf, upsertMessage, type ConversationPages, type MessagePages } from "./cache";
import { contractsQuery, offersConversationEvents, offersScopedActivity, setConversationEventsActive, setScopedActivity, setUpdatesActive } from "./features";
import { onConversationChange, watchedConversation } from "./presence";
import { chatKeys } from "./keys";
import { failureOfMessage, fetchInOrder, planConversationEvents, planFeed, SeenEvents, syncDelay, type ConversationPlan, type MessageRef, type ReadRef } from "./sync-plan";
import { readText, writeText } from "./storage";
import type { AccountRef, ConversationSummary, Message, SyncPage } from "./types";
import { sameAccount } from "./address";

export interface IncomingInfo {
  /** Newer than anything the conversation's row knew: a new message, not an edit or a receipt. */
  fresh: boolean;
}

/** A conversation that went from the list because you are no longer in it (conversation events). */
export interface GoneConversation {
  id: string;
  /** Its name as the list had it (a group's name), or its address. */
  name: string;
  /** Someone else took you out (`removed`), rather than you leaving it on another device or tab. */
  removed: boolean;
}

export interface SyncOptions {
  queryClient: QueryClient;
  me: AccountRef;
  /** A message from someone else arrived or changed (notifications, delivered receipts). */
  onIncoming?: (message: Message, info: IncomingInfo) => void;
  /** A conversation the list had is gone: you left it elsewhere, or were removed (the shell leaves it if it is open). */
  onConversationGone?: (gone: GoneConversation) => void;
}

const WAIT_SECONDS = 25;
const FETCH_CONCURRENCY = 4;
/** Times the service may answer one message with an error before the feed goes on without it. */
const MESSAGE_ATTEMPTS = 3;
const cursorKey = (account: string) => `dm:sync-cursor:v1:${account}`;

/** How long a burst of news waits before the list is asked for again (one request for all of it). */
const LIST_REFRESH_DELAY_MS = 250;
const listRefreshes = new WeakMap<QueryClient, ReturnType<typeof setTimeout>>();

/**
 * Asks for your conversation list (and your invitations) again, soon and once: everything that asks within a moment
 * shares one request. Used when a sync event names a conversation the list does not have (a group you joined on another
 * device, the first message of a new conversation, a conversation further down than the list has loaded), and when
 * another tab of this browser started, joined or left one (lib/chat/news.ts).
 */
export function refreshConversationsSoon(queryClient: QueryClient): void {
  if (listRefreshes.has(queryClient)) return;
  listRefreshes.set(queryClient, setTimeout(() => {
    listRefreshes.delete(queryClient);
    void queryClient.invalidateQueries({ queryKey: chatKeys.conversations(), exact: true });
    void queryClient.invalidateQueries({ queryKey: chatKeys.invitations(), exact: true });
  }, LIST_REFRESH_DELAY_MS));
}

const invitationRefreshes = new WeakMap<QueryClient, ReturnType<typeof setTimeout>>();

/** Asks for your invitations again, soon and once (a new one, or one answered or withdrawn somewhere else). */
export function refreshInvitationsSoon(queryClient: QueryClient): void {
  if (invitationRefreshes.has(queryClient) || listRefreshes.has(queryClient)) return;
  invitationRefreshes.set(queryClient, setTimeout(() => {
    invitationRefreshes.delete(queryClient);
    void queryClient.invalidateQueries({ queryKey: chatKeys.invitations(), exact: true });
  }, LIST_REFRESH_DELAY_MS));
}

/** Takes a conversation you are no longer in out of the list, and forgets its details. */
function dropConversation(queryClient: QueryClient, id: string): void {
  queryClient.setQueryData<ConversationPages>(chatKeys.conversations(), data => dropSummary(data, id));
  queryClient.removeQueries({ queryKey: chatKeys.group(id), exact: true });
  queryClient.removeQueries({ queryKey: chatKeys.conversation(id), exact: true });
}

/**
 * A conversation that changed (renamed, described, new members or owners) is asked for again and put in its row, which
 * keeps its place, and its group details are refreshed where they show (the details panel, the thread's header). One
 * the list does not have brings a refresh of the list; one that is gone (404, 403) comes out of it. Never throws: what
 * cannot be asked for now is caught up by the list's next refresh.
 */
async function refreshConversation(queryClient: QueryClient, id: string, signal: AbortSignal): Promise<void> {
  const listed = summariesOf(queryClient.getQueryData<ConversationPages>(chatKeys.conversations())).some(item => item.id === id || item.supersedes?.includes(id));
  if (!listed) {
    refreshConversationsSoon(queryClient);
    return;
  }
  try {
    // pages: 0, so a conversation that is gone is a 404 at once (no walk through the list looking for it).
    const summary = await getConversation(id, { signal, pages: 0 });
    queryClient.setQueryData<ConversationPages>(chatKeys.conversations(), data => replaceSummary(data, summary));
    queryClient.setQueryData<ConversationSummary>(chatKeys.conversation(id), summary);
    void queryClient.invalidateQueries({ queryKey: chatKeys.group(id), exact: true });
  } catch (error) {
    if (signal.aborted) return;
    const failure = ApiError.from(error);
    if (failure.status === 404 || failure.status === 403) dropConversation(queryClient, id);
    else refreshConversationsSoon(queryClient);
  }
}

/**
 * Carries out what a page's conversation events ask for (lib/chat/sync-plan.ts planConversationEvents). Never throws.
 * `onGone` hears of each conversation that leaves the list here (one this tab already dropped, by leaving it itself,
 * is not heard of again).
 */
export async function applyConversationPlan(queryClient: QueryClient, plan: ConversationPlan, signal: AbortSignal, onGone?: (gone: GoneConversation) => void): Promise<void> {
  for (const id of plan.drop) {
    const summary = summariesOf(queryClient.getQueryData<ConversationPages>(chatKeys.conversations())).find(item => item.id === id || item.supersedes?.includes(id));
    dropConversation(queryClient, id);
    if (summary) onGone?.({ id: summary.id, name: summary.group?.name || summary.id, removed: plan.removed.includes(id) });
  }
  // The list's refresh asks for the invitations too.
  if (plan.list) refreshConversationsSoon(queryClient);
  else if (plan.invitations) refreshInvitationsSoon(queryClient);
  await Promise.all(plan.refresh.map(id => refreshConversation(queryClient, id, signal)));
}

/**
 * Whether the service offers conversation events in the sync feed; null when it could not be asked (ask again later).
 * The same answer says whether activity is said per conversation (lib/chat/features.ts).
 */
async function conversationEventsOffered(queryClient: QueryClient): Promise<boolean | null> {
  try {
    const contracts = await queryClient.fetchQuery(contractsQuery);
    setScopedActivity(offersScopedActivity(contracts));
    return offersConversationEvents(contracts);
  } catch (error) {
    const failure = ApiError.from(error);
    // An older service without the route, or one that refuses it: messages only. Anything else may pass: ask again.
    return failure.status === 404 || failure.status === 405 || failure.status === 403 ? false : null;
  }
}

/**
 * After a reset the feed starts at the head: whatever was fetched before the head was taken can miss messages that came
 * in between (they are neither in that answer nor after the cursor). So once a reset answers, your conversation list
 * and your own threads are asked for again (the ones on screen at once, the others when they next show); after an
 * expired history (409) everything is. Seen when a page loads while the service restarts: the thread loads, a message
 * is sent, and only then does the reset succeed.
 */
export function refetchAfterReset(queryClient: QueryClient, expired: boolean): void {
  if (expired) {
    void queryClient.invalidateQueries({ queryKey: chatKeys.all });
    return;
  }
  void queryClient.invalidateQueries({ queryKey: chatKeys.conversations(), exact: true });
  // Invitations too: an invitation sent before the head is in neither the answer nor the feed.
  void queryClient.invalidateQueries({ queryKey: chatKeys.invitations(), exact: true });
  // Your own threads only (a custodian's view of a Silicon is polled, not synced).
  void queryClient.invalidateQueries({ predicate: query => query.queryKey[0] === "dm" && query.queryKey[1] === "messages" && query.queryKey[3] === "" });
}

/** Puts one fetched message where it belongs in the caches. Returns whether it is fresh for its conversation. */
export function applyMessage(queryClient: QueryClient, me: AccountRef, message: Message): IncomingInfo {
  queryClient.setQueryData<MessagePages>(chatKeys.messages(message.conversation_id), data => upsertMessage(data, message));
  // Pins are conversation-wide and arrive as the same message update as edits and reactions.
  // Reconcile the pinned index immediately for every participant who has it open.
  const pinnedKey = chatKeys.pinnedMessages(message.conversation_id);
  if (queryClient.getQueryCache().find({ queryKey: pinnedKey, exact: true })) {
    void queryClient.invalidateQueries({ queryKey: pinnedKey, exact: true });
  }
  let found = true;
  let fresh = false;
  queryClient.setQueryData<ConversationPages>(chatKeys.conversations(), data => {
    const result = applyMessageToSummaries(data, message, me);
    found = result.found || !data;
    fresh = result.fresh;
    return result.data;
  });
  // A conversation the list does not have: it is new to this tab, so the list is asked for again (once per burst).
  if (!found) refreshConversationsSoon(queryClient);
  return { fresh: fresh || !found };
}

/** Ends the loop's wait after a failure (another request reached the service: it is back). */
const wakers = new Set<() => void>();
const polls = new Set<AbortController>();
const TING_INTERRUPTED = Symbol("ting-interrupted");
let tingWake: ReturnType<typeof setTimeout> | undefined;

/** Coalesce a Ting burst and reconcile from the saved opaque DM cursor. Only a
 * waiting HTTP read is interrupted; hydration and cursor commits finish in order. */
export function wakeFromTing(): void {
  if (tingWake) return;
  tingWake = setTimeout(() => {
    tingWake = undefined;
    for (const poll of polls) poll.abort("ting");
    wakeSync();
  }, 100);
}

async function pollSync(options: Parameters<typeof syncPage>[0], signal: AbortSignal) {
  const controller = new AbortController();
  const abort = () => controller.abort();
  signal.addEventListener("abort", abort, { once: true });
  if (signal.aborted) controller.abort();
  polls.add(controller);
  try { return await syncPage({ ...options, signal: controller.signal }); }
  catch (error) {
    if (!signal.aborted && controller.signal.reason === "ting") return TING_INTERRUPTED;
    throw error;
  } finally {
    polls.delete(controller);
    signal.removeEventListener("abort", abort);
  }
}

/** Tells a sync loop waiting out its backoff to try again now (components/chat/shell/chat-runtime.tsx). */
export function wakeSync(): void {
  for (const wake of [...wakers]) wake();
}

/** The wait after a failure: ends early when the browser is back online, the tab is back in view, or wakeSync is called. */
function sleep(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise(resolve => {
    const done = () => {
      clearTimeout(timer);
      wakers.delete(done);
      window.removeEventListener("online", done);
      window.removeEventListener("focus", done);
      document.removeEventListener("visibilitychange", onVisible);
      signal.removeEventListener("abort", done);
      resolve();
    };
    const onVisible = () => {
      if (document.visibilityState === "visible") done();
    };
    const timer = setTimeout(done, ms);
    wakers.add(done);
    window.addEventListener("online", done);
    window.addEventListener("focus", done);
    document.addEventListener("visibilitychange", onVisible);
    signal.addEventListener("abort", done);
  });
}

/** A failure that passes with time (no connection, the service away or busy), not one about what was asked. */
function passing(error: unknown): boolean {
  const failure = ApiError.from(error);
  return failure.status === 0 || failure.status === 408 || failure.status === 429 || failure.status >= 500;
}

/**
 * Once the loop is through again after failing: what could not be loaded meanwhile (a thread opened while the service
 * restarted, a conversation, the invitations) is asked for again, where it is on screen.
 */
export function recoverQueries(queryClient: QueryClient): void {
  void queryClient.refetchQueries({ type: "active", predicate: query => query.queryKey[0] === "dm" && query.state.status === "error" && passing(query.state.error) });
}

/** Runs the loop until `signal` aborts. Never throws. */
export async function runSync(options: SyncOptions, signal: AbortSignal): Promise<void> {
  const { queryClient, me } = options;
  const account = me.uuid ?? me.id;
  const seen = new SeenEvents();
  let cursor = readText(cursorKey(account), "session");
  let more = false;
  let failures = 0;
  // The history ran out (409): after the next reset everything is fetched again.
  let expired = false;
  // Conversation events: asked for once the contracts announce them (null until they have answered).
  let events: boolean | null = null;
  let updates = false;
  let previous: SyncPage["updates"];
  let refusedWatch: string | null = null;
  const unsubscribe = onConversationChange(() => {
    refusedWatch = null;
    if (updates) wakeFromTing();
  });

  // Errors the service answered for each message, so one that keeps failing does not hold the feed (MESSAGE_ATTEMPTS).
  const failed = new Map<string, number>();
  const refKey = (ref: MessageRef) => `${ref.conversation}\u0000${ref.code}`;
  /** Counts a failure against one message; true once it has had its attempts (the feed then goes on without it). */
  const givesUp = (ref: MessageRef, error: unknown) => {
    const failure = ApiError.from(error);
    if (ApiError.is(error) && !failureOfMessage(failure.status)) return false;
    const count = (failed.get(refKey(ref)) ?? 0) + 1;
    failed.set(refKey(ref), count);
    return count >= MESSAGE_ATTEMPTS;
  };
  /** A message the feed went on without: its thread and the list ask the service themselves. */
  const leaveToTheThread = (ref: MessageRef) => {
    void queryClient.invalidateQueries({ queryKey: chatKeys.messages(ref.conversation), exact: true });
    refreshConversationsSoon(queryClient);
  };
  /**
   * A read on any device of yours: the row takes the count and the read position the service had then (the messages
   * before the read are in it; the ones after it are applied on top, in order). A conversation the list has not loaded
   * makes the list be asked for again, for the title's total.
   */
  const applyRead = (ref: ReadRef) => {
    let listed = false;
    queryClient.setQueryData<ConversationPages>(chatKeys.conversations(), data => {
      listed = summariesOf(data).some(item => item.id === ref.conversation);
      return applyReadToSummaries(data, ref.conversation, { unread_count: ref.unreadCount, ...(ref.lastRead !== undefined ? { last_read_message_id: ref.lastRead } : {}) });
    });
    if (!listed && queryClient.getQueryData(chatKeys.conversations())) refreshConversationsSoon(queryClient);
    for (const id of ref.eventIds) seen.add(id);
  };
  const LEFT = Symbol("left");
  const fetchRef = async (ref: MessageRef): Promise<Message | null | typeof LEFT> => {
    try {
      return await getMessage(ref.conversation, ref.code, { signal });
    } catch (error) {
      const failure = ApiError.from(error);
      // Gone or no longer visible to this account: nothing to show.
      if (failure.status === 404 || failure.status === 403 || failure.status === 410) return null;
      if (!signal.aborted && givesUp(ref, error)) return LEFT;
      throw error;
    }
  };
  // Deleted messages from others the row may still count as unread: the row asks the service for its count.
  const recount = new Set<string>();
  const unreadIn = (id: string) => summariesOf(queryClient.getQueryData<ConversationPages>(chatKeys.conversations())).find(item => item.id === id)?.unread_count ?? 0;
  const applyFetched = (ref: MessageRef, message: Message | null | typeof LEFT) => {
    if (message === LEFT) leaveToTheThread(ref);
    else if (message) {
      try {
        const info = applyMessage(queryClient, me, message);
        if (!sameAccount(message.sender, me)) {
          // Counted unread when it came, and the service no longer counts it: the row takes the service's count.
          if (message.deleted_at && unreadIn(message.conversation_id) > 0) recount.add(message.conversation_id);
          options.onIncoming?.(message, info);
        }
      } catch (error) {
        if (!givesUp(ref, error)) throw error;
        leaveToTheThread(ref);
      }
    }
    failed.delete(refKey(ref));
    for (const id of ref.eventIds) seen.add(id);
  };

  while (!signal.aborted) {
    const watch = watchedConversation();
    try {
      if (events === null) {
        events = await conversationEventsOffered(queryClient);
        updates = !!events && queryClient.getQueryData<Contracts>(contractsQuery.queryKey)?.features?.sync_updates === true;
        setConversationEventsActive(events === true);
      }
      const include = events ? "conversations" as const : undefined;
      if (!cursor) {
        const head = await syncPage({ reset: true, include, signal });
        cursor = head.cursor;
        writeText(cursorKey(account), cursor, "session");
        refetchAfterReset(queryClient, expired);
        expired = false;
      }
      const watching = updates && watch !== refusedWatch ? watch : null;
      const since = previous && `${previous.invitations}.${previous.requests}.${previous.presence}`;
      const page = await pollSync({
        cursor, wait: more || (updates && !since) ? 0 : updates ? 240 : WAIT_SECONDS,
        include: updates ? "conversations,updates" : include, watch: watching, since: updates ? since : undefined,
      }, signal);
      if (page === TING_INTERRUPTED) continue;
      if (signal.aborted) break;
      if (updates && page.updates) {
        // A new tab has no stamps. Reconcile its first snapshot too: the initial
        // list may have loaded just before an invitation arrived.
        if (previous?.invitations !== page.updates.invitations) void queryClient.invalidateQueries({ queryKey: chatKeys.chatInvitations });
        if (previous?.requests !== page.updates.requests) void queryClient.invalidateQueries({ queryKey: ["dm", "chat-requests", account] });
        if (watching && previous?.presence !== page.updates.presence) {
          void queryClient.invalidateQueries({ predicate: q => q.queryKey[0] === "dm" && q.queryKey[1] === "presence" && q.queryKey[3] === watching });
        }
        previous = page.updates;
        setUpdatesActive(!refusedWatch);
        if (watch !== watchedConversation()) continue;
      }
      const plan = planConversationEvents(page.events, seen);
      await applyConversationPlan(queryClient, plan, signal, options.onConversationGone);
      for (const id of plan.eventIds) seen.add(id);
      try {
        await fetchInOrder<MessageRef | ReadRef, Message | null | typeof LEFT | ReadRef>(
          planFeed(page.events, seen),
          FETCH_CONCURRENCY,
          async item => ("read" in item ? item : fetchRef(item)),
          (item, result) => {
            if ("read" in item) applyRead(item);
            else applyFetched(item, result as Message | null | typeof LEFT);
          },
        );
      } finally {
        for (const id of recount) void refreshConversation(queryClient, id, signal);
        recount.clear();
      }
      cursor = page.cursor;
      writeText(cursorKey(account), cursor, "session");
      more = page.has_more;
      // Through again after failing: ask again for what failed to load meanwhile.
      if (failures) recoverQueries(queryClient);
      failures = 0;
    } catch (error) {
      if (signal.aborted) break;
      const failure = ApiError.from(error);
      if (failure.status === 401) break;
      if (updates && watch && !refusedWatch && [403, 404].includes(failure.status)) {
        refusedWatch = watch;
        setUpdatesActive(false);
        continue;
      }
      if (updates && failure.status === 422) {
        // An older copy during rollout: keep the message cursor and resume polling.
        updates = false;
        setUpdatesActive(false);
        continue;
      }
      if (failure.status === 422 && events && failure.details.field === "include") {
        // A service that does not take `include` after all: read messages only, and let the slower checks keep up.
        events = false;
        setConversationEventsActive(false);
        continue;
      }
      if (failure.status === 409 && failure.code === "sync_reset_required") {
        // Start again from the head; everything is fetched again once the reset has answered (refetchAfterReset).
        cursor = null;
        more = false;
        expired = true;
        writeText(cursorKey(account), null, "session");
        continue;
      }
      failures += 1;
      setUpdatesActive(false);
      previous = undefined;
      await sleep(syncDelay(failures), signal);
    }
  }
  unsubscribe();
  setUpdatesActive(false);
  setConversationEventsActive(false);
}

let running: { account: string; controller: AbortController; users: number } | null = null;

/**
 * Starts the tab's sync loop (or joins the one already running for this account) and returns a release function;
 * the loop stops when the last user releases it.
 */
export function startSync(options: SyncOptions): () => void {
  const account = options.me.uuid ?? options.me.id;
  if (running && running.account !== account) {
    running.controller.abort();
    running = null;
  }
  if (!running) {
    const controller = new AbortController();
    running = { account, controller, users: 0 };
    void runSync(options, controller.signal);
  }
  const current = running;
  current.users += 1;
  return () => {
    current.users -= 1;
    if (current.users <= 0) {
      current.controller.abort();
      if (running === current) running = null;
    }
  };
}
