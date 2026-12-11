"use client";

/* eslint-disable @next/next/no-img-element -- custom emoji are the senders' own links, shown as they are (no image proxy). */

/**
 * A custom emoji in a message's words: its picture at the height of a line. Pressing it shows its name and lets you add
 * it to your own emoji; a name you already use gets the first free number (`party` → `party1`, then `party2`), and the
 * card says the name it got, so you know what to type. A picture you already have is not added twice.
 */
import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/silicon-ui/button/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/silicon-ui/popover/popover";
import { addCustomEmoji } from "@/lib/chat/api";
import { splitCustomEmoji } from "@/lib/chat/emoji";
import { useCustomEmoji, useEmojiOffered } from "@/lib/chat/hooks";
import { chatKeys } from "@/lib/chat/keys";
import type { CustomEmoji, MessageEmoji } from "@/lib/chat/types";
import { notify } from "@/lib/notify";
import { displayUrl } from "@/lib/upload/display";
import { plainFailure } from "../thread/thread-model";
import { useLayer } from "../thread/thread-actions";
import styles from "./emoji.module.css";

function CustomEmojiCard({ emoji }: { emoji: MessageEmoji }) {
  const queryClient = useQueryClient();
  const offered = useEmojiOffered();
  const mine = useCustomEmoji(offered);
  const [busy, setBusy] = useState(false);
  const have = mine.data?.items.find(item => item.image_url === emoji.image_url);
  const add = async () => {
    setBusy(true);
    try {
      const added = await addCustomEmoji(emoji.name, emoji.image_url);
      queryClient.setQueryData<{ items: CustomEmoji[] }>(chatKeys.emojis, data => (data ? { items: [...data.items.filter(item => item.id !== added.id), added].sort((a, b) => a.name.localeCompare(b.name)) } : data));
      void queryClient.invalidateQueries({ queryKey: chatKeys.emojis });
      notify.success(`Added to your emoji as :${added.name}:`, added.name === emoji.name ? undefined : `You already had a :${emoji.name}:, so this one is :${added.name}:.`);
    } catch (failure) {
      notify.error(plainFailure(failure), "The emoji was not added");
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      <img src={displayUrl(emoji.image_url)} alt="" />
      <span className={styles.customName}>:{emoji.name}:</span>
      {!offered ? null : have ? (
        <p className={styles.customNote}>In your emoji as <span className={styles.customName}>:{have.name}:</span>. Type it in a message to send it.</p>
      ) : (
        <>
          <p className={styles.customNote}>A custom emoji. Add it to yours to send and react with it.</p>
          <Button size="sm" variant="secondary" loading={busy} disabled={mine.isPending} onClick={() => void add()}>Add to your emoji</Button>
        </>
      )}
    </>
  );
}

export function CustomEmojiView({ emoji }: { emoji: MessageEmoji }) {
  const [open, setOpen] = useState(false);
  useLayer(open);
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <button type="button" className={styles.custom} aria-label={`:${emoji.name}:, custom emoji`} title={`:${emoji.name}:`}>
          <img src={displayUrl(emoji.image_url)} alt={`:${emoji.name}:`} loading="lazy" decoding="async" draggable={false} />
        </button>
      </PopoverTrigger>
      <PopoverContent className={styles.customCard} side="top" align="start" aria-label={`Custom emoji :${emoji.name}:`}>
        {open ? <CustomEmojiCard emoji={emoji} /> : null}
      </PopoverContent>
    </Popover>
  );
}

/** Plain words with the custom emoji they name (a large emoji-only message, where markdown does not apply). */
export function EmojiText({ text, emojis }: { text: string; emojis: MessageEmoji[] | undefined }) {
  return <>{splitCustomEmoji(text, emojis).map((part, index) => (typeof part === "string" ? part : <CustomEmojiView key={index} emoji={part} />))}</>;
}
