import assert from "node:assert/strict";
import { test } from "node:test";
import { draftOf, redoDraft, restoreDraft } from "../lib/chat/draft-store";
import { forgetChatData, forgetOtherAccounts } from "../lib/chat/local-data";

// First: signing out, below, freezes storage for the rest of this file.
test("another account in the same conversation cannot restore or redo what this one replaced", () => {
  const copy = JSON.stringify([{ text: "only for alice", replyTo: null, updatedAt: 1 }]);
  const values = new Map([["dm:draft-backup:v1:alice:g:one", copy], ["dm:draft-redo:v1:alice:g:one", copy]]);
  const localStorage = {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => void values.set(key, value),
    removeItem: (key: string) => void values.delete(key),
  };
  (globalThis as { window?: unknown }).window = Object.assign(new EventTarget(), { localStorage, sessionStorage: localStorage });
  restoreDraft("bob", "g:one");
  redoDraft("bob", "g:one");
  assert.equal(draftOf("bob", "g:one"), null);
  assert.deepEqual([...values], [["dm:draft-backup:v1:alice:g:one", copy], ["dm:draft-redo:v1:alice:g:one", copy]]);
});

test("draft recovery points leave this browser when their account changes or signs out", () => {
  const values = new Map([
    ["dm:draft-backup:v1:alice:g:one", "private"],
    ["dm:draft-redo:v1:alice:g:one", "private"],
    ["dm:draft-backup:v1:bob:g:one", "private"],
    ["dm:draft-redo:v1:bob:g:one", "private"],
  ]);
  const localStorage = {
    get length() { return values.size; },
    key: (index: number) => [...values.keys()][index] ?? null,
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => void values.set(key, value),
    removeItem: (key: string) => void values.delete(key),
  };
  (globalThis as { window?: unknown }).window = { localStorage, sessionStorage: localStorage };
  forgetOtherAccounts("alice");
  assert.equal(values.size, 2);
  assert.ok([...values.keys()].every(key => key.includes(":alice:")));
  forgetChatData();
  assert.equal(values.size, 0);
});
