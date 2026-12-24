"use client";

/**
 * Stickers, in one dialog with three views:
 *
 * - the store (`/c?stickers=store`): the packs DM offers and the ones accounts published, with a search, and "Your
 *   packs" for the ones you made, published or not;
 * - one pack (`/c?stickers=<id>`, where its link /stickers/<id> lands, and where pressing a sticker in a conversation
 *   goes): every sticker in it, and Add or Remove. Whoever made it also renames it, publishes it, adds and removes
 *   stickers, and deletes it;
 * - a new pack (`/c?stickers=new`): a name and at least one picture. One sticker is a pack.
 *
 * Any pack can be added by whoever has its link; publishing only lists it in the store. Pictures are uploaded to
 * Silicon Briefcase as attachments are, or named by an https link.
 */
import { useEffect, useRef, useState } from "react";
import { useInfiniteQuery, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { ArrowLeft, Link as LinkIcon, Plus, X } from "lucide-react";
import { Button } from "@/components/silicon-ui/button/button";
import { Dialog, DialogContent } from "@/components/silicon-ui/dialog/dialog";
import { HoldToConfirm } from "@/components/silicon-ui/hold-to-confirm/hold-to-confirm";
import { Input } from "@/components/silicon-ui/input/input";
import { SearchField } from "@/components/silicon-ui/search-field/search-field";
import SegmentedControl from "@/components/silicon-ui/segmented-control/segmented-control";
import { Switch } from "@/components/silicon-ui/switch/switch";
import { Textarea } from "@/components/silicon-ui/textarea/textarea";
import { ErrorAlert } from "@/components/foundation/feedback/error-alert";
import { accountName } from "@/lib/chat/address";
import { addSticker, addStickerPack, createStickerPack, deleteStickerPack, getStickerPack, removeSticker, removeStickerPack, stickerStore, updateStickerPack } from "@/lib/chat/api";
import { useStickersOffered } from "@/lib/chat/hooks";
import { chatKeys } from "@/lib/chat/keys";
import { stickerCount, stickerWords } from "@/lib/chat/stickers";
import type { Sticker, StickerPack } from "@/lib/chat/types";
import { ApiError } from "@/lib/errors";
import { notify } from "@/lib/notify";
import { uploadFile } from "@/lib/upload/client";
import { copyText } from "../details/person";
import { ReadOnlyNote } from "../dialogs/new-conversation-dialog";
import { useShowWhenSet } from "../dialogs/show-when-set";
import { closeDialog, returnFocus, stickersOpening } from "../dialogs/store";
import { useChat } from "../shell/chat-context";
import { plainFailure } from "../thread/thread-model";
import { StickerImage } from "./sticker-image";
import dialogs from "../dialogs/dialogs.module.css";
import styles from "./stickers.module.css";

/** A sticker shows at 160 px: a larger file only slows every conversation it is sent in. */
const MAX_PICTURE_BYTES = 2 * 1024 * 1024;
const MAX_STICKERS = 120;
const PAGE = 20;
const SEARCH = "sticker-store-search";
const NAME = "sticker-pack-name";

const byline = (pack: StickerPack): string => (pack.owner ? `by ${accountName(pack.owner)}` : "by DM");

/** Your packs, the store's pages and every pack read so far are asked for again after a change. */
const refresh = (queryClient: QueryClient) =>
  Promise.all([["dm", "stickers"], ["dm", "sticker-store"], ["dm", "sticker-pack"]].map(queryKey => queryClient.invalidateQueries({ queryKey })));

function useTogglePack() {
  const queryClient = useQueryClient();
  const [busy, setBusy] = useState<string | null>(null);
  const toggle = async (pack: StickerPack) => {
    if (busy) return;
    setBusy(pack.id);
    try {
      if (pack.installed) await removeStickerPack(pack.id);
      else await addStickerPack(pack.id);
      await refresh(queryClient);
      notify.success(pack.installed ? `Removed ${pack.name}` : `Added ${pack.name}`, pack.installed ? "The stickers you sent from it stay as they are." : "Its stickers are in your sticker picker now.");
    } catch (failure) {
      notify.error(plainFailure(failure), pack.installed ? `${pack.name} was not removed` : `${pack.name} was not added`);
    } finally {
      setBusy(null);
    }
  };
  return { busy, toggle };
}

/* The store ---------------------------------------------------------------------------------------------------------- */

function Store({ onOpen, onNew }: { onOpen: (id: string) => void; onNew: () => void }) {
  const [query, setQuery] = useState("");
  const [search, setSearch] = useState("");
  const [mine, setMine] = useState(false);
  const { busy, toggle } = useTogglePack();
  useEffect(() => {
    const timer = setTimeout(() => setSearch(query.trim()), 300);
    return () => clearTimeout(timer);
  }, [query]);
  const pages = useInfiniteQuery({
    queryKey: chatKeys.stickerStore(search, mine),
    queryFn: ({ pageParam, signal }) => stickerStore({ q: search, mine, offset: pageParam, limit: PAGE }, signal),
    initialPageParam: 0,
    getNextPageParam: last => (last.offset + last.items.length < last.total ? last.offset + last.items.length : undefined),
    staleTime: 30_000,
    meta: { toast: false },
  });
  const packs = pages.data?.pages.flatMap(page => page.items) ?? [];
  return (
    <div className={styles.store}>
      <div className={styles.storeTop}>
        <SearchField id={SEARCH} label="Search sticker packs" placeholder="Search sticker packs" value={query} onValueChange={setQuery} autoComplete="off" maxLength={64} />
        <Button variant="secondary" onClick={onNew}><Plus size={16} strokeWidth={1.9} aria-hidden="true" />New pack</Button>
      </div>
      <SegmentedControl label="Which packs" options={[{ value: "all", label: "All packs" }, { value: "mine", label: "Your packs" }]} value={mine ? "mine" : "all"} onValueChange={value => setMine(value === "mine")} />
      {pages.error && !packs.length ? (
        <div className={styles.state} role="alert">
          <p>The packs could not be loaded: {plainFailure(pages.error).message}</p>
          <Button size="sm" variant="secondary" onClick={() => void pages.refetch()}>Try again</Button>
        </div>
      ) : pages.isPending ? (
        <p className={styles.state} role="status">Loading the packs…</p>
      ) : !packs.length ? (
        <p className={styles.state} role="status">{search ? `No packs for “${search}”.` : mine ? "You have not made a pack yet. One sticker is enough to start one." : "No packs yet."}</p>
      ) : (
        <ul className={styles.packs} role="list" aria-label={mine ? "Your packs" : "Sticker packs"}>
          {packs.map(pack => (
            <li key={pack.id} className={styles.pack}>
              <button type="button" className={styles.packOpen} data-sq="" onClick={() => onOpen(pack.id)} aria-label={`${pack.name}, ${stickerCount(pack.stickers.length)}, ${byline(pack)}. See the pack.`}>
                <span className={styles.packName}>{pack.name}{pack.editable && !pack.published ? <span className={styles.badge}>Not in the store</span> : null}</span>
                <span className={styles.packMeta}>{stickerCount(pack.stickers.length)} · {byline(pack)}</span>
                <span className={styles.packPreview} aria-hidden="true">
                  {pack.stickers.slice(0, 5).map(sticker => <StickerImage key={sticker.id} sticker={sticker} />)}
                </span>
              </button>
              <Button size="sm" variant={pack.installed ? "ghost" : "primary"} loading={busy === pack.id} onClick={() => void toggle(pack)} aria-label={`${pack.installed ? "Remove" : "Add"} ${pack.name}`}>{pack.installed ? "Remove" : "Add"}</Button>
            </li>
          ))}
        </ul>
      )}
      {pages.hasNextPage ? <div><Button variant="secondary" loading={pages.isFetchingNextPage} onClick={() => void pages.fetchNextPage()}>Show more packs</Button></div> : null}
    </div>
  );
}

/* Pictures on their way to becoming stickers --------------------------------------------------------------------- */

interface Draft {
  key: string;
  name: string;
  /** The picture still to upload; gone once `url` is its uploaded address (a retry never uploads twice). */
  file?: File;
  url?: string;
  preview: string;
  emoji: string;
}

function StickerDrafts({ drafts, onChange, problem, onProblem }: { drafts: Draft[]; onChange: (update: (drafts: Draft[]) => Draft[]) => void; problem?: string; onProblem: (problem: string | undefined) => void }) {
  const fileInput = useRef<HTMLInputElement>(null);
  const [link, setLink] = useState("");
  // The previews are this page's own addresses for the chosen files: given back when the form goes.
  const previews = useRef(new Set<string>());
  useEffect(() => {
    const made = previews.current;
    return () => made.forEach(url => URL.revokeObjectURL(url));
  }, []);
  const addLink = () => {
    const url = link.trim();
    if (!/^https:\/\/\S+$/i.test(url)) {
      onProblem("The link must start with https://.");
      return;
    }
    onChange(list => [...list, { key: crypto.randomUUID(), name: url, url, preview: url, emoji: "" }]);
    setLink("");
    onProblem(undefined);
  };
  return (
    <div className={styles.drafts}>
      <div className={styles.draftAdd}>
        <Button type="button" variant="secondary" onClick={() => fileInput.current?.click()}>Choose pictures</Button>
        <input ref={fileInput} type="file" multiple accept="image/png,image/gif,image/webp,image/jpeg,image/avif" hidden tabIndex={-1} onChange={event => {
          const chosen = Array.from(event.target.files ?? []);
          event.target.value = "";
          const fitting = chosen.filter(file => file.size <= MAX_PICTURE_BYTES);
          onProblem(fitting.length < chosen.length ? "A sticker's picture must be under 2 MB: it shows small, and a larger file only slows the conversation." : undefined);
          onChange(list => [...list, ...fitting.map(file => {
            const preview = URL.createObjectURL(file);
            previews.current.add(preview);
            return { key: crypto.randomUUID(), name: file.name, file, preview, emoji: "" };
          })]);
        }} />
        <span className={dialogs.quiet}>Square pictures with a clear background look best. PNG, WebP, GIF, JPEG or AVIF, under 2 MB each.</span>
      </div>
      <div className={styles.linkRow}>
        <Input label="Or a picture's link" placeholder="https://…" value={link} inputMode="url" autoComplete="off" spellCheck={false} error={problem}
          onChange={event => { setLink(event.target.value); onProblem(undefined); }}
          onKeyDown={event => { if (event.key === "Enter" && link.trim()) { event.preventDefault(); addLink(); } }} />
        <Button type="button" variant="secondary" disabled={!link.trim()} onClick={addLink}>Add link</Button>
      </div>
      {drafts.length ? (
        <ul className={styles.draftList} role="list" aria-label="Pictures to add">
          {drafts.map(draft => (
            <li key={draft.key} className={styles.draft}>
              <span className={styles.draftPicture}>
                {draft.preview.startsWith("blob:") ? (
                  // eslint-disable-next-line @next/next/no-img-element -- this page's own preview of the chosen file
                  <img src={draft.preview} alt="" />
                ) : <StickerImage sticker={{ image_url: draft.preview, emoji: draft.emoji }} />}
              </span>
              <span className={styles.draftName}>{draft.name}</span>
              <Input label="Emoji" className={styles.draftEmoji} placeholder="😀" value={draft.emoji} maxLength={16} autoComplete="off" aria-label={`The emoji ${draft.name} stands for (optional)`}
                onChange={event => onChange(list => list.map(item => (item.key === draft.key ? { ...item, emoji: event.target.value } : item)))} />
              <Button type="button" variant="ghost" size="sm" aria-label={`Leave out ${draft.name}`} onClick={() => onChange(list => list.filter(item => item.key !== draft.key))}><X size={16} strokeWidth={1.9} aria-hidden="true" /></Button>
            </li>
          ))}
        </ul>
      ) : null}
    </div>
  );
}

/** A draft as the service takes it, uploading its file first when it still has one. */
async function ready(draft: Draft, keep: (url: string) => void): Promise<{ image_url: string; emoji?: string }> {
  let url = draft.url;
  if (!url) {
    url = (await uploadFile(draft.file!, { name: draft.name })).url;
    keep(url);
  }
  const emoji = draft.emoji.trim();
  return { image_url: url, ...(emoji ? { emoji } : {}) };
}

/* A new pack --------------------------------------------------------------------------------------------------------- */

function NewPack({ onCreated, onCancel }: { onCreated: (pack: StickerPack) => void; onCancel: () => void }) {
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [published, setPublished] = useState(false);
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [problems, setProblems] = useState<{ name?: string; pictures?: string }>({});
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const errorBox = useShowWhenSet<HTMLDivElement>(error);
  const attempt = useRef<{ body: string; key: string } | null>(null);

  const submit = async () => {
    if (busy) return;
    const nameProblem = name.trim() ? undefined : "Give the pack a name, such as Office cats.";
    const picturesProblem = !drafts.length ? "Add at least one picture: one sticker is a pack." : drafts.length > MAX_STICKERS ? `A pack holds up to ${MAX_STICKERS} stickers. Leave out ${drafts.length - MAX_STICKERS}.` : undefined;
    setProblems({ name: nameProblem, pictures: picturesProblem });
    if (nameProblem) document.getElementById(NAME)?.focus();
    if (nameProblem || picturesProblem) return;
    setError(null);
    try {
      const stickers = [];
      for (const [at, draft] of drafts.entries()) {
        if (!draft.url) setBusy(`Uploading ${at + 1} of ${drafts.length}…`);
        stickers.push(await ready(draft, url => setDrafts(list => list.map(item => (item.key === draft.key ? { ...item, url, file: undefined } : item)))));
      }
      setBusy("Creating…");
      const body = { name: name.trim(), description: description.trim(), published, stickers };
      const signature = JSON.stringify(body);
      if (attempt.current?.body !== signature) attempt.current = { body: signature, key: crypto.randomUUID() };
      const pack = await createStickerPack(body, attempt.current.key);
      await refresh(queryClient);
      notify.success(`Made ${pack.name}`, "It is in your sticker picker. Share its link, or send a sticker from it: whoever gets one can add the pack.");
      onCreated(pack);
    } catch (failure) {
      setError(ApiError.from(failure));
      setBusy(null);
    }
  };

  return (
    <form className={dialogs.form} noValidate onSubmit={event => { event.preventDefault(); void submit(); }}>
      <Input id={NAME} label="Name" value={name} maxLength={64} required autoComplete="off" placeholder="Office cats" error={problems.name}
        onChange={event => { setName(event.target.value); setProblems(current => ({ ...current, name: undefined })); }} />
      <Textarea label="Description" description="Optional: what the pack is." value={description} maxLength={280} rows={2} onChange={event => setDescription(event.target.value)} />
      <StickerDrafts drafts={drafts} onChange={update => setDrafts(update)} problem={problems.pictures} onProblem={pictures => setProblems(current => ({ ...current, pictures }))} />
      <div className={styles.switchRow}>
        <Switch label="Show it in the sticker store" checked={published} onCheckedChange={setPublished} aria-describedby="sticker-publish-note" />
        <span id="sticker-publish-note" className={dialogs.quiet}>Whoever has the pack&apos;s link, or gets one of its stickers, can add it either way.</span>
      </div>
      {error ? <div ref={errorBox}><ErrorAlert error={error} title="The pack was not created" /></div> : null}
      <div className={dialogs.actions}>
        <Button type="button" variant="ghost" onClick={onCancel}>Cancel</Button>
        <Button type="submit" loading={!!busy}>{busy ?? "Create pack"}</Button>
      </div>
    </form>
  );
}

/* One pack ----------------------------------------------------------------------------------------------------------- */

/** What only the account that made the pack sees: its name and place in the store, more stickers, and deleting it. */
function PackTools({ pack, onGone }: { pack: StickerPack; onGone: () => void }) {
  const queryClient = useQueryClient();
  const [name, setName] = useState(pack.name);
  const [description, setDescription] = useState(pack.description);
  const [published, setPublished] = useState(pack.published);
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [problem, setProblem] = useState<string | undefined>();
  const [busy, setBusy] = useState<"saving" | "adding" | null>(null);
  const [deleted, setDeleted] = useState(false);
  const [error, setError] = useState<{ title: string; error: ApiError } | null>(null);
  const errorBox = useShowWhenSet<HTMLDivElement>(error);
  const changed = name.trim() !== pack.name || description.trim() !== pack.description || published !== pack.published;
  const keep = (next: StickerPack) => queryClient.setQueryData(chatKeys.stickerPack(pack.id), next);

  const save = async () => {
    if (busy || !changed) return;
    setBusy("saving");
    setError(null);
    try {
      keep(await updateStickerPack(pack.id, { name: name.trim(), description: description.trim(), published }));
      await refresh(queryClient);
      notify.success("Pack saved", published ? "It is in the sticker store." : "It is not in the store. Its link still works.");
    } catch (failure) {
      setError({ title: "The pack was not saved", error: ApiError.from(failure) });
    } finally {
      setBusy(null);
    }
  };

  const add = async () => {
    if (busy) return;
    if (!drafts.length) {
      setProblem("Choose a picture, or add its link.");
      return;
    }
    setBusy("adding");
    setError(null);
    try {
      // One at a time: each that is in leaves the list, so a failure keeps only what is still to add.
      for (const draft of drafts) {
        const sticker = await ready(draft, url => setDrafts(list => list.map(item => (item.key === draft.key ? { ...item, url, file: undefined } : item))));
        keep(await addSticker(pack.id, sticker));
        setDrafts(list => list.filter(item => item.key !== draft.key));
      }
      await refresh(queryClient);
    } catch (failure) {
      setError({ title: "Not every sticker was added", error: ApiError.from(failure) });
    } finally {
      setBusy(null);
    }
  };

  return (
    <section className={styles.tools} aria-labelledby="sticker-tools-title">
      <h3 id="sticker-tools-title" className={styles.toolsTitle}>Your pack</h3>
      <form className={styles.toolsForm} noValidate onSubmit={event => { event.preventDefault(); void save(); }}>
        <Input label="Name" value={name} maxLength={64} required autoComplete="off" onChange={event => setName(event.target.value)} />
        <Textarea label="Description" value={description} maxLength={280} rows={2} onChange={event => setDescription(event.target.value)} />
        <div className={styles.switchRow}>
          <Switch label="Show it in the sticker store" checked={published} onCheckedChange={setPublished} />
        </div>
        <div><Button type="submit" variant="secondary" disabled={!changed || !name.trim()} loading={busy === "saving"}>Save changes</Button></div>
      </form>
      <form className={styles.toolsForm} noValidate onSubmit={event => { event.preventDefault(); void add(); }}>
        <h4 className={styles.toolsTitle}>Add stickers</h4>
        <StickerDrafts drafts={drafts} onChange={update => setDrafts(update)} problem={problem} onProblem={setProblem} />
        {drafts.length ? <div><Button type="submit" loading={busy === "adding"}>{drafts.length === 1 ? "Add the sticker" : `Add ${drafts.length} stickers`}</Button></div> : null}
      </form>
      {error ? <div ref={errorBox}><ErrorAlert error={error.error} title={error.title} /></div> : null}
      <div className={styles.danger}>
        <span className={dialogs.quiet}>Deleting the pack takes it from everyone&apos;s picker. Stickers already sent stay in their conversations.</span>
        <HoldToConfirm label="Hold to delete the pack" confirmedLabel="Deleted" tone="danger" confirmed={deleted}
          onConfirm={() => {
            setDeleted(true);
            setError(null);
            deleteStickerPack(pack.id).then(
              async () => {
                queryClient.removeQueries({ queryKey: chatKeys.stickerPack(pack.id) });
                await refresh(queryClient);
                notify.success(`Deleted ${pack.name}`, "Stickers already sent from it stay as they are.");
                onGone();
              },
              failure => {
                setDeleted(false);
                setError({ title: "The pack was not deleted", error: ApiError.from(failure) });
              },
            );
          }} />
      </div>
    </section>
  );
}

function Pack({ id, onStore }: { id: string; onStore: () => void }) {
  const queryClient = useQueryClient();
  const { busy, toggle } = useTogglePack();
  const [removing, setRemoving] = useState<string | null>(null);
  const query = useQuery({ queryKey: chatKeys.stickerPack(id), queryFn: ({ signal }) => getStickerPack(id, signal), retry: false, staleTime: 30_000, meta: { toast: false } });
  const pack = query.data;

  if (query.error && !pack) {
    const failure = plainFailure(query.error);
    return (
      <div className={styles.state} role="alert">
        <p>{failure.status === 404 ? "This sticker pack is gone: whoever made it deleted it. Stickers already sent from it stay as they are." : `The pack could not be loaded: ${failure.message}`}</p>
        <Button size="sm" variant="secondary" onClick={onStore}>See the sticker store</Button>
      </div>
    );
  }
  if (!pack) return <p className={styles.state} role="status">Loading the pack…</p>;

  const remove = async (sticker: Sticker) => {
    if (removing) return;
    setRemoving(sticker.id);
    try {
      queryClient.setQueryData(chatKeys.stickerPack(id), await removeSticker(id, sticker.id));
      await refresh(queryClient);
    } catch (failure) {
      notify.error(plainFailure(failure), "The sticker was not removed");
    } finally {
      setRemoving(null);
    }
  };

  return (
    <div className={styles.packView}>
      <div className={styles.packHead}>
        <p className={dialogs.text}>
          {pack.description ? <>{pack.description}<br /></> : null}
          <span className={styles.packMeta}>
            {stickerCount(pack.stickers.length)} · {pack.credit ?? byline(pack)}
            {pack.installs ? ` · added by ${pack.installs === 1 ? "1 account" : `${pack.installs} accounts`}` : ""}
            {pack.editable && !pack.published ? " · not in the store" : ""}
          </span>
        </p>
        <div className={styles.packActions}>
          <Button variant={pack.installed ? "secondary" : "primary"} loading={busy === pack.id} onClick={() => void toggle(pack)}>{pack.installed ? "Remove from my stickers" : "Add to my stickers"}</Button>
          {pack.link ? <Button variant="ghost" onClick={() => void copyText(pack.link!, "Pack link")}><LinkIcon size={16} strokeWidth={1.9} aria-hidden="true" />Copy link</Button> : null}
        </div>
      </div>
      <ul className={styles.packGrid} role="list" aria-label={`The stickers in ${pack.name}`}>
        {pack.stickers.map(sticker => (
          <li key={sticker.id} className={styles.packSticker}>
            <StickerImage sticker={sticker} label={stickerWords(sticker)} />
            {pack.editable && pack.stickers.length > 1 ? (
              <button type="button" className={styles.stickerRemove} data-sq="" disabled={removing === sticker.id} aria-label={`Remove ${stickerWords(sticker)} from the pack`} title="Remove from the pack" onClick={() => void remove(sticker)}>
                <X size={14} strokeWidth={2} aria-hidden="true" />
              </button>
            ) : null}
          </li>
        ))}
      </ul>
      {pack.editable ? <PackTools key={pack.id} pack={pack} onGone={onStore} /> : null}
      <div><Button variant="ghost" onClick={onStore}><ArrowLeft size={16} strokeWidth={1.9} aria-hidden="true" />Sticker store</Button></div>
    </div>
  );
}

/* The dialog --------------------------------------------------------------------------------------------------------- */

export function StickersDialog({ open }: { open: boolean }) {
  const { view: viewing } = useChat();
  const offered = useStickersOffered();
  const queryClient = useQueryClient();
  // "store", "new", or a pack's id. Each opening starts where it was asked to (dialogs/store.ts).
  const [view, setView] = useState("store");
  const [seen, setSeen] = useState(false);
  if (open !== seen) {
    setSeen(open);
    if (open) setView(stickersOpening());
  }
  const isPack = view !== "store" && view !== "new";
  // The same question the pack's view asks (one request): here for its name, the dialog's title.
  const pack = useQuery({ queryKey: chatKeys.stickerPack(view), queryFn: ({ signal }) => getStickerPack(view, signal), enabled: open && isPack && offered && !viewing, retry: false, staleTime: 30_000, meta: { toast: false } }).data;
  const title = view === "store" ? "Sticker store" : view === "new" ? "New sticker pack" : pack?.name ?? "Sticker pack";
  const description = view === "store" ? "Add packs to your stickers, or make your own." : view === "new" ? "One sticker is enough. You can add more later." : "Every sticker in the pack. Add it to send them yourself.";
  return (
    <Dialog open={open} onOpenChange={next => { if (!next) closeDialog("stickers"); }}>
      <DialogContent title={title} description={description} className={`${dialogs.dialog} ${styles.dialog}`}
        onOpenAutoFocus={event => {
          // The store starts in its search; the other views (and a note in its place) keep the dialog's own focus.
          const search = view === "store" ? document.getElementById(SEARCH) : null;
          if (!search) return;
          event.preventDefault();
          search.focus();
        }}
        onCloseAutoFocus={returnFocus}>
        {viewing ? <ReadOnlyNote view={viewing} what="Add and make sticker packs" />
          : !offered ? <p className={dialogs.text}>This DM service does not take stickers yet.</p>
          : view === "store" ? <Store onOpen={setView} onNew={() => setView("new")} />
          : view === "new" ? <NewPack onCreated={made => { queryClient.setQueryData(chatKeys.stickerPack(made.id), made); setView(made.id); }} onCancel={() => setView("store")} />
          : <Pack key={view} id={view} onStore={() => setView("store")} />}
      </DialogContent>
    </Dialog>
  );
}
