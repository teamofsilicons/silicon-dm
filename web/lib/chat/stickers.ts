/**
 * Stickers (DM 0.19): pictures sent as messages of their own, kept in packs.
 *
 * - The packs DM itself offers are served by this website (`public/sticker-art`, built by
 *   scripts/build-sticker-packs.py); the service names them by the production site's address, so here they load from
 *   this site's own copy, whichever deployment this is. Any other sticker is a sender's own link, shown as attachments
 *   are (`displayUrl`).
 * - Recent stickers are this browser's (lib/chat/storage.ts), newest first.
 * - The picker's search looks at pack names and at the names and keywords of the emoji each sticker stands for.
 */
import { DM_URL } from "@/lib/endpoints";
import { displayUrl } from "@/lib/upload/display";
import { readJson, writeJson } from "./storage";
import type { MessageSticker, Sticker, StickerPack } from "./types";

const OWN_ART = `${DM_URL}/sticker-art/`;

/** The address the browser loads a sticker's picture from. */
export function stickerSrc(url: string): string {
  return url.startsWith(OWN_ART) ? `/sticker-art/${url.slice(OWN_ART.length)}` : displayUrl(url);
}

/** A sticker in a few words, for list rows, row names and labels: "Sticker 😀". */
export const stickerWords = (sticker: Pick<Sticker, "emoji">): string => (sticker.emoji ? `Sticker ${sticker.emoji}` : "Sticker");

/** A pack's stickers as messages carry them (each with its pack). */
export const stickersOf = (pack: Pick<StickerPack, "id" | "stickers">): MessageSticker[] => pack.stickers.map(sticker => ({ ...sticker, pack_id: pack.id }));

/** "24 stickers", "1 sticker". */
export const stickerCount = (count: number): string => (count === 1 ? "1 sticker" : `${count} stickers`);

const RECENT_KEY = "dm:sticker-recent:v1";
const RECENT_KEPT = 20;

export const recentStickers = (): MessageSticker[] =>
  readJson<MessageSticker[]>(RECENT_KEY, []).filter(item => typeof item?.id === "string" && typeof item.pack_id === "string" && typeof item.image_url === "string");

export function rememberSticker(sticker: MessageSticker): void {
  const { id, pack_id, image_url, emoji } = sticker;
  writeJson(RECENT_KEY, [{ id, pack_id, image_url, ...(emoji ? { emoji } : {}) }, ...recentStickers().filter(item => item.id !== id)].slice(0, RECENT_KEPT));
}

const bare = (emoji: string) => emoji.replace(/️/g, "");

/**
 * The stickers of `packs` that `query` finds: every sticker of a pack whose name contains it, and any sticker whose
 * emoji is the query itself or is named by it (`wordsOf` gives an emoji's name and keywords, lowercase; every word of
 * the query must start one of them).
 */
export function searchStickers(packs: StickerPack[], query: string, wordsOf: (emoji: string) => string[] = () => []): MessageSticker[] {
  const text = query.trim().toLowerCase();
  if (!text) return [];
  const words = text.split(/\s+/);
  const found: MessageSticker[] = [];
  for (const pack of packs) {
    const named = pack.name.toLowerCase().includes(text);
    for (const sticker of stickersOf(pack)) {
      const names = sticker.emoji ? wordsOf(bare(sticker.emoji)) : [];
      if (named || (sticker.emoji && bare(sticker.emoji) === bare(query.trim())) || (names.length > 0 && words.every(word => names.some(name => name.startsWith(word))))) found.push(sticker);
    }
  }
  return found;
}

/** An emoji's words for `searchStickers`, from the emoji picker's own data (lib/chat/emoji.ts `loadEmoji`). */
export function emojiWords(groups: Array<{ items: Array<{ emoji: string; label: string; tags: string[] }> }>): (emoji: string) => string[] {
  const words = new Map<string, string[]>();
  for (const group of groups) for (const entry of group.items) words.set(bare(entry.emoji), [...entry.label.toLowerCase().split(/[\s:,-]+/), ...entry.tags]);
  return emoji => words.get(emoji) ?? [];
}
