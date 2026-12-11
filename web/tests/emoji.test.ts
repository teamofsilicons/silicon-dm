/** Emoji for reactions, the picker and custom emoji (lib/chat/emoji.ts). */
import assert from "node:assert/strict";
import { test } from "node:test";
import data from "emojibase-data/en/compact.json";
import { emojiOnly } from "../components/chat/thread/thread-model";
import { emojiName, groupEmoji, nameFromFile, searchEmoji, splitCustomEmoji, withReaction, withSkin } from "../lib/chat/emoji";
import type { AccountRef, Message } from "../lib/chat/types";

const groups = groupEmoji(data as Parameters<typeof groupEmoji>[0]);
const ada: AccountRef = { type: "carbon", id: "c:ada", uuid: "u-ada" };
const bo: AccountRef = { type: "carbon", id: "c:bo", uuid: "u-bo" };
const party = { name: "party", image_url: "https://example.com/party.gif" };

/** The DM service's own test of a reaction's emoji (src/domain/emoji.rs `is_emoji`), the same pattern. */
const SERVICE_EMOJI = /^(?:\p{Regional_Indicator}{2}|[#*0-9]\u{FE0F}?\u{20E3}|\p{Extended_Pictographic}[\u{FE0E}\u{FE0F}]?\p{Emoji_Modifier}?(?:\u{200D}\p{Extended_Pictographic}[\u{FE0E}\u{FE0F}]?\p{Emoji_Modifier}?)*[\u{E0020}-\u{E007F}]*)$/u;

test("the picker has every emoji in Unicode's groups, and the service takes each as a reaction", () => {
  assert.deepEqual(groups.map(group => group.id), ["smileys", "people", "nature", "food", "travel", "activities", "objects", "symbols", "flags"]);
  const all = groups.flatMap(group => group.items.flatMap(entry => [entry.emoji, ...(entry.skins ?? [])]));
  assert.ok(all.length > 3500, `only ${all.length} emoji`);
  const refused = all.filter(emoji => !SERVICE_EMOJI.test(emoji) || new TextEncoder().encode(emoji).length > 64);
  assert.deepEqual(refused, []);
  // Skin and hair components are not emoji to pick.
  assert.ok(!all.includes("🏽"));
});

test("skin tones: five forms light to dark, both people in one tone", () => {
  const wave = groups.flatMap(group => group.items).find(entry => entry.emoji === "👋")!;
  assert.equal(withSkin(wave, 0), "👋");
  assert.equal(withSkin(wave, 3), "👋🏽");
  const handshake = groups.flatMap(group => group.items).find(entry => entry.emoji === "🤝")!;
  assert.equal(handshake.skins?.length, 5);
  assert.equal(withSkin(handshake, 5), "🤝🏿");
  const heart = groups.flatMap(group => group.items).find(entry => entry.emoji === "❤️")!;
  assert.equal(withSkin(heart, 3), "❤️");
});

test("emoji this device cannot draw are left out, and so are tones it cannot draw", () => {
  const items = (hidden: string[]) => groupEmoji(data as Parameters<typeof groupEmoji>[0], new Set(hidden)).flatMap(group => group.items);
  assert.ok(!items(["1F600"]).some(entry => entry.emoji === "😀"));
  assert.equal(items(["1F44B-1F3FD"]).find(entry => entry.emoji === "👋")?.skins, undefined);
});

test("search finds names and keywords, names that start with the words first", () => {
  assert.equal(searchEmoji(groups, "thumbs up")[0]?.emoji, "👍");
  assert.equal(searchEmoji(groups, "fire")[0]?.emoji, "🔥");
  assert.ok(searchEmoji(groups, "party").some(entry => entry.emoji === "🎉"));
  assert.ok(searchEmoji(groups, ":fire:").some(entry => entry.emoji === "🔥"));
  assert.deepEqual(searchEmoji(groups, "   "), []);
});

test("custom emoji names are what the service keeps", () => {
  assert.equal(emojiName("S2"), "s2");
  assert.equal(emojiName(":Party_Parrot:"), "party_parrot");
  assert.equal(emojiName("a"), null);
  assert.equal(emojiName("no spaces"), null);
  assert.equal(nameFromFile("Party Parrot (1).gif"), "party_parrot_1");
});

test("words are cut at the custom emoji the message carries, in any case, never at unknown names", () => {
  assert.deepEqual(splitCustomEmoji("so :PARTY: time", [party]), ["so ", party, " time"]);
  assert.deepEqual(splitCustomEmoji(":party::party:", [party]), [party, party]);
  assert.deepEqual(splitCustomEmoji("at 10:30:45 :nope:", [party]), ["at 10:30:45 :nope:"]);
  assert.deepEqual(splitCustomEmoji(":party:", undefined), [":party:"]);
  // Only-emoji messages count each custom emoji as one, and show large.
  assert.equal(emojiOnly(":party: 🎉", [party]), 2);
  assert.equal(emojiOnly(":party:", []), 0);
  assert.equal(emojiOnly("go :party:", [party]), 0);
});

test("a reaction shows at once: added, joined, moved to another emoji, taken away", () => {
  const base: Message = {
    "message-id": "001", conversation_id: "g:x", recipient_id: "g:x", sender: bo, message: "hi", attachments: [], voice_transcript: null, reply: null,
    bundle: null, history: [], created_at: "2026-12-11T10:00:00Z", updated_at: null, deleted_at: null, delivered_at: null, read_at: null,
    reactions: [{ emoji: "👍", count: 1, accounts: [bo] }],
  };
  const joined = withReaction(base, ada, { emoji: "👍" }, true);
  assert.deepEqual(joined.reactions, [{ emoji: "👍", count: 2, accounts: [bo, ada] }]);
  const custom = withReaction(joined, ada, { emoji: ":party:", imageUrl: party.image_url }, true);
  assert.deepEqual(custom.reactions?.map(reaction => [reaction.emoji, reaction.count, reaction.image_url]), [["👍", 2, undefined], [":party:", 1, party.image_url]]);
  const away = withReaction(custom, ada, { emoji: "👍" }, false);
  assert.deepEqual(away.reactions?.map(reaction => [reaction.emoji, reaction.count]), [["👍", 1], [":party:", 1]]);
  assert.deepEqual(withReaction(base, bo, { emoji: "👍" }, false).reactions, []);
});
