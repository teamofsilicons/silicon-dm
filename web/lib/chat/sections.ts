/**
 * The conversation list in three sections (Niladri's version, the calm design's sidebar, 2026-12-10): Silicons, Groups,
 * People, in that order.
 *
 * - **Silicons**: a conversation with one Silicon. A roster, by name, with the Silicons you look after first, so each
 *   stays in its place instead of moving with every message.
 * - **Groups**: a group, or a conversation of several without a name (as `conversationKind` counts them).
 * - **People**: a conversation with one Carbon (or with yourself).
 *
 * Groups and People keep the list's own order (newest activity first). Pure, so the sidebar and the ⌥↑ / ⌥↓ shortcuts
 * follow the same order, and it is tested in tests/chat-sections.test.ts.
 */
import { conversationKind, conversationTitle, otherParticipants, sameAccount } from "./address";
import type { AccountRef, ConversationSummary } from "./types";

export type SectionKey = "silicons" | "groups" | "people";

export const SECTION_KEYS: readonly SectionKey[] = ["silicons", "groups", "people"];

export interface ConversationSection {
  key: SectionKey;
  /** The rows in the order they show. */
  rows: ConversationSummary[];
  /** How many of the first rows are Silicons you look after (Silicons only; 0 elsewhere). */
  yours: number;
}

type Who = Pick<AccountRef, "id" | "uuid">;
type Conversation = Pick<ConversationSummary, "id" | "participants" | "group">;

/** Which section a conversation belongs to, seen by `perspective` (you, or the Silicon whose conversations you view). */
export function sectionOf(conversation: Conversation, perspective: Who): SectionKey {
  const kind = conversationKind(conversation, perspective);
  return kind === "group" ? "groups" : kind === "silicon" ? "silicons" : "people";
}

/** Whether the one Silicon in a conversation is one of yours: in `custodianOf`, or naming `perspective` as its custodian. */
function isYours(conversation: Conversation, perspective: Who, custodianOf: readonly Who[]): boolean {
  const silicon = otherParticipants(conversation, perspective)[0];
  if (!silicon) return false;
  return custodianOf.some(account => sameAccount(account, silicon)) || sameAccount(silicon.custodian ?? null, perspective);
}

/**
 * The conversations in their sections, every section present (an empty one has no rows). `custodianOf` is the
 * Silicons you look after (`me.custodian_of`); pass none in a custodian's view, where "yours" means nothing.
 */
export function conversationSections<T extends Conversation>(items: readonly T[], perspective: Who, custodianOf: readonly Who[] = []): (Omit<ConversationSection, "rows"> & { rows: T[] })[] {
  const by: Record<SectionKey, T[]> = { silicons: [], groups: [], people: [] };
  for (const item of items) by[sectionOf(item, perspective)].push(item);
  const collator = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });
  const byName = (a: T, b: T) => collator.compare(conversationTitle(a, perspective), conversationTitle(b, perspective)) || a.id.localeCompare(b.id);
  const yours = by.silicons.filter(item => isYours(item, perspective, custodianOf)).sort(byName);
  const others = by.silicons.filter(item => !isYours(item, perspective, custodianOf)).sort(byName);
  return [
    { key: "silicons", rows: [...yours, ...others], yours: yours.length },
    { key: "groups", rows: by.groups, yours: 0 },
    { key: "people", rows: by.people, yours: 0 },
  ];
}

/** Every conversation in the order the sidebar shows them, section by section (for ⌥↑ / ⌥↓). */
export function inSectionOrder<T extends Conversation>(items: readonly T[], perspective: Who, custodianOf: readonly Who[] = []): T[] {
  return conversationSections(items, perspective, custodianOf).flatMap(section => section.rows);
}

/**
 * While the pointer is over the list, rows keep the places they had when it arrived, so a row never moves out from under
 * a click; a conversation that arrives meanwhile goes to its section's end. `frozen` maps ids to their places then.
 */
export function keepPlaces<T extends Pick<ConversationSummary, "id">>(rows: readonly T[], frozen: ReadonlyMap<string, number> | null): T[] {
  if (!frozen) return [...rows];
  return rows.map((row, index) => ({ row, index, place: frozen.get(row.id) ?? Number.POSITIVE_INFINITY }))
    .sort((a, b) => a.place - b.place || a.index - b.index)
    .map(entry => entry.row);
}
