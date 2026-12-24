"use client";

/**
 * The sticker picker: the packs you have added, one after another, with the stickers you sent lately first, a strip of
 * the packs' first stickers to jump between them, and a search over pack names and the emoji each sticker stands for
 * (their names and keywords, from the emoji picker's own data). Picking a sticker sends it at once, as a message of
 * its own. The store and a new pack open from its foot (stickers-dialog.tsx).
 *
 * The keyboard: ↓ from the search goes into the grid, the arrows move as the stickers sit on screen (the GIF picker's
 * nextTile), Enter picks; Enter in the search picks the first match; Esc closes.
 */
import { memo, useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import * as PopoverPrimitive from "@radix-ui/react-popover";
import { Clock, Plus } from "lucide-react";
import { Button } from "@/components/silicon-ui/button/button";
import { Popover, PopoverContent } from "@/components/silicon-ui/popover/popover";
import { SearchField } from "@/components/silicon-ui/search-field/search-field";
import { loadEmoji } from "@/lib/chat/emoji";
import { useStickerPacks } from "@/lib/chat/hooks";
import { emojiWords, recentStickers, rememberSticker, searchStickers, stickersOf, stickerWords } from "@/lib/chat/stickers";
import type { MessageSticker } from "@/lib/chat/types";
import { nextTile } from "../composer/gif-picker";
import { openDialog } from "../dialogs/store";
import { plainFailure } from "../thread/thread-model";
import { StickerImage } from "./sticker-image";
import styles from "./stickers.module.css";

/** The button that opens and closes the picker. */
export const StickerTrigger = PopoverPrimitive.Trigger;

const SEARCH_ID = "sticker-search";

interface Section {
  id: string;
  label: string;
  stickers: MessageSticker[];
}

const StickerTile = memo(function StickerTile({ sticker, label, index, tabbable, onPick, onFocusTile }: { sticker: MessageSticker; label: string; index: number; tabbable: boolean; onPick: (sticker: MessageSticker) => void; onFocusTile: (index: number) => void }) {
  return (
    <button type="button" className={styles.tile} data-sq="" data-sticker-tile="" tabIndex={tabbable ? 0 : -1} aria-label={label} title={label} onFocus={() => onFocusTile(index)} onClick={() => onPick(sticker)}>
      <StickerImage sticker={sticker} />
    </button>
  );
});

function StickerPanel({ onPick, onLeave }: { onPick: (sticker: MessageSticker) => void; /** The store or a new pack was asked for: the picker closes. */ onLeave: (view: "store" | "new") => void }) {
  const packs = useStickerPacks();
  const [query, setQuery] = useState("");
  const [active, setActive] = useState(0);
  const [recent] = useState(recentStickers);
  const [wordsOf, setWordsOf] = useState<((emoji: string) => string[]) | null>(null);
  const scroller = useRef<HTMLDivElement>(null);
  const words = query.trim();

  // The emoji's names are a large file: asked for when a search starts, not when the picker opens.
  useEffect(() => {
    if (!words || wordsOf) return;
    let live = true;
    loadEmoji().then(groups => { if (live) setWordsOf(() => emojiWords(groups)); }, () => undefined);
    return () => { live = false; };
  }, [words, wordsOf]);

  const items = packs.data?.items;
  const sections = useMemo<Section[]>(() => {
    const list = items ?? [];
    if (words) return [{ id: "results", label: "Results", stickers: searchStickers(list, words, wordsOf ?? undefined) }];
    return [
      ...(recent.length ? [{ id: "recent", label: "Recent", stickers: recent }] : []),
      ...list.filter(pack => pack.stickers.length).map(pack => ({ id: pack.id, label: pack.name, stickers: stickersOf(pack) })),
    ];
  }, [items, recent, words, wordsOf]);

  // Where each section's tiles start in the one list the keyboard walks.
  const starts = useMemo(() => {
    let start = 0;
    return sections.map(section => (start += section.stickers.length) - section.stickers.length);
  }, [sections]);
  const count = sections.reduce((total, section) => total + section.stickers.length, 0);
  const current = Math.min(active, Math.max(0, count - 1));
  const first = sections[0]?.stickers[0];

  const pick = useCallback((sticker: MessageSticker) => {
    rememberSticker(sticker);
    onPick(sticker);
  }, [onPick]);

  const tiles = () => Array.from(scroller.current?.querySelectorAll<HTMLButtonElement>("[data-sticker-tile]") ?? []);
  const onGridKey = (event: KeyboardEvent<HTMLDivElement>) => {
    if (!["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    const list = tiles();
    const index = list.indexOf(document.activeElement as HTMLButtonElement);
    if (index < 0) return;
    event.preventDefault();
    const next = nextTile(list.map(tile => tile.getBoundingClientRect()), index, event.key);
    if (next >= 0) list[next]?.focus();
    else if (event.key === "ArrowUp") document.getElementById(SEARCH_ID)?.focus();
  };
  const jumpTo = (id: string) => {
    const root = scroller.current;
    const section = document.getElementById(`sticker-section-${id}`);
    if (root && section) root.scrollTo({ top: section.offsetTop });
  };

  return (
    <div className={styles.body}>
      <SearchField
        id={SEARCH_ID}
        label="Search stickers"
        placeholder="Search stickers"
        value={query}
        autoComplete="off"
        maxLength={40}
        onValueChange={value => {
          setQuery(value);
          setActive(0);
          scroller.current?.scrollTo({ top: 0 });
        }}
        onKeyDown={event => {
          if (event.key === "ArrowDown" && count) {
            event.preventDefault();
            tiles()[current]?.focus();
          } else if (event.key === "Enter" && words && first) {
            event.preventDefault();
            pick(first);
          }
        }}
      />
      {words ? null : (
        <nav className={styles.tabs} aria-label="Sticker packs">
          {sections.map(section => (
            <button key={section.id} type="button" className={styles.tab} data-sq="" aria-label={section.label} title={section.label} onClick={() => jumpTo(section.id)}>
              {section.id === "recent" ? <Clock size={18} strokeWidth={1.75} aria-hidden="true" /> : <StickerImage sticker={section.stickers[0]!} />}
            </button>
          ))}
          <button type="button" className={styles.tab} data-sq="" aria-label="Find more sticker packs" title="Find more sticker packs" onClick={() => onLeave("store")}>
            <Plus size={18} strokeWidth={1.75} aria-hidden="true" />
          </button>
        </nav>
      )}
      <div ref={scroller} className={styles.scroll} onKeyDown={onGridKey}>
        {sections.map((section, at) => (section.stickers.length ? (
          <section key={section.id} id={`sticker-section-${section.id}`} className={styles.section} aria-labelledby={`sticker-title-${section.id}`}>
            <h3 id={`sticker-title-${section.id}`} className={styles.sectionTitle}>{section.label}</h3>
            <div className={styles.grid} role="group" aria-labelledby={`sticker-title-${section.id}`}>
              {section.stickers.map((sticker, offset) => (
                <StickerTile key={`${section.id}-${sticker.id}`} sticker={sticker} label={section.id === "recent" || section.id === "results" ? stickerWords(sticker) : `${stickerWords(sticker)}, ${section.label}`}
                  index={starts[at]! + offset} tabbable={starts[at]! + offset === current} onPick={pick} onFocusTile={setActive} />
              ))}
            </div>
          </section>
        ) : null))}
        {packs.error && !items ? (
          <div className={styles.state} role="alert">
            <p>Your stickers could not be loaded: {plainFailure(packs.error).message}</p>
            <Button size="sm" variant="secondary" onClick={() => void packs.refetch()}>Try again</Button>
          </div>
        ) : !items ? (
          <p className={styles.state} role="status">Loading your stickers…</p>
        ) : !count ? (
          <p className={styles.state} role="status">{words ? `No stickers for “${words}” in your packs. The store has more.` : "You have no sticker packs. Add some from the store."}</p>
        ) : null}
      </div>
      <p className={styles.foot}>
        <Button size="sm" variant="ghost" onClick={() => onLeave("store")}>Sticker store</Button>
        <Button size="sm" variant="ghost" onClick={() => onLeave("new")}>New pack</Button>
      </p>
    </div>
  );
}

export interface StickerPickerProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  /** The sticker to send. */
  onPick: (sticker: MessageSticker) => void;
  /** The trigger (<StickerTrigger asChild>…</StickerTrigger>). */
  children: ReactNode;
  /** Where the keyboard goes when it closes without a pick having moved it (the field). */
  onClosed?: () => void;
}

export function StickerPicker({ open, onOpenChange, onPick, children, onClosed }: StickerPickerProps) {
  // The dialog opens from the trigger, so focus comes back to it when the dialog closes.
  const trigger = useRef<HTMLElement | null>(null);
  return (
    <Popover open={open} onOpenChange={next => { if (next) trigger.current = document.activeElement instanceof HTMLElement ? document.activeElement : null; onOpenChange(next); }}>
      {children}
      <PopoverContent
        side="top"
        align="end"
        sideOffset={8}
        className={styles.panel}
        aria-label="Choose a sticker"
        onOpenAutoFocus={event => {
          event.preventDefault();
          requestAnimationFrame(() => document.getElementById(SEARCH_ID)?.focus());
        }}
        onCloseAutoFocus={event => {
          event.preventDefault();
          const active = document.activeElement;
          if (!active || active === document.body) onClosed?.();
        }}
      >
        {open ? <StickerPanel onPick={onPick} onLeave={view => { onOpenChange(false); openDialog("stickers", { stickers: view, returnFocusTo: trigger.current }); }} /> : null}
      </PopoverContent>
    </Popover>
  );
}
