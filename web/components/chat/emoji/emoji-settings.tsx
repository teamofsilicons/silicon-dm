"use client";

/* eslint-disable @next/next/no-img-element -- custom emoji are your own links, shown as they are (no image proxy). */

/**
 * Settings → Emoji: your custom emoji. Add one from a picture (uploaded to Silicon Briefcase as attachments are) or an
 * https link, under a name; type `:name:` in a message to send it, or pick it in the emoji picker. A name you already
 * use gets the first free number (`party1`, `party2`…): the service says the name it kept, and so does this page.
 * Removing one leaves the messages that sent it as they were.
 */
import { useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "@/components/silicon-ui/button/button";
import { Input } from "@/components/silicon-ui/input/input";
import { ErrorAlert } from "@/components/foundation/feedback/error-alert";
import { addCustomEmoji, removeCustomEmoji } from "@/lib/chat/api";
import { emojiName, nameFromFile } from "@/lib/chat/emoji";
import { useCustomEmoji, useEmojiOffered } from "@/lib/chat/hooks";
import { chatKeys } from "@/lib/chat/keys";
import type { CustomEmoji } from "@/lib/chat/types";
import { ApiError } from "@/lib/errors";
import { notify } from "@/lib/notify";
import { uploadFile } from "@/lib/upload/client";
import { displayUrl } from "@/lib/upload/display";
import { useShowWhenSet } from "../dialogs/show-when-set";
import { plainFailure } from "../thread/thread-model";
import settings from "../settings/settings.module.css";
import styles from "./emoji.module.css";

/** It shows at the height of a line of text: a larger file only slows every conversation it is sent in. */
const MAX_PICTURE_BYTES = 2 * 1024 * 1024;
const NAME = "emoji-name";
const LINK = "emoji-link";

const byName = (items: CustomEmoji[]) => [...items].sort((a, b) => a.name.localeCompare(b.name));

export function EmojiSettings() {
  const queryClient = useQueryClient();
  const offered = useEmojiOffered();
  const list = useCustomEmoji(offered);
  const fileInput = useRef<HTMLInputElement>(null);
  const [file, setFile] = useState<File | null>(null);
  const [link, setLink] = useState("");
  const [name, setName] = useState("");
  const [problems, setProblems] = useState<{ name?: string; picture?: string }>({});
  const [busy, setBusy] = useState<"uploading" | "adding" | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const errorBox = useShowWhenSet<HTMLDivElement>(error);

  if (!offered) return <p className={settings.quiet}>This DM service does not take custom emoji yet.</p>;

  const store = (update: (items: CustomEmoji[]) => CustomEmoji[]) =>
    queryClient.setQueryData<{ items: CustomEmoji[] }>(chatKeys.emojis, data => (data ? { items: byName(update(data.items)) } : data));

  const add = async () => {
    if (busy) return;
    const kept = emojiName(name);
    const url = link.trim();
    const pictureProblem = file ? null : !url ? "Choose a picture, or paste its link." : !/^https:\/\/\S+$/i.test(url) ? "The link must start with https://." : null;
    const nameProblem = kept ? null : "Use 2 to 32 letters, digits or underscores, such as party_parrot.";
    setProblems({ name: nameProblem ?? undefined, picture: pictureProblem ?? undefined });
    if (pictureProblem || nameProblem) {
      document.getElementById(pictureProblem ? LINK : NAME)?.focus();
      return;
    }
    setError(null);
    try {
      let imageUrl = url;
      if (file) {
        setBusy("uploading");
        imageUrl = (await uploadFile(file, { name: file.name })).url;
      }
      setBusy("adding");
      const added = await addCustomEmoji(kept!, imageUrl);
      store(items => [...items.filter(item => item.id !== added.id), added]);
      notify.success(`Added :${added.name}:`, added.name === kept ? "Type it in a message to send it." : `You already had a :${kept}:, so this one is :${added.name}:.`);
      setFile(null);
      setLink("");
      setName("");
    } catch (failure) {
      setError(ApiError.from(failure));
    } finally {
      setBusy(null);
    }
  };

  const remove = async (emoji: CustomEmoji) => {
    setRemoving(emoji.name);
    try {
      await removeCustomEmoji(emoji.name);
      store(items => items.filter(item => item.id !== emoji.id));
      notify.success(`Removed :${emoji.name}:`, "Messages that sent it still show it.");
    } catch (failure) {
      notify.error(plainFailure(failure), `:${emoji.name}: was not removed`);
    } finally {
      setRemoving(null);
    }
  };

  const items = list.data?.items ?? [];
  return (
    <div className={settings.stack}>
      <form className={settings.stack} noValidate onSubmit={event => { event.preventDefault(); void add(); }}>
        <div className={settings.buttons}>
          <Button type="button" variant="secondary" onClick={() => fileInput.current?.click()}>{file ? "Choose another picture" : "Choose a picture"}</Button>
          {file ? <span className={settings.text}>{file.name}</span> : null}
          <input ref={fileInput} type="file" accept="image/png,image/gif,image/webp,image/jpeg,image/avif" hidden tabIndex={-1} onChange={event => {
            const chosen = event.target.files?.[0] ?? null;
            event.target.value = "";
            if (!chosen) return;
            if (chosen.size > MAX_PICTURE_BYTES) {
              setProblems(current => ({ ...current, picture: "Choose a picture under 2 MB: it shows at the height of a line of text." }));
              return;
            }
            setFile(chosen);
            setLink("");
            setProblems(current => ({ ...current, picture: undefined }));
            if (!name.trim()) setName(nameFromFile(chosen.name));
          }} />
        </div>
        <Input id={LINK} label="Or the picture's link" placeholder="https://…" value={link} inputMode="url" autoComplete="off" spellCheck={false} disabled={!!file}
          error={problems.picture} onChange={event => { setLink(event.target.value); setProblems(current => ({ ...current, picture: undefined })); }} />
        <Input id={NAME} label="Name" description="2 to 32 letters, digits or underscores. Type it between colons, :like_this:, to send it." placeholder="party_parrot" value={name} autoComplete="off" spellCheck={false} maxLength={34}
          error={problems.name} onChange={event => { setName(event.target.value); setProblems(current => ({ ...current, name: undefined })); }} />
        {error ? <div ref={errorBox}><ErrorAlert error={error} title="The emoji was not added" /></div> : null}
        <div><Button type="submit" loading={!!busy}>{busy === "uploading" ? "Uploading…" : "Add emoji"}</Button></div>
      </form>
      {list.isPending ? <p className={settings.quiet} role="status">Loading your emoji…</p> : null}
      {list.error ? <p className={settings.quiet} role="alert">Your emoji could not be loaded: {plainFailure(list.error).message}</p> : null}
      {list.isSuccess && !items.length ? <p className={settings.quiet}>No custom emoji yet. When someone sends one, press it to add it to yours.</p> : null}
      {items.length ? (
        <ul className={settings.rows} aria-label="Your emoji" role="list">
          {items.map(emoji => (
            <li key={emoji.id} className={settings.row}>
              <span className={styles.settingsEmoji}>
                <img src={displayUrl(emoji.image_url)} alt="" loading="lazy" />
                <span className={styles.customName}>:{emoji.name}:</span>
              </span>
              <Button variant="ghost" size="sm" loading={removing === emoji.name} onClick={() => void remove(emoji)} aria-label={`Remove :${emoji.name}:`}>Remove</Button>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}
