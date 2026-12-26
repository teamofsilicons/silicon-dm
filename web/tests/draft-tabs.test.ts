/**
 * Drafts between tabs and against a save on its way (lib/chat/draft-store.ts, drafts.ts adoptStored):
 * - a draft sent in another tab leaves this tab's field (it was sent a second time from a stale tab);
 * - a draft typed in another tab is what this tab edits next (one stale keystroke replaced it on every device);
 * - a message sent while its draft's save is on its way does not leave that save as the service's draft (the sent
 *   words came back after a reload and on every other device).
 */
import assert from "node:assert/strict";
import { test } from "node:test";
import { changeDraft, clearDraft, draftKept, draftOf, lookForDraft, redoDraft, restoreDraft } from "../lib/chat/draft-store";
import { adoptStored, type LocalDraft } from "../lib/chat/drafts";

/* A browser tab, as far as the store needs one: localStorage and the storage event other tabs' writes raise. */
const stored = new Map<string, string>();
const tab = Object.assign(new EventTarget(), {
  localStorage: {
    getItem: (key: string) => stored.get(key) ?? null,
    setItem: (key: string, value: string) => void stored.set(key, String(value)),
    removeItem: (key: string) => void stored.delete(key),
  },
});
(globalThis as { window?: unknown }).window = tab;

/** Another tab writes (or removes) a key: storage changes, then this tab hears the storage event. */
function otherTabWrites(key: string, value: LocalDraft | null) {
  if (value) stored.set(key, JSON.stringify(value));
  else stored.delete(key);
  tab.dispatchEvent(Object.assign(new Event("storage"), { key, newValue: value ? JSON.stringify(value) : null }));
}

const draft = (overrides: Partial<LocalDraft> = {}): LocalDraft => ({ text: "hello", replyTo: null, version: 1, dirty: false, updatedAt: 1000, ...overrides });
const keyOf = (account: string, address: string) => `dm:draft:v1:${account}:${address}`;

/** The DM service's draft routes behind the proxy: PUT (answering after `putDelayMs`), GET and DELETE. */
function stubService(putDelayMs = 0) {
  const calls: string[] = [];
  const drafts = new Map<string, { version: number; text: string }>();
  const original = globalThis.fetch;
  const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    const method = init?.method ?? "GET";
    const address = decodeURIComponent(/conversations\/([^/]+)\/draft/.exec(url)?.[1] ?? "");
    calls.push(`${method} ${address}`);
    if (method === "PUT") {
      const body = JSON.parse(String(init?.body)) as { data: { message_content: string } };
      await new Promise(resolve => setTimeout(resolve, putDelayMs));
      const version = (drafts.get(address)?.version ?? 0) + 1;
      drafts.set(address, { version, text: body.data.message_content });
      calls.push(`answered PUT ${address}`);
      return json(200, { type: "draft", data: { conversation_id: address, member_id: "c:ada", version, message_content: body.data.message_content, metadata: {}, updated_at: "2026-10-18T00:00:00Z" } });
    }
    if (method === "DELETE") {
      drafts.delete(address);
      return new Response(null, { status: 204 });
    }
    const found = drafts.get(address);
    if (!found) return json(404, { type: "error", data: { error: { code: "not_found", message: "resource not found" } } });
    return json(200, { type: "draft", data: { conversation_id: address, member_id: "c:ada", version: found.version, message_content: found.text, metadata: {}, updated_at: "2026-10-18T00:00:00Z" } });
  }) as typeof fetch;
  return { calls, drafts, restore: () => { globalThis.fetch = original; } };
}

test("what another tab wrote: taken when nothing is unsaved here; unsaved words here stay, on the newer version", () => {
  assert.equal(adoptStored(draft({ text: "sent elsewhere" }), null), null, "sent in the other tab: gone here too");
  assert.deepEqual(adoptStored(null, draft({ text: "typed there", version: 2 })), draft({ text: "typed there", version: 2 }));
  assert.deepEqual(adoptStored(draft({ text: "old" }), draft({ text: "a long draft", version: 2 })), draft({ text: "a long draft", version: 2 }));
  const unsaved = draft({ text: "typing here", version: 1, dirty: true });
  assert.deepEqual(adoptStored(unsaved, draft({ text: "typed there", version: 3 })), { ...unsaved, version: 3 }, "kept, rebased on the version the other tab saw");
  assert.deepEqual(adoptStored(unsaved, null), { ...unsaved, version: 0 }, "the service no longer has the one it was based on");
  const same = draft();
  assert.equal(adoptStored(same, draft()), same, "nothing new: the same object, so nothing renders again");
  assert.equal(adoptStored(unsaved, draft({ version: 1 })), unsaved);
});

test("a newer edit in another tab wins over this tab's older unsaved draft", () => {
  const older = draft({ text: "old draft", dirty: true, updatedAt: 1000 });
  const newer = draft({ text: "the newer long draft", dirty: true, updatedAt: 2000 });
  assert.deepEqual(adoptStored(older, newer), newer);
  assert.deepEqual(adoptStored(newer, older), newer, "a delayed storage event cannot put older text back");
});

test("a large replacement can be restored without losing the replacement", () => {
  const account = "u-recovery", address = "g:recovery";
  const long = "A long draft with the details that need to be kept.";
  changeDraft(account, address, { text: long });
  changeDraft(account, address, { text: "A short draft" });
  assert.equal(draftOf(account, address)?.text, "A short draft");
  restoreDraft(account, address);
  assert.equal(draftOf(account, address)?.text, long);
  redoDraft(account, address);
  assert.equal(draftOf(account, address)?.text, "A short draft");
  clearDraft(account, address, false);
  assert.equal(stored.has(`dm:draft-backup:v1:${account}:${address}`), false, "sending or discarding removes local backups");
});

test("a one-character removal can be restored", () => {
  const account = "u-small", address = "g:small";
  changeDraft(account, address, { text: "abcd" });
  changeDraft(account, address, { text: "abc" });
  restoreDraft(account, address);
  assert.equal(draftOf(account, address)?.text, "abcd");
  clearDraft(account, address, false);
});

test("a continuous run of deletions retains the draft from before the run", () => {
  const account = "u-burst", address = "g:burst";
  const original = "abcdefghijklmnopqrstuvwxyz";
  changeDraft(account, address, { text: original });
  for (let length = original.length - 1; length >= 1; length--) changeDraft(account, address, { text: original.slice(0, length) });
  restoreDraft(account, address);
  assert.equal(draftOf(account, address)?.text, original);
  clearDraft(account, address, false);
});

test("earlier and newer recovery points can be traversed", () => {
  const account = "u-history", address = "g:history";
  changeDraft(account, address, { text: "abcd" });
  changeDraft(account, address, { text: "abc" });
  changeDraft(account, address, { text: "abcxyz" });
  changeDraft(account, address, { text: "abcxy" });
  restoreDraft(account, address);
  assert.equal(draftOf(account, address)?.text, "abcxyz");
  restoreDraft(account, address);
  assert.equal(draftOf(account, address)?.text, "abcd");
  redoDraft(account, address);
  assert.equal(draftOf(account, address)?.text, "abcxyz");
  redoDraft(account, address);
  assert.equal(draftOf(account, address)?.text, "abcxy");
  clearDraft(account, address, false);
});

test("an older dirty tab saves the newer shared edit when its timer fires", async () => {
  const service = stubService();
  try {
    const account = "u-race", address = "g:race";
    changeDraft(account, address, { text: "stale old draft" });
    const older = JSON.parse(stored.get(keyOf(account, address))!) as LocalDraft;
    otherTabWrites(keyOf(account, address), { ...older, text: "the newer long draft", updatedAt: older.updatedAt + 1 });
    await new Promise(resolve => setTimeout(resolve, 1700));
    assert.equal(service.drafts.get(address)?.text, "the newer long draft");
    clearDraft(account, address, false);
  } finally {
    service.restore();
  }
});

test("an old save answering late cannot replace text typed in another tab", async () => {
  const service = stubService(300);
  try {
    const account = "u-inflight", address = "g:inflight";
    changeDraft(account, address, { text: "old words" });
    await new Promise(resolve => setTimeout(resolve, 1600));
    const old = JSON.parse(stored.get(keyOf(account, address))!) as LocalDraft;
    otherTabWrites(keyOf(account, address), { ...old, text: "newer complete draft", updatedAt: old.updatedAt + 1, dirty: true });
    await new Promise(resolve => setTimeout(resolve, 2300));
    assert.equal(draftOf(account, address)?.text, "newer complete draft");
    assert.equal(service.drafts.get(address)?.text, "newer complete draft");
    clearDraft(account, address, false);
  } finally {
    service.restore();
  }
});

test("a failed save cannot write over a newer draft whose storage event is still queued", async () => {
  const original = globalThis.fetch;
  let fail!: (reason: Error) => void;
  globalThis.fetch = (() => new Promise<Response>((_resolve, reject) => { fail = reject; })) as typeof fetch;
  const account = "u-failed-save", address = "g:failed-save";
  try {
    changeDraft(account, address, { text: "old words" });
    await new Promise(resolve => setTimeout(resolve, 1600));
    const old = JSON.parse(stored.get(keyOf(account, address))!) as LocalDraft;
    stored.set(keyOf(account, address), JSON.stringify({ ...old, text: "newer words", updatedAt: old.updatedAt + 1, dirty: true }));
    fail(new Error("network"));
    await new Promise(resolve => setTimeout(resolve, 20));
    assert.equal(draftOf(account, address)?.text, "newer words");
    assert.equal((JSON.parse(stored.get(keyOf(account, address))!) as LocalDraft).text, "newer words");
    clearDraft(account, address, false);
  } finally {
    globalThis.fetch = original;
  }
});

test("a conflicting draft from another device is recoverable after the local edit is saved", async () => {
  const original = globalThis.fetch;
  const remote = "Words written on the other device";
  let puts = 0;
  const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
  globalThis.fetch = (async (_input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "PUT") {
      if (++puts === 1) return json(409, { type: "error", data: { error: { code: "draft_conflict", message: "changed" } } });
      return json(200, { type: "draft", data: { version: 3 } });
    }
    return json(200, { type: "draft", data: { version: 2, message_content: remote, updated_at: "2026-10-18T00:00:00Z" } });
  }) as typeof fetch;
  const account = "u-conflict", address = "g:conflict";
  try {
    changeDraft(account, address, { text: "my local words" });
    await new Promise(resolve => setTimeout(resolve, 1700));
    assert.equal(puts, 2);
    assert.equal(draftOf(account, address)?.text, "my local words");
    restoreDraft(account, address);
    assert.equal(draftOf(account, address)?.text, remote);
    clearDraft(account, address, false);
  } finally {
    globalThis.fetch = original;
  }
});

test("a conflict never overwrites the other device when browser storage cannot keep its draft", async () => {
  const originalFetch = globalThis.fetch, originalSet = tab.localStorage.setItem;
  let puts = 0;
  const json = (status: number, body: unknown) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
  globalThis.fetch = (async (_input: RequestInfo | URL, init?: RequestInit) => {
    if (init?.method === "PUT") {
      puts++;
      return json(409, { type: "error", data: { error: { code: "draft_conflict", message: "changed" } } });
    }
    return json(200, { type: "draft", data: { version: 2, message_content: "other device", updated_at: "2026-10-18T00:00:00Z" } });
  }) as typeof fetch;
  tab.localStorage.setItem = (key, value) => {
    if (key.startsWith("dm:draft-backup:v1:")) throw new Error("quota");
    originalSet(key, value);
  };
  const account = "u-quota", address = "g:quota";
  try {
    changeDraft(account, address, { text: "my local words" });
    await new Promise(resolve => setTimeout(resolve, 1700));
    assert.equal(puts, 1, "no retry overwrote the other draft");
    assert.equal(draftOf(account, address)?.text, "my local words");
    clearDraft(account, address, false);
  } finally {
    tab.localStorage.setItem = originalSet;
    globalThis.fetch = originalFetch;
  }
});

test("a draft read started before sending cannot restore the sent draft", async () => {
  const original = globalThis.fetch;
  let answer!: (response: Response) => void;
  let requestStarted!: () => void;
  const started = new Promise<void>(resolve => { requestStarted = resolve; });
  globalThis.fetch = (() => new Promise<Response>(resolve => { answer = resolve; requestStarted(); })) as typeof fetch;
  const account = "u-late-read", address = "g:late-read";
  try {
    const reading = lookForDraft(account, address, "unknown");
    await started;
    clearDraft(account, address, false);
    answer(new Response(JSON.stringify({ type: "draft", data: { version: 1, message_content: "already sent", updated_at: "2026-10-18T00:00:00Z" } }), { status: 200, headers: { "content-type": "application/json" } }));
    await reading;
    assert.equal(draftOf(account, address), null);
  } finally {
    globalThis.fetch = original;
  }
});

test("a draft sent in another tab leaves this tab's field, so it is never sent twice", () => {
  const key = keyOf("u-tabs", "g:sent-elsewhere");
  stored.set(key, JSON.stringify(draft({ text: "the words both tabs show" })));
  assert.equal(draftOf("u-tabs", "g:sent-elsewhere")?.text, "the words both tabs show");
  otherTabWrites(key, null);
  assert.equal(draftOf("u-tabs", "g:sent-elsewhere"), null);
  assert.equal(stored.has("dm:draft-backup:v1:u-tabs:g:sent-elsewhere"), false);
});

test("a long draft typed in another tab is what this tab's next keystroke edits", async () => {
  const service = stubService();
  try {
    const key = keyOf("u-tabs", "g:typed-elsewhere");
    assert.equal(draftOf("u-tabs", "g:typed-elsewhere"), null, "this tab was open first, with nothing typed");
    otherTabWrites(key, draft({ text: "a long draft typed in the other tab", version: 1 }));
    assert.equal(draftOf("u-tabs", "g:typed-elsewhere")?.text, "a long draft typed in the other tab");
    changeDraft("u-tabs", "g:typed-elsewhere", { text: "a long draft typed in the other tab, and more" });
    assert.deepEqual(draftOf("u-tabs", "g:typed-elsewhere"), { text: "a long draft typed in the other tab, and more", replyTo: null, version: 1 });
    clearDraft("u-tabs", "g:typed-elsewhere", false);
  } finally {
    service.restore();
  }
});

test("a message sent while its draft's save is on its way: the draft is deleted once that save answers", async () => {
  const service = stubService(300);
  try {
    changeDraft("u-ghost", "g:ghost", { text: "hello " });
    // The save starts 1.5 s after the last keystroke; the send comes while its answer is on its way.
    await new Promise(resolve => setTimeout(resolve, 1600));
    assert.deepEqual(service.calls, ["PUT g:ghost"], "the save is on its way");
    clearDraft("u-ghost", "g:ghost", true);
    assert.equal(draftOf("u-ghost", "g:ghost"), null, "gone from the field at once");
    // A new draft typed right after the send is saved after the delete, never before it.
    changeDraft("u-ghost", "g:ghost", { text: "the next message" });
    await new Promise(resolve => setTimeout(resolve, 2400));
    assert.deepEqual(service.calls.slice(0, 3), ["PUT g:ghost", "answered PUT g:ghost", "DELETE g:ghost"], "deleted once the save answered");
    assert.equal(service.drafts.get("g:ghost")?.text, "the next message", "the next draft saved after it");
    assert.deepEqual(draftOf("u-ghost", "g:ghost"), { text: "the next message", replyTo: null, version: service.drafts.get("g:ghost")!.version });
    clearDraft("u-ghost", "g:ghost", true);
    await new Promise(resolve => setTimeout(resolve, 50));
    assert.equal(service.drafts.has("g:ghost"), false);
  } finally {
    service.restore();
  }
});

test("words over the limit of a message stay in this browser, the service is not asked again and again, and they are saved once they fit", async () => {
  const service = stubService();
  const [account, address] = ["Lng", "c:ada::c:long"];
  const long = "x".repeat(100_001);
  try {
    changeDraft(account, address, { text: "a start" });
    await new Promise(resolve => setTimeout(resolve, 1700));
    assert.equal(service.drafts.get(address)?.text, "a start");
    const asked = service.calls.length;
    changeDraft(account, address, { text: long });
    await new Promise(resolve => setTimeout(resolve, 3400));
    assert.equal(service.calls.length, asked, "a draft the service would refuse is not sent to it");
    assert.equal(draftOf(account, address)?.text, long, "it is still in the field");
    assert.equal((JSON.parse(stored.get(keyOf(account, address)) ?? "null") as LocalDraft).text, long, "and in this browser after a reload");
    changeDraft(account, address, { text: long.slice(1) });
    await new Promise(resolve => setTimeout(resolve, 1700));
    assert.equal(service.drafts.get(address)?.text, long.slice(1));
  } finally {
    service.restore();
  }
});

test("a text this browser has no room for stays in the field, and the composer is told that it is nowhere else", () => {
  const [account, address] = ["Ful", "c:ada::c:full"];
  const setItem = tab.localStorage.setItem;
  try {
    changeDraft(account, address, { text: "a start" });
    assert.equal(draftKept(account, address), true);
    tab.localStorage.setItem = () => { throw new Error("QuotaExceededError"); };
    changeDraft(account, address, { text: "x".repeat(100_001) });
    assert.equal(draftOf(account, address)?.text.length, 100_001);
    assert.equal(draftKept(account, address), false);
    tab.localStorage.setItem = setItem;
    changeDraft(account, address, { text: "short again" });
    assert.equal(draftKept(account, address), true);
  } finally {
    tab.localStorage.setItem = setItem;
    clearDraft(account, address, false);
  }
});
