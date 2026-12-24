"use client";

/**
 * The message menu: right click a message, press its ⋯, or the menu key / Shift+F10 on a selected message. One menu
 * for the whole thread (Silicon UI's dropdown), opened at the pointer or under the message, with every action and its
 * keys. Focus goes back to the message when it closes.
 */
import { useEffect, useRef } from "react";
import { Braces, Copy, CornerUpLeft, Headphones, Link2, Pause, Pencil, Pin, SmilePlus, Trash2 } from "lucide-react";
import { DropdownMenuContent, DropdownMenuItem, DropdownMenuRoot, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/silicon-ui/dropdown-menu/dropdown-menu";
import { canEditHere } from "@/lib/chat/compose";
import type { Message } from "@/lib/chat/types";
import { useShortcutText } from "@/lib/shortcuts/react";
import { canListen, useListenState, useVoiceAvailability } from "@/lib/voice";
import { useLayer, useThreadActions } from "./thread-actions";
import styles from "./thread.module.css";

export interface MenuState {
  message: Message;
  x: number;
  y: number;
}

export function MessageMenu({ state, onClose }: { state: MenuState | null; onClose: () => void }) {
  const actions = useThreadActions();
  const keys = useShortcutText();
  const voice = useVoiceAvailability();
  const message = state?.message ?? null;
  const listen = useListenState(actions.address, message?.["message-id"] ?? "");
  const mine = message ? actions.isMine(message) : false;
  const deleted = !!message?.deleted_at;
  // (Delete: your own messages; in a custodian's view, the viewed Silicon's: actions.canDelete.)
  const playing = listen.state === "playing" || listen.state === "loading";
  // While it is open, no message shows its toolbar (one action layer at a time).
  useLayer(!!state);
  // The menu closes (state null) before its focus is handed back, so the message it was for is kept here.
  const openedFor = useRef<string | null>(null);
  // An action that opens a layer of its own (the emoji picker) runs once the menu has closed, so that layer keeps the keyboard.
  const next = useRef<(() => void) | null>(null);
  useEffect(() => {
    if (message) openedFor.current = message["message-id"];
  }, [message]);
  // Back to the message, unless the chosen action took the keyboard somewhere (the composer for Reply or Edit, the
  // details dialog, the delete question): only focus that fell to the page is brought back.
  const returnFocus = () => {
    const code = openedFor.current;
    openedFor.current = null;
    if (!code) return;
    requestAnimationFrame(() => {
      const active = document.activeElement;
      if (active && active !== document.body && active.isConnected) return;
      document.querySelector<HTMLElement>(`[data-message-row][data-message-code="${CSS.escape(code)}"]`)?.focus({ preventScroll: true });
    });
  };
  return (
    <DropdownMenuRoot open={!!state} onOpenChange={open => { if (!open) onClose(); }} modal={false}>
      <DropdownMenuTrigger asChild>
        <span className={styles.menuAnchor} style={{ left: state?.x ?? 0, top: state?.y ?? 0 }} aria-hidden="true" />
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" side="bottom" onCloseAutoFocus={event => {
        event.preventDefault();
        const run = next.current;
        next.current = null;
        if (run) run();
        else returnFocus();
      }} aria-label="Message actions">
        {message && !deleted ? (
          <>
            {actions.readOnly || !actions.reactions || !state ? null : (
              <DropdownMenuItem icon={<SmilePlus size={16} strokeWidth={1.75} />} onSelect={() => { next.current = () => actions.pickReaction(message, { x: state.x, y: state.y }); }}>Add a reaction…</DropdownMenuItem>
            )}
            {actions.readOnly ? null : <DropdownMenuItem icon={<CornerUpLeft size={16} strokeWidth={1.75} />} shortcut={keys("message.reply")} onSelect={() => actions.reply(message)}>Reply</DropdownMenuItem>}
            {mine && !actions.readOnly && canEditHere(message) ? <DropdownMenuItem icon={<Pencil size={16} strokeWidth={1.75} />} shortcut={keys("message.edit")} onSelect={() => actions.edit(message)}>Edit</DropdownMenuItem> : null}
            <DropdownMenuItem icon={<Copy size={16} strokeWidth={1.75} />} shortcut={keys("message.copy")} onSelect={() => actions.copyText(message)}>Copy text</DropdownMenuItem>
            <DropdownMenuItem icon={<Link2 size={16} strokeWidth={1.75} />} shortcut={keys("message.copyLink")} onSelect={() => actions.copyLink(message)}>Copy link</DropdownMenuItem>
            {actions.canPin(message) ? <DropdownMenuItem icon={<Pin size={16} strokeWidth={1.75} />} onSelect={() => actions.togglePin(message)}>{message.pinned ? "Unpin message" : "Pin message"}</DropdownMenuItem> : null}
            {voice.listen && canListen(message) ? (
              <DropdownMenuItem icon={playing ? <Pause size={16} strokeWidth={1.75} /> : <Headphones size={16} strokeWidth={1.75} />} shortcut={keys("message.listen")} onSelect={() => actions.listen(message)}>{playing ? "Pause" : "Listen"}</DropdownMenuItem>
            ) : null}
          </>
        ) : null}
        {message && deleted ? <DropdownMenuItem icon={<Link2 size={16} strokeWidth={1.75} />} shortcut={keys("message.copyLink")} onSelect={() => actions.copyLink(message)}>Copy link</DropdownMenuItem> : null}
        {message ? <DropdownMenuItem icon={<Braces size={16} strokeWidth={1.75} />} shortcut={keys("message.details")} onSelect={() => actions.openDetails(message)}>Message details</DropdownMenuItem> : null}
        {message && actions.canDelete(message) ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem destructive icon={<Trash2 size={16} strokeWidth={1.75} />} shortcut={keys("message.delete")} onSelect={() => actions.requestDelete(message)}>Delete…</DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenuRoot>
  );
}
