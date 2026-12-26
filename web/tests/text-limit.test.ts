/**
 * The most a message may say (lib/chat/text-limit.ts): counted in characters as the service counts them, with the
 * service's words, and a voice message's transcript that is longer still goes, saying where it ends.
 */
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { isTooLong, MAX_TEXT_CHARACTERS, sendableTranscript, TOO_LONG } from "../lib/chat/text-limit";

test("100,000 characters fit, one more does not, and an emoji is one character", () => {
  for (const character of ["x", "ü", "界", "🙂"]) {
    assert.equal(isTooLong(character.repeat(MAX_TEXT_CHARACTERS)), false, character);
    assert.equal(isTooLong(character.repeat(MAX_TEXT_CHARACTERS) + "x"), true, character);
  }
  assert.equal(isTooLong(""), false);
});

test("the limit and the words are the service's", () => {
  const source = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
  assert.match(source("src/domain/mod.rs"), /MAX_TEXT_CHARACTERS: usize = 100_000;/);
  assert.equal(MAX_TEXT_CHARACTERS, 100_000);
  assert.ok(source("src/domain/message.rs").includes(TOO_LONG));
  assert.ok(source("crates/client/src/message_length.rs").includes(TOO_LONG));
});

test("a transcript over the limit keeps its first words and says that it ends", () => {
  assert.equal(sendableTranscript("as it was said"), "as it was said");
  const sent = sendableTranscript("🙂".repeat(MAX_TEXT_CHARACTERS + 1));
  assert.equal(isTooLong(sent), false);
  assert.equal(Array.from(sent).length, MAX_TEXT_CHARACTERS);
  assert.ok(sent.startsWith("🙂🙂"));
  assert.ok(sent.endsWith("the recording has the rest)"));
});
