/** Stickers: where their pictures load from, their words, and the picker's search (lib/chat/stickers.ts). */
import assert from "node:assert/strict";
import { test } from "node:test";
import { emojiWords, searchStickers, stickerCount, stickerSrc, stickersOf, stickerWords } from "../lib/chat/stickers";
import type { StickerPack } from "../lib/chat/types";

const pack = (id: string, name: string, emoji: string[]): StickerPack => ({
  id, name, description: "", published: true, installed: true, editable: false, installs: 0, created_at: "", updated_at: "",
  stickers: emoji.map((value, at) => ({ id: `${id}-${at}`, image_url: `https://example.com/${id}/${at}.webp`, ...(value ? { emoji: value } : {}) })),
});
const ids = (found: Array<{ id: string }>) => found.map(sticker => sticker.id);

test("DM's own sticker art loads from this site, any other picture as attachments do", () => {
  assert.equal(stickerSrc("https://dm.teamofsilicons.com/sticker-art/smileys/1f600.webp"), "/sticker-art/smileys/1f600.webp");
  assert.doesNotMatch(stickerSrc("https://example.com/a.webp"), /^\/sticker-art\//);
});

test("a sticker has its words and a pack its count", () => {
  assert.equal(stickerWords({ emoji: "😀" }), "Sticker 😀");
  assert.equal(stickerWords({}), "Sticker");
  assert.equal(stickerCount(1), "1 sticker");
  assert.equal(stickerCount(24), "24 stickers");
  assert.deepEqual(stickersOf(pack("p", "Cats", ["😺"]))[0], { id: "p-0", image_url: "https://example.com/p/0.webp", emoji: "😺", pack_id: "p" });
});

test("the picker's search finds stickers by pack name, by the emoji itself and by the emoji's words", () => {
  const packs = [pack("cats", "Office cats", ["😺", ""]), pack("food", "Lunch", ["🍕", "❤️"])];
  const wordsOf = emojiWords([{ items: [{ emoji: "🍕", label: "pizza", tags: ["cheese", "slice"] }, { emoji: "❤️", label: "red heart", tags: ["love"] }] }]);
  assert.deepEqual(searchStickers(packs, "", wordsOf), []);
  assert.deepEqual(ids(searchStickers(packs, "office", wordsOf)), ["cats-0", "cats-1"]);
  assert.deepEqual(ids(searchStickers(packs, "🍕", wordsOf)), ["food-0"]);
  assert.deepEqual(ids(searchStickers(packs, "chee", wordsOf)), ["food-0"]);
  assert.deepEqual(ids(searchStickers(packs, "red hea", wordsOf)), ["food-1"]);
  // With or without the variation selector, an emoji is the same emoji.
  assert.deepEqual(ids(searchStickers(packs, "❤", wordsOf)), ["food-1"]);
  assert.deepEqual(searchStickers(packs, "dog", wordsOf), []);
});
