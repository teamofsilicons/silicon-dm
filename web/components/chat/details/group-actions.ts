"use client";

/**
 * What an owner (or a member) does to a group from the details panel, each as one call to the service whose answer
 * goes straight into the caches the panel, the thread header and the conversation list read: the group's details, the
 * conversation, and its row in the list. Errors are thrown as the service's ApiError for the caller to show.
 *
 * A rename or a new description sends the group's version (If-Match). When someone else changed the group in the
 * meantime the service answers 409; the change is then made again on the current version, keeping the other field
 * as it is now (theirs), so nobody's edit is lost. Every change is also told to this browser's other tabs
 * (lib/chat/news.ts), so their list and panel show it at once.
 */
import { useCallback, useMemo } from "react";
import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { addOwners, getGroup, inviteMembers, leaveGroup, removeMembers, removeOwners, updateGroup } from "@/lib/chat/api";
import type { ConversationPages } from "@/lib/chat/cache";
import { chatKeys } from "@/lib/chat/keys";
import { announceConversationsChanged } from "@/lib/chat/news";
import type { ConversationSummary, GroupDetails, GroupPermissions } from "@/lib/chat/types";
import { ApiError } from "@/lib/errors";
import { useChat } from "../shell/chat-context";

type GroupData = ConversationSummary & { group: GroupDetails };

/** Writes a group's details into the conversation and its row in the list (the thread header and the sidebar read them). */
export function applyGroupToSummaries(queryClient: QueryClient, id: string, view: string | null, details: GroupDetails): void {
  const merge = (summary: ConversationSummary): ConversationSummary =>
    summary.id === id || summary.supersedes?.includes(id) ? { ...summary, group: { ...summary.group, ...details, picture_url: details.picture_url }, participants: details.members.length ? details.members : summary.participants } : summary;
  queryClient.setQueryData<ConversationSummary>(chatKeys.conversation(id, view), data => (data ? merge(data) : data));
  queryClient.setQueryData<ConversationPages>(chatKeys.conversations(view), data => (data ? { ...data, pages: data.pages.map(page => ({ ...page, items: page.items.map(merge) })) } : data));
}

/** Writes a group's details wherever they are cached. */
export function applyGroup(queryClient: QueryClient, id: string, view: string | null, details: GroupDetails): void {
  queryClient.setQueryData<GroupData>(chatKeys.group(id, view), data => (data ? { ...data, group: details, participants: details.members.length ? details.members : data.participants } : data));
  applyGroupToSummaries(queryClient, id, view, details);
}

/** True when the conversation's copy of the group says something else than the group's own details (a rename elsewhere). */
export function summaryDiffers(summary: ConversationSummary["group"] | undefined, details: GroupDetails): boolean {
  if (!summary) return false;
  const owners = (list: Array<{ id: string; uuid?: string }>) => list.map(owner => owner.uuid ?? owner.id).sort().join(" ");
  return JSON.stringify(summary.permissions) !== JSON.stringify(details.permissions) || summary.name !== details.name || summary.description !== details.description || summary.picture_url !== details.picture_url || owners(summary.owners) !== owners(details.owners);
}

/** Takes a group out of the list (after leaving it). */
function dropGroup(queryClient: QueryClient, id: string, view: string | null): void {
  queryClient.setQueryData<ConversationPages>(chatKeys.conversations(view), data => (data ? { ...data, pages: data.pages.map(page => ({ ...page, items: page.items.filter(item => item.id !== id) })) } : data));
  queryClient.removeQueries({ queryKey: chatKeys.group(id, view) });
  queryClient.removeQueries({ queryKey: chatKeys.conversation(id, view) });
}

export interface GroupChange { name?: string; description?: string; picture_url?: string; permissions?: Partial<GroupPermissions> }

export interface GroupActions {
  /** Renames, describes or pictures the group; an owner also changes some of its permissions (the rest stay). */
  update: (change: GroupChange) => Promise<GroupDetails>;
  invite: (ids: string[]) => Promise<GroupDetails>;
  /** Removes members, or withdraws invitations. */
  remove: (ids: string[]) => Promise<GroupDetails>;
  setOwner: (id: string, owner: boolean) => Promise<GroupDetails>;
  leave: () => Promise<void>;
}

export function useGroupActions(id: string, view: string | null, current: GroupDetails | undefined): GroupActions {
  const queryClient = useQueryClient();
  const { me } = useChat();
  const account = me.account.uuid ?? me.account.id;
  const apply = useCallback((details: GroupDetails) => {
    applyGroup(queryClient, id, view, details);
    announceConversationsChanged(account);
    return details;
  }, [queryClient, id, view, account]);

  const update = useCallback(async (change: GroupChange) => {
    const base = current ?? (await getGroup(id, { view })).group;
    // Permissions go whole (the service takes all four or none), over the current ones, with members as {type, id}.
    const permissions = (from: GroupDetails): GroupPermissions | undefined => {
      if (!change.permissions || !from.permissions) return undefined;
      const next = { ...from.permissions, ...change.permissions };
      return { ...next, invite_members: (next.invite_members ?? []).map(({ type, id }) => ({ type, id })) };
    };
    const body = (from: GroupDetails) => ({ name: change.name ?? from.name, description: change.description ?? from.description, ...(change.picture_url !== undefined ? { picture_url: change.picture_url } : {}), ...(permissions(from) ? { permissions: permissions(from) } : {}) });
    try {
      return apply(await updateGroup(id, body(base), base.version));
    } catch (failure) {
      if (!ApiError.is(failure) || failure.status !== 409) throw failure;
      const fresh = (await getGroup(id, { view })).group;
      return apply(await updateGroup(id, body(fresh), fresh.version));
    }
  }, [apply, current, id, view]);

  return useMemo<GroupActions>(() => ({
    update,
    invite: async ids => apply(await inviteMembers(id, ids)),
    remove: async ids => apply(await removeMembers(id, ids)),
    setOwner: async (member, owner) => apply(await (owner ? addOwners(id, [member]) : removeOwners(id, [member]))),
    leave: async () => {
      await leaveGroup(id);
      dropGroup(queryClient, id, view);
      void queryClient.invalidateQueries({ queryKey: chatKeys.conversations(view) });
      announceConversationsChanged(account);
    },
  }), [apply, id, queryClient, update, view, account]);
}
