"use client";

/* eslint-disable @next/next/no-img-element -- custom emoji are the senders' own links, shown as they are (no image proxy). */

/**
 * Reactions (DM 0.18): the emoji under a message, each with how many reacted and who (its name and tooltip say so),
 * yours marked. Pressing one adds yours or takes it away; + opens the emoji picker, as the toolbar's Add a reaction and
 * the menu's do. A custom emoji reaction shows the picture it was added with, and pressing it adds yours with that
 * same picture. The thread has one reaction picker (ReactionPicker), opened at the control that asked for it.
 */
import { useEffect, useRef, type MouseEvent } from "react";
import { SmilePlus } from "lucide-react";
import { accountName } from "@/lib/chat/address";
import type { EmojiPick } from "@/lib/chat/emoji";
import type { Message } from "@/lib/chat/types";
import { displayUrl } from "@/lib/upload/display";
import { EmojiAnchor, EmojiPicker } from "../emoji/emoji-picker";
import emojiStyles from "../emoji/emoji.module.css";
import { useLayer, useThreadActions } from "./thread-actions";

const people = new Intl.ListFormat("en", { type: "conjunction" });

/** Where a picker opens for a control: over it, at its left edge. */
export const pointOf = (event: MouseEvent<HTMLElement>) => {
  const rect = event.currentTarget.getBoundingClientRect();
  return { x: rect.left, y: rect.top };
};

export function Reactions({ message, mine }: { message: Message; mine: boolean }) {
  const actions = useThreadActions();
  const reactions = message.reactions ?? [];
  if (!reactions.length || message.deleted_at) return null;
  const canReact = actions.reactions && !actions.readOnly;
  return (
    // Not read out as news when a reaction comes or goes (the log reads new messages only).
    <div className={emojiStyles.reactions} data-mine={mine ? "" : undefined} role="group" aria-label="Reactions" aria-live="off">
      {reactions.map(reaction => {
        const yours = reaction.accounts.some(account => actions.isSelf(account));
        const who = people.format(reaction.accounts.map(account => (actions.isSelf(account) ? "you" : accountName(account))));
        const pick: EmojiPick = reaction.image_url ? { emoji: reaction.emoji, imageUrl: reaction.image_url } : { emoji: reaction.emoji };
        return (
          <button
            key={`${reaction.emoji} ${reaction.image_url ?? ""}`}
            type="button"
            className={emojiStyles.reaction}
            data-sq=""
            aria-pressed={yours}
            disabled={!canReact}
            aria-label={`${reaction.emoji}, ${reaction.count} from ${who}${canReact ? (yours ? ". Take yours away" : ". Add yours") : ""}`}
            title={`${who.charAt(0).toUpperCase()}${who.slice(1)} reacted with ${reaction.emoji}`}
            onClick={() => actions.toggleReaction(message, pick)}
          >
            {reaction.image_url ? <img src={displayUrl(reaction.image_url)} alt="" loading="lazy" draggable={false} /> : <span className={emojiStyles.reactionGlyph} aria-hidden="true">{reaction.emoji}</span>}
            <span aria-hidden="true">{reaction.count}</span>
          </button>
        );
      })}
      {canReact ? (
        <button type="button" className={`${emojiStyles.reaction} ${emojiStyles.addReaction}`} data-sq="" aria-label="Add a reaction" title="Add a reaction" aria-haspopup="dialog" onClick={event => actions.pickReaction(message, pointOf(event))}>
          <SmilePlus size={14} strokeWidth={1.75} aria-hidden="true" />
        </button>
      ) : null}
    </div>
  );
}

export interface ReactionTarget {
  message: Message;
  x: number;
  y: number;
}

/** The thread's one reaction picker. Picking reacts (or takes back a reaction you have) and closes it. */
export function ReactionPicker({ target, onClose }: { target: ReactionTarget | null; onClose: () => void }) {
  const actions = useThreadActions();
  // While it is open, no message shows its toolbar (one action layer at a time).
  useLayer(!!target);
  // The picker closes (target null) before the keyboard is handed back, so the message it was for is kept here.
  const openedFor = useRef<string | null>(null);
  const code = target?.message["message-id"];
  useEffect(() => {
    if (code) openedFor.current = code;
  }, [code]);
  return (
    <EmojiPicker
      open={!!target}
      onOpenChange={open => { if (!open) onClose(); }}
      side="top"
      align="start"
      onPick={pick => {
        if (target) actions.toggleReaction(target.message, pick);
        onClose();
      }}
      // Back to the message it was for.
      onClosed={() => {
        const code = openedFor.current;
        if (code) document.querySelector<HTMLElement>(`[data-message-row][data-message-code="${CSS.escape(code)}"]`)?.focus({ preventScroll: true });
      }}
    >
      <EmojiAnchor asChild>
        <span className={emojiStyles.anchor} style={{ left: target?.x ?? 0, top: target?.y ?? 0 }} aria-hidden="true" />
      </EmojiAnchor>
    </EmojiPicker>
  );
}
