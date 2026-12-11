/**
 * Emoji for reactions, the picker and custom emoji (DM 0.18).
 *
 * - Every Unicode emoji comes from emojibase-data (its English names and keywords, grouped as Unicode groups them,
 *   with skin tones). It is loaded only when a picker first opens, so the thread never waits for it. Emoji of a Unicode
 *   version this device cannot draw yet are left out, so the picker never offers an empty box.
 * - A custom emoji is a picture under a name of 2 to 32 lowercase letters, digits and underscores. Words name it as
 *   `:name:` (any case); the service keeps the pictures a message named when it was sent, so the words render with
 *   them even after the sender removes or replaces one.
 * - Recent picks and the skin tone are this browser's (lib/chat/storage.ts).
 */
import { sameAccount } from "./address";
import { readJson, writeJson } from "./storage";
import type { AccountRef, Message, MessageEmoji, Reaction } from "./types";

export interface EmojiEntry {
  emoji: string;
  label: string;
  /** Keywords the search matches besides the name. */
  tags: string[];
  /** The five skin tones, light to dark, when it takes them. */
  skins?: string[];
}

export interface EmojiGroup {
  id: string;
  label: string;
  items: EmojiEntry[];
}

/** The shape of emojibase-data's compact entries this file reads. */
interface CompactEmoji {
  label: string;
  unicode: string;
  hexcode: string;
  group?: number;
  order?: number;
  tags?: string[];
  skins?: Array<{ hexcode: string; unicode: string }>;
}

/** Unicode's groups in emojibase's numbering; group 2 is the skin and hair components, which are not emoji to pick. */
const GROUPS: Array<[id: string, label: string] | null> = [
  ["smileys", "Smileys & emotion"],
  ["people", "People & body"],
  null,
  ["nature", "Animals & nature"],
  ["food", "Food & drink"],
  ["travel", "Travel & places"],
  ["activities", "Activities"],
  ["objects", "Objects"],
  ["symbols", "Symbols"],
  ["flags", "Flags"],
];

const TONES = ["1F3FB", "1F3FC", "1F3FD", "1F3FE", "1F3FF"];

/** An emoji's five single-tone forms, light to dark (for two people, both in the same tone). */
function skinsOf(entry: CompactEmoji): string[] | undefined {
  if (!entry.skins?.length) return undefined;
  const skins = TONES.map(tone => entry.skins!.find(skin => {
    const tones = skin.hexcode.split("-").filter(part => TONES.includes(part));
    return tones.length > 0 && tones.every(part => part === tone);
  })?.unicode);
  return skins.every(Boolean) ? (skins as string[]) : undefined;
}

/** emojibase-data's list as the picker's groups, in Unicode's order, without the `hidden` hexcodes. */
export function groupEmoji(data: CompactEmoji[], hidden: ReadonlySet<string> = new Set()): EmojiGroup[] {
  const groups = GROUPS.map(group => (group ? { id: group[0], label: group[1], items: [] as CompactEmoji[] } : null));
  for (const entry of data) {
    const group = entry.group === undefined ? null : groups[entry.group];
    if (group && !hidden.has(entry.hexcode)) group.items.push({ ...entry, skins: entry.skins?.filter(skin => !hidden.has(skin.hexcode)) });
  }
  return groups.filter(group => group !== null).map(group => ({
    id: group.id,
    label: group.label,
    items: group.items.sort((a, b) => (a.order ?? 0) - (b.order ?? 0)).map(entry => ({ emoji: entry.unicode, label: entry.label, tags: entry.tags ?? [], skins: skinsOf(entry) })),
  }));
}

const PROBE = 16;

/**
 * Whether this device draws `emoji` as one picture. A color glyph comes out the same whatever the fill color, while a
 * missing one (a box from a fallback font) takes the fill color; a sequence the font lacks comes out as its parts,
 * wider than one emoji.
 */
function draws(context: CanvasRenderingContext2D, emoji: string, width: number): boolean {
  if (context.measureText(emoji).width > width * 1.5) return false;
  const pixels = (fill: string) => {
    context.clearRect(0, 0, PROBE * 2, PROBE * 2);
    context.fillStyle = fill;
    context.fillText(emoji, 0, 0);
    return context.getImageData(0, 0, PROBE * 2, PROBE * 2).data;
  };
  const dark = pixels("#000");
  const light = pixels("#fff");
  let ink = false;
  for (let index = 0; index < dark.length; index++) {
    if (dark[index] !== light[index]) return false;
    if (index % 4 === 3 && dark[index]) ink = true;
  }
  return ink;
}

/** The hexcodes of every Unicode version whose sample this device cannot draw (none without a canvas). */
function undrawable(data: CompactEmoji[], versions: Record<string, string[]>): Set<string> {
  const hidden = new Set<string>();
  const context = typeof document === "undefined" ? null : document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  if (!context) return hidden;
  context.canvas.width = context.canvas.height = PROBE * 2;
  context.font = `${PROBE}px "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji", sans-serif`;
  context.textBaseline = "top";
  const unicode = new Map(data.flatMap(entry => [[entry.hexcode, entry.unicode] as const, ...(entry.skins ?? []).map(skin => [skin.hexcode, skin.unicode] as const)]));
  const width = context.measureText("\u{1F600}").width;
  for (const codes of Object.values(versions)) {
    // One code point where the version has one: a sequence can fall back to parts the font does have.
    const sample = codes.find(code => !code.includes("-") && unicode.has(code)) ?? codes.find(code => unicode.has(code));
    if (sample && !draws(context, unicode.get(sample)!, width)) for (const code of codes) hidden.add(code);
  }
  return hidden;
}

let loading: Promise<EmojiGroup[]> | null = null;

/** Every Unicode emoji this device draws, loaded once per tab (a failed load is tried again next time). */
export function loadEmoji(): Promise<EmojiGroup[]> {
  loading ??= Promise.all([import("emojibase-data/en/compact.json"), import("emojibase-data/versions/emoji.json")])
    .then(([compact, versions]) => {
      const data = compact.default as CompactEmoji[];
      return groupEmoji(data, undrawable(data, versions.default as Record<string, string[]>));
    })
    .catch(error => {
      loading = null;
      throw error;
    });
  return loading;
}

/** The emoji whose name or keywords start with every word of `query` (a word may also be found inside the name). */
export function searchEmoji(groups: EmojiGroup[], query: string, limit = 120): EmojiEntry[] {
  const words = query.toLowerCase().replace(/:/g, " ").split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const found: Array<{ entry: EmojiEntry; rank: number }> = [];
  for (const group of groups) {
    for (const entry of group.items) {
      const label = entry.label.toLowerCase();
      const names = [...label.split(/[\s:,]+/), ...entry.tags];
      if (!words.every(word => label.includes(word) || names.some(name => name.startsWith(word)))) continue;
      // The exact name first, then names that start with the query ("fire" finds 🔥 before 🚒, "cat" 🐈 before 🙀).
      const phrase = words.join(" ");
      found.push({ entry, rank: label === phrase ? 0 : label.startsWith(phrase) ? 1 : names.some(name => name === words[0]) ? 2 : 3 });
    }
  }
  return found.sort((a, b) => a.rank - b.rank).slice(0, limit).map(item => item.entry);
}

/* Custom emoji ------------------------------------------------------------------------------------------------------ */

/** What the service accepts as a custom emoji's name (it lowercases what it is given). */
export const EMOJI_NAME = /^[a-z0-9_]{2,32}$/;

/** A name as the service will keep it (colons and case dropped), or null when it cannot be one. */
export function emojiName(value: string): string | null {
  const name = value.trim().replace(/^:|:$/g, "").toLowerCase();
  return EMOJI_NAME.test(name) ? name : null;
}

/** A name suggested from a file's name: `Party Parrot.gif` → `party_parrot`. */
export function nameFromFile(file: string): string {
  return file.replace(/\.[^.]*$/, "").toLowerCase().replace(/[^a-z0-9_]+/g, "_").replace(/^_+|_+$/g, "").slice(0, 32);
}

const TOKEN = /:([A-Za-z0-9_]{2,32}):/g;

/**
 * Words cut into text and the custom emoji they name, as the service matched them when the message was sent: each
 * `:name:` (any case) that the message carries a picture for. Anything else stays words.
 */
export function splitCustomEmoji(text: string, emojis: MessageEmoji[] | undefined): Array<string | MessageEmoji> {
  if (!emojis?.length || !text.includes(":")) return [text];
  const byName = new Map(emojis.map(emoji => [emoji.name, emoji]));
  const parts: Array<string | MessageEmoji> = [];
  let from = 0;
  for (const match of text.matchAll(TOKEN)) {
    const emoji = byName.get(match[1]!.toLowerCase());
    if (!emoji) continue;
    if (match.index > from) parts.push(text.slice(from, match.index));
    parts.push(emoji);
    from = match.index + match[0].length;
  }
  if (from < text.length) parts.push(text.slice(from));
  return parts;
}

/* Recent picks and the skin tone ------------------------------------------------------------------------------------ */

const RECENT_KEY = "dm:emoji-recent:v1";
const SKIN_KEY = "dm:emoji-skin:v1";
const RECENT_KEPT = 24;

/** What a pick is: a Unicode emoji, or `:name:` with its picture. */
export interface EmojiPick {
  emoji: string;
  imageUrl?: string;
}

export const recentEmoji = (): EmojiPick[] => readJson<EmojiPick[]>(RECENT_KEY, []).filter(item => typeof item?.emoji === "string");

export function rememberEmoji(pick: EmojiPick): void {
  writeJson(RECENT_KEY, [pick, ...recentEmoji().filter(item => item.emoji !== pick.emoji)].slice(0, RECENT_KEPT));
}

/** 0 for the default yellow, 1 to 5 light to dark. */
export const skinTone = (): number => {
  const tone = readJson<number>(SKIN_KEY, 0);
  return Number.isInteger(tone) && tone >= 0 && tone <= 5 ? tone : 0;
};

export const setSkinTone = (tone: number) => void writeJson(SKIN_KEY, tone);

export const withSkin = (entry: EmojiEntry, tone: number) => (tone && entry.skins ? entry.skins[tone - 1]! : entry.emoji);

/* Reactions --------------------------------------------------------------------------------------------------------- */

/** Whether `account` has reacted with this. */
export const reactedBy = (reaction: Reaction, account: Pick<AccountRef, "id" | "uuid">) => reaction.accounts.some(each => sameAccount(each, account));

/**
 * The message as it will be once your reaction is added or taken away, to show at once while the service answers. An
 * emoji is one reaction whatever picture it was added with, as the service counts it.
 */
export function withReaction(message: Message, me: AccountRef, pick: EmojiPick, add: boolean): Message {
  const reactions = (message.reactions ?? []).map(reaction => ({ ...reaction, accounts: reaction.accounts.filter(account => reaction.emoji !== pick.emoji || !sameAccount(account, me)) }));
  if (add) {
    const at = reactions.findIndex(reaction => reaction.emoji === pick.emoji && (reaction.image_url ?? null) === (pick.imageUrl ?? null));
    if (at >= 0) reactions[at] = { ...reactions[at]!, accounts: [...reactions[at]!.accounts, me] };
    else reactions.push({ emoji: pick.emoji, ...(pick.imageUrl ? { image_url: pick.imageUrl } : {}), count: 1, accounts: [me] });
  }
  const next = reactions.map(reaction => ({ ...reaction, count: reaction.accounts.length })).filter(reaction => reaction.count > 0);
  return { ...message, reactions: next };
}
