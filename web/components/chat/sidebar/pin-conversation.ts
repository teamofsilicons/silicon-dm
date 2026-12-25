"use client";

/** Pins a conversation to the top of your list, or takes it down: a row's pin and the conversation's own menu. */
import { useCallback, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { setConversationPinned } from "@/lib/chat/api";
import { chatKeys } from "@/lib/chat/keys";
import type { ConversationSummary } from "@/lib/chat/types";
import { notify } from "@/lib/notify";
import { plainFailure } from "../thread/thread-model";

export function usePinConversation(): (conversation: ConversationSummary) => void {
  const queryClient = useQueryClient();
  const [pinning, setPinning] = useState<string | null>(null);
  return useCallback((conversation: ConversationSummary) => {
    if (pinning) return;
    setPinning(conversation.id);
    setConversationPinned(conversation.id, !conversation.pinned)
      .then(() => Promise.all([chatKeys.conversations(), chatKeys.pinnedConversations(), chatKeys.conversation(conversation.id)]
        .map(queryKey => queryClient.invalidateQueries({ queryKey, exact: true }))))
      .catch(failure => notify.error(plainFailure(failure), conversation.pinned ? "The conversation was not unpinned" : "The conversation was not pinned"))
      .finally(() => setPinning(null));
  }, [pinning, queryClient]);
}
