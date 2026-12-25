"use client";

/**
 * The details of a conversation (ⓘ, ⌘.), in one calm column divided by hairlines:
 *
 *   a Carbon    face, name, id (copy), presence (no "Message" button: the panel is always beside the conversation
 *               with them, whose composer is right there)
 *   a Silicon   the same, then its custodian and its voice
 *   a group     name and description (edited in place), members, add members, invitations, leave; for an owner,
 *               Group settings at the very bottom, which takes the panel's place until Back (group-settings.tsx)
 *   several     the people in it
 *   every one   its address (copy), Copy link, and the CLI commands for it
 *
 * The shell decides where the panel shows (components/chat/shell/details.tsx); this renders its content only, with
 * no padding or title of its own. A custodian's "Viewing as" view shows everything and changes nothing.
 */
import { useMemo, useState } from "react";
import { ChevronRight, ExternalLink, File, Link2, MessageSquarePlus, Music, Pin, Settings2 } from "lucide-react";
import { Button } from "@/components/silicon-ui/button/button";
import { serviceUrl } from "@/lib/client/api";
import { messageSpeechPath } from "@/lib/chat/api";
import { accountName, custodianWords, directParticipants, otherParticipants, sameAccount } from "@/lib/chat/address";
import type { AccountRef, ConversationSummary, Presence } from "@/lib/chat/types";
import { openDialog } from "../dialogs/store";
import { useChat } from "../shell/chat-context";
import { useDetails } from "../shell/details";
import { useMedia, usePinnedMessages } from "@/lib/chat/hooks";
import { plainPreview } from "@/lib/chat/markdown";
import type { Message } from "@/lib/chat/types";
import { AddressSection } from "./address-section";
import { GroupDetailsPanel } from "./group-details";
import { GroupSettingsPanel } from "./group-settings";
import { ButtonLink } from "@/components/foundation/button-link";
import { PersonRow, Profile, usePersonBasics } from "./person";
import { custodianOf, SiliconFacts } from "./silicon-facts";
import styles from "./details.module.css";

/** Before the conversation is known, a direct address still says who is in it. */
function othersOf(conversation: ConversationSummary | undefined, address: string, perspective: AccountRef): AccountRef[] {
  if (conversation) return otherParticipants(conversation, perspective);
  const pair = directParticipants(address);
  if (!pair) return [];
  const other = pair.find(id => id !== perspective.id) ?? pair[0];
  return [{ type: other.startsWith("si:") ? "silicon" : "carbon", id: other }];
}

type MediaKind = "all" | "files" | "audio" | "links";

function mediaEntries(messages: Message[], wanted: MediaKind, address: string): Array<{ url: string; name: string; kind: MediaKind }> {
  const seen = new Set<string>();
  const result: Array<{ url: string; name: string; kind: MediaKind }> = [];
  for (const message of messages) {
    const details = message.attachment_details ?? [];
    message.attachments.forEach((url, index) => {
      if (!url || seen.has(url)) return;
      const detail = details[index] as (typeof details[number] & { kind?: string }) | undefined;
      const contentType = detail?.content_type?.toLowerCase() ?? "";
      const describedFile = detail?.kind === "gif" || detail?.kind === "sticker" || !!detail?.name || !!detail?.content_type || detail?.size != null || detail?.width != null || detail?.height != null || detail?.duration_milliseconds != null;
      const kind: MediaKind = contentType.startsWith("audio/") || message.voice?.url === url ? "audio" : describedFile ? "files" : "links";
      if (wanted !== "all" && wanted !== kind) return;
      seen.add(url);
      result.push({ url, name: detail?.name || (kind === "audio" ? "Audio" : kind === "files" ? "File" : url), kind });
    });
    if (message.gif?.url && !seen.has(message.gif.url)) {
      seen.add(message.gif.url);
      if (wanted === "all" || wanted === "files") result.push({ url: message.gif.url, name: message.gif.title || "GIF", kind: "files" });
    }
    if (message.speech && (wanted === "all" || wanted === "audio")) {
      const url = serviceUrl(messageSpeechPath(address, message["message-id"]));
      if (!seen.has(url)) {
        seen.add(url);
        result.push({ url, name: "Spoken message", kind: "audio" });
      }
    }
  }
  return result;
}

function MediaIndex({ address }: { address: string }) {
  const [open, setOpen] = useState(false);
  const [kind, setKind] = useState<MediaKind>("all");
  const media = useMedia(address, kind, open);
  const entries = useMemo(() => mediaEntries(media.messages, kind, address), [media.messages, kind, address]);
  return (
    <section className={styles.section} aria-labelledby="conversation-media">
      <div className={styles.sectionHead}>
        <h3 id="conversation-media" className={styles.heading}>Media</h3>
        <Button size="sm" variant="ghost" onClick={() => setOpen(value => !value)} aria-expanded={open}>{open ? "Hide" : "Show all"}</Button>
      </div>
      {open ? (
        <>
          <div className={styles.mediaTabs} role="group" aria-label="Media type">
            {(["all", "files", "audio", "links"] as const).map(value => <Button key={value} size="xs" variant={kind === value ? "secondary" : "ghost"} onClick={() => setKind(value)}>{value[0]!.toUpperCase() + value.slice(1)}</Button>)}
          </div>
          {media.error ? <p className={styles.note}>Media could not be loaded.</p> : null}
          {media.isPending ? <p className={styles.note}>Loading media…</p> : null}
          {!media.isPending && !entries.length ? <p className={styles.note}>No {kind === "all" ? "files, audio or links" : kind} in this conversation.</p> : null}
          {entries.length ? (
            <ul className={styles.mediaList} role="list">
              {entries.map(entry => <li key={entry.url} className={styles.mediaItem}>
                {entry.kind === "audio" ? <Music size={15} aria-hidden="true" /> : entry.kind === "links" ? <Link2 size={15} aria-hidden="true" /> : <File size={15} aria-hidden="true" />}
                <a href={entry.url} target="_blank" rel="noreferrer" className={styles.mediaLink}>{entry.name}</a>
                <ExternalLink size={13} aria-hidden="true" />
              </li>)}
            </ul>
          ) : null}
          {media.hasNextPage ? <Button size="sm" variant="ghost" onClick={() => void media.fetchNextPage()}>Load more</Button> : null}
        </>
      ) : <p className={styles.note}>Files, audio and links shared here.</p>}
    </section>
  );
}

function PinnedMessagesIndex({ address, view, onJump }: { address: string; view: string | null; onJump?: (code: string) => void }) {
  const pinned = usePinnedMessages(address, view);
  if (pinned.isPending || pinned.error || !pinned.messages.length) return null;
  return (
    <section className={styles.section} aria-labelledby="conversation-pinned-messages">
      <div className={styles.sectionHead}>
        <h3 id="conversation-pinned-messages" className={styles.heading}>Pinned messages <span className={styles.count}>{pinned.messages.length}</span></h3>
      </div>
      <ul role="list" className={styles.pinnedList}>
        {pinned.messages.map(message => {
          const preview = plainPreview(message.message || message.voice_transcript || (message.attachments.length ? "Attachment" : "Pinned message"), 120);
          return <li key={message["message-id"]} className={styles.pinnedItem}>
            <Pin size={15} aria-hidden="true" />
            <button type="button" className={styles.pinnedButton} onClick={() => onJump?.(message["message-id"])}>{preview || "Pinned message"}</button>
          </li>;
        })}
      </ul>
      {pinned.hasNextPage ? <Button size="sm" variant="ghost" onClick={() => void pinned.fetchNextPage()}>Load more</Button> : null}
    </section>
  );
}

export function DetailsPanel({ conversation, address, presence, onJump }: { conversation: ConversationSummary | undefined; address: string; presence: Map<string, Presence>; onJump?: (code: string) => void }) {
  const { me, view, viewed, perspective, readOnly } = useChat();
  // The group whose settings are showing: another conversation opens on its details, as always.
  const [settingsFor, setSettingsFor] = useState<string | null>(null);
  const details = useDetails();
  const viewedName = viewed ? accountName(viewed) : view;
  const basics = usePersonBasics();
  const isGroup = address.startsWith("g:") || !!conversation?.group;
  const others = isGroup ? [] : othersOf(conversation, address, perspective);
  const single = others.length === 1 ? others[0]! : null;
  const invitePartner = single && !single.deleted && me.custodian_of.some(account => sameAccount(account, single)) ? single.id : me.account.id;
  const invite = () => {
    // A drawer or sheet steps aside for the form; its Info button stays available for focus on return.
    const returnFocusTo = details.mode === "wide" ? null : document.getElementById("conversation-info");
    if (details.mode !== "wide") details.setOpen(false);
    openDialog("invite-to-chat", { invitePartner, returnFocusTo });
  };
  // The custodian named in a Silicon's facts is not named again under "who else reads it".
  const named = single?.type === "silicon" ? custodianOf(single, conversation, me) : null;
  const custodians = (conversation?.visible_to_custodians ?? []).filter(custodian => !sameAccount(custodian, me.account) && !(named && named !== "you" && sameAccount(custodian, named)));

  // Owners only, and only where the service has permissions to set (an older one has none).
  const ownsGroup = isGroup && !readOnly && !!conversation?.group?.permissions && conversation.group.owners.some(owner => sameAccount(owner, perspective));
  if (ownsGroup && settingsFor === address) {
    return <GroupSettingsPanel address={address} onBack={() => { setSettingsFor(null); requestAnimationFrame(() => document.getElementById("group-settings-open")?.focus()); }} />;
  }

  return (
    <div className={styles.panel} data-details-panel="">
      {isGroup ? (
        <GroupDetailsPanel address={address} conversation={conversation} presence={presence} />
      ) : single ? (
        <>
          <Profile account={single} presence={presence.get(single.id)}>
            {!view ? <Button variant="secondary" onClick={invite}>
              <MessageSquarePlus size={16} strokeWidth={1.75} aria-hidden="true" />
              Invite to chat
            </Button> : null}
            {!view && !single.deleted && <ButtonLink size="sm" variant="ghost" prefetch={false} href={`/contacts?person=${encodeURIComponent(single.id)}`}>{single.trust ? "Edit contact" : "Save contact"}</ButtonLink>}
          </Profile>
          {single.type === "silicon" ? <SiliconFacts silicon={single} conversation={conversation} me={me} /> : null}
        </>
      ) : (
        <section className={styles.section} aria-labelledby="details-people">
          <h3 id="details-people" className={styles.heading}>People <span className={styles.count}>{(conversation?.participants.length ?? others.length + 1)}</span></h3>
          <ul role="list" className={styles.people}>
            {(conversation?.participants ?? others).map(account => (
              <PersonRow key={account.uuid ?? account.id} account={account} presence={presence.get(account.id)} notes={sameAccount(account, perspective) && !view ? ["You"] : []}
                custodian={custodianWords(account, perspective, view ? [] : me.custodian_of)} actions={basics(account)} />
            ))}
          </ul>
        </section>
      )}

      <AddressSection address={address} view={view} group={isGroup} />
      <PinnedMessagesIndex address={address} view={view} onJump={onJump} />
      <MediaIndex address={address} />

      {view || custodians.length ? (
        <section className={styles.section} aria-label="Who else reads it">
          {view ? <p className={styles.note}>You are reading {viewedName}&apos;s conversation as its custodian. You see it as {viewedName} does; nothing you do here is sent or marked read for it.</p> : null}
          {custodians.length ? (
            <p className={styles.note}>
              {custodians.map(custodian => `${accountName(custodian)} (${custodian.id})`).join(", ")} also {custodians.length === 1 ? "reads" : "read"} it, as the custodian of a Silicon here.
            </p>
          ) : null}
        </section>
      ) : null}

      {ownsGroup ? (
        <section className={styles.section} aria-label="Group settings">
          <Button id="group-settings-open" variant="secondary" className={styles.settingsOpen} onClick={() => setSettingsFor(address)}>
            <Settings2 size={16} strokeWidth={1.75} aria-hidden="true" />
            Group settings
            <ChevronRight size={16} strokeWidth={1.75} aria-hidden="true" />
          </Button>
          <p className={styles.note}>Who can change the name, description and picture, and who can invite. Only owners see this.</p>
        </section>
      ) : null}
    </div>
  );
}
