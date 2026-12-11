"use client";

/* eslint-disable @next/next/no-img-element -- custom emoji are the senders' own links, shown as they are (no image proxy). */

/**
 * The emoji picker: every Unicode emoji (lib/chat/emoji.ts loads them when it first opens), grouped as Unicode groups
 * them, with your recent picks and your own custom emoji first, a search over names and keywords, and a skin tone this
 * browser remembers. It reacts to a message (thread/reactions.tsx) and puts emoji in the message field (the composer).
 *
 * The keyboard: ↓ from the search goes into the grid, the arrows move as the emoji sit on screen (the GIF picker's
 * nextTile), Enter picks; Enter in the search picks the first match; Esc closes.
 */
import { memo, useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import Link from "next/link";
import * as PopoverPrimitive from "@radix-ui/react-popover";
import { Apple, Clock, Flag, Hand, Heart, Lightbulb, PawPrint, Plane, Smile, Sticker, Trophy } from "lucide-react";
import { Button } from "@/components/silicon-ui/button/button";
import { DropdownMenuContent, DropdownMenuRadioGroup, DropdownMenuRadioItem, DropdownMenuRoot, DropdownMenuTrigger } from "@/components/silicon-ui/dropdown-menu/dropdown-menu";
import { Popover, PopoverContent } from "@/components/silicon-ui/popover/popover";
import { SearchField } from "@/components/silicon-ui/search-field/search-field";
import { loadEmoji, recentEmoji, rememberEmoji, searchEmoji, setSkinTone, skinTone, withSkin, type EmojiGroup, type EmojiPick } from "@/lib/chat/emoji";
import { useCustomEmoji, useEmojiOffered } from "@/lib/chat/hooks";
import type { CustomEmoji } from "@/lib/chat/types";
import { displayUrl } from "@/lib/upload/display";
import { nextTile } from "../composer/gif-picker";
import styles from "./emoji.module.css";

/** What a picker opens above or beside (a point in the thread), or the button that opens and closes it. */
export const EmojiAnchor = PopoverPrimitive.Anchor;
export const EmojiTrigger = PopoverPrimitive.Trigger;

const SEARCH_ID = "emoji-search";
const TONE_WORDS = ["Default", "Light", "Medium-light", "Medium", "Medium-dark", "Dark"];
const GROUP_ICONS: Record<string, typeof Smile> = { recent: Clock, yours: Sticker, smileys: Smile, people: Hand, nature: PawPrint, food: Apple, travel: Plane, activities: Trophy, objects: Lightbulb, symbols: Heart, flags: Flag };

interface Tile {
  key: string;
  pick: EmojiPick;
  label: string;
}

interface Section {
  id: string;
  label: string;
  tiles: Tile[];
}

const customTile = (emoji: Pick<CustomEmoji, "name" | "image_url">): Tile => ({ key: `:${emoji.name}:`, pick: { emoji: `:${emoji.name}:`, imageUrl: emoji.image_url }, label: `:${emoji.name}:` });

const EmojiTile = memo(function EmojiTile({ tile, index, tabbable, onPick, onFocusTile }: { tile: Tile; index: number; tabbable: boolean; onPick: (pick: EmojiPick) => void; onFocusTile: (index: number) => void }) {
  return (
    <button type="button" className={styles.tile} data-sq="" data-emoji-tile="" tabIndex={tabbable ? 0 : -1} aria-label={tile.label} title={tile.label} onFocus={() => onFocusTile(index)} onClick={() => onPick(tile.pick)}>
      {tile.pick.imageUrl ? <img src={displayUrl(tile.pick.imageUrl)} alt="" loading="lazy" decoding="async" draggable={false} /> : tile.pick.emoji}
    </button>
  );
});

function SkinTone({ tone, onChange }: { tone: number; onChange: (tone: number) => void }) {
  return (
    <DropdownMenuRoot modal={false}>
      <DropdownMenuTrigger asChild>
        <button type="button" className={styles.skinButton} data-sq="" aria-label={`Skin tone: ${TONE_WORDS[tone]}`} title="Skin tone">{["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"][tone]}</button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" aria-label="Skin tone">
        <DropdownMenuRadioGroup value={String(tone)} onValueChange={value => onChange(Number(value))}>
          {TONE_WORDS.map((words, index) => (
            <DropdownMenuRadioItem key={words} value={String(index)} icon={<span aria-hidden="true">{["✋", "✋🏻", "✋🏼", "✋🏽", "✋🏾", "✋🏿"][index]}</span>}>{words}</DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
      </DropdownMenuContent>
    </DropdownMenuRoot>
  );
}

function EmojiPanel({ onPick }: { onPick: (pick: EmojiPick) => void }) {
  const [query, setQuery] = useState("");
  const [tone, setTone] = useState(skinTone);
  const [groups, setGroups] = useState<EmojiGroup[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [active, setActive] = useState(0);
  const [recent] = useState(recentEmoji);
  const scroller = useRef<HTMLDivElement>(null);
  const offered = useEmojiOffered();
  const mine = useCustomEmoji(offered).data?.items;

  useEffect(() => {
    let live = true;
    loadEmoji().then(loaded => { if (live) setGroups(loaded); }, () => { if (live) setFailed(true); });
    return () => { live = false; };
  }, [attempt]);

  const sections = useMemo<Section[]>(() => {
    const custom = mine ?? [];
    const words = query.trim().toLowerCase().replace(/:/g, "");
    if (words) {
      const yours = custom.filter(emoji => emoji.name.includes(words)).map(customTile);
      const found = groups ? searchEmoji(groups, words).map(entry => ({ key: entry.emoji, pick: { emoji: withSkin(entry, tone) }, label: entry.label })) : [];
      return [{ id: "results", label: "Results", tiles: [...yours, ...found] }];
    }
    // A recent custom emoji shows only while it is still yours (with its picture as it is now).
    const byName = new Map(custom.map(emoji => [`:${emoji.name}:`, emoji]));
    const labels = new Map((groups ?? []).flatMap(group => group.items.flatMap(entry => [entry.emoji, ...(entry.skins ?? [])].map(emoji => [emoji, entry.label] as const))));
    const recentTiles = recent.flatMap<Tile>(pick => {
      if (!pick.emoji.startsWith(":")) return [{ key: pick.emoji, pick, label: labels.get(pick.emoji) ?? pick.emoji }];
      const emoji = byName.get(pick.emoji);
      return emoji ? [customTile(emoji)] : [];
    });
    return [
      ...(recentTiles.length ? [{ id: "recent", label: "Recent", tiles: recentTiles }] : []),
      ...(custom.length ? [{ id: "yours", label: "Your emoji", tiles: custom.map(customTile) }] : []),
      ...(groups ?? []).map(group => ({ id: group.id, label: group.label, tiles: group.items.map(entry => ({ key: entry.emoji, pick: { emoji: withSkin(entry, tone) }, label: entry.label })) })),
    ];
  }, [groups, mine, query, recent, tone]);

  // Where each section's tiles start in the one list the keyboard walks.
  const starts = useMemo(() => {
    let start = 0;
    return sections.map(section => (start += section.tiles.length) - section.tiles.length);
  }, [sections]);
  const count = sections.reduce((total, section) => total + section.tiles.length, 0);
  const current = Math.min(active, Math.max(0, count - 1));
  const first = sections[0]?.tiles[0];

  const pick = useCallback((choice: EmojiPick) => {
    rememberEmoji(choice);
    onPick(choice);
  }, [onPick]);

  const tiles = () => Array.from(scroller.current?.querySelectorAll<HTMLButtonElement>("[data-emoji-tile]") ?? []);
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
    const section = document.getElementById(`emoji-section-${id}`);
    if (root && section) root.scrollTo({ top: section.offsetTop });
  };

  return (
    <div className={styles.body}>
      <div className={styles.top}>
        <SearchField
          id={SEARCH_ID}
          label="Search emoji"
          placeholder="Search emoji"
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
            } else if (event.key === "Enter" && query.trim() && first) {
              event.preventDefault();
              pick(first.pick);
            }
          }}
        />
        <SkinTone tone={tone} onChange={next => { setTone(next); setSkinTone(next); }} />
      </div>
      {query.trim() ? null : (
        <nav className={styles.tabs} aria-label="Emoji groups">
          {sections.map(section => {
            const Icon = GROUP_ICONS[section.id] ?? Smile;
            return (
              <button key={section.id} type="button" className={styles.tab} data-sq="" aria-label={section.label} title={section.label} onClick={() => jumpTo(section.id)}>
                <Icon size={16} strokeWidth={1.75} aria-hidden="true" />
              </button>
            );
          })}
        </nav>
      )}
      <div ref={scroller} className={styles.scroll} onKeyDown={onGridKey}>
        {sections.map((section, at) => (section.tiles.length ? (
          <section key={section.id} id={`emoji-section-${section.id}`} className={styles.section} aria-labelledby={`emoji-title-${section.id}`}>
            <h3 id={`emoji-title-${section.id}`} className={styles.sectionTitle}>{section.label}</h3>
            <div className={styles.grid} role="group" aria-labelledby={`emoji-title-${section.id}`}>
              {section.tiles.map((tile, offset) => (
                <EmojiTile key={`${section.id}-${tile.key}`} tile={tile} index={starts[at]! + offset} tabbable={starts[at]! + offset === current} onPick={pick} onFocusTile={setActive} />
              ))}
            </div>
          </section>
        ) : null))}
        {failed && !groups ? (
          <div className={styles.state} role="alert">
            <p>The emoji could not be loaded. Check the connection and try again.</p>
            <Button size="sm" variant="secondary" onClick={() => { setFailed(false); setAttempt(value => value + 1); }}>Try again</Button>
          </div>
        ) : !groups ? (
          <p className={styles.state} role="status">Loading emoji…</p>
        ) : !count ? (
          <p className={styles.state} role="status">No emoji for “{query.trim()}”.</p>
        ) : null}
      </div>
      {offered ? (
        <p className={styles.foot}>
          <span>Type <code>:name:</code> to send one of your own.</span>
          <Link href="/settings#emoji">Your emoji</Link>
        </p>
      ) : null}
    </div>
  );
}

export interface EmojiPickerProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPick: (pick: EmojiPick) => void;
  /** The anchor (<EmojiAnchor asChild>…</EmojiAnchor>) and whatever sits around it. */
  children: ReactNode;
  side?: "top" | "bottom";
  align?: "start" | "end";
  /** Where the keyboard goes when it closes without a pick having moved it (the field, the message). */
  onClosed?: () => void;
}

export function EmojiPicker({ open, onOpenChange, onPick, children, side = "top", align = "start", onClosed }: EmojiPickerProps) {
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      {children}
      <PopoverContent
        side={side}
        align={align}
        sideOffset={8}
        className={styles.panel}
        aria-label="Choose an emoji"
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
        {open ? <EmojiPanel onPick={onPick} /> : null}
      </PopoverContent>
    </Popover>
  );
}
