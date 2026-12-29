/**
 * The browser's side of an upload (lib/upload/client.ts) when the website answers 202: the file's last byte went and
 * Briefcase is still storing it, so the page asks GET /api/uploads/saving until it has the link. XMLHttpRequest, fetch
 * and the window are fakes here; what is checked is what the page asks, in what order, and what it does when a save is
 * cancelled, abandoned or the page goes away, and when the website restarts (a deploy) while it has the file.
 *
 * And a large file, sent straight to Briefcase's storage: a fake storage that checks every part against its SHA-256 as
 * the real one does, with parts that break, answers that get lost, and the cases where the file goes through the website.
 */
import assert from "node:assert/strict";
import { afterEach, beforeEach, test } from "node:test";
import { createHash } from "node:crypto";
import { uploadFile } from "../lib/upload/client";

type Listener = (event: { persisted?: boolean }) => void;

interface Sent {
  url: string;
  headers: Record<string, string>;
  body: unknown;
}

/** What each POST answers, in order: [status, body]. */
let posts: Array<[number, unknown]> = [];
const sent: Sent[] = [];
/** What each GET /api/uploads/saving answers, in order ([status, body, headers?]); a function may wait (an ask that waits on the server). */
let asks: Array<(signal?: AbortSignal | null) => Promise<[number, unknown, Record<string, string>?]>> = [];
const fetched: Array<{ url: string; method: string; keepalive: boolean }> = [];
const listeners = new Map<string, Set<Listener>>();

class FakeXhr {
  status = 0;
  response: unknown = null;
  responseText = "";
  responseType = "";
  upload: { onprogress: ((event: { loaded: number; total: number; lengthComputable: boolean }) => void) | null; onload: (() => void) | null } = { onprogress: null, onload: null };
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  onabort: (() => void) | null = null;
  private url = "";
  private method = "";
  private headers: Record<string, string> = {};
  open(method: string, url: string) {
    this.method = method;
    this.url = url;
  }
  setRequestHeader(name: string, value: string) {
    this.headers[name] = value;
  }
  getResponseHeader() {
    return null;
  }
  abort() {
    queueMicrotask(() => this.onabort?.());
  }
  send(body: Blob) {
    if (this.method === "PUT") {
      void storage.put(this.url, this.headers, body).then(status => {
        if (status === 0) return this.onerror?.();
        this.upload.onprogress?.({ loaded: body.size, total: body.size, lengthComputable: true });
        this.status = status;
        this.responseText = status === 400 ? "<Error><Code>XAmzContentChecksumMismatch</Code></Error>" : "";
        this.onload?.();
      });
      return;
    }
    sent.push({ url: this.url, headers: this.headers, body });
    const [status, response] = posts.shift() ?? [500, null];
    setTimeout(() => {
      this.upload.onprogress?.({ loaded: body.size, total: body.size, lengthComputable: true });
      this.upload.onload?.();
      this.status = status;
      this.response = response;
      this.onload?.();
    }, 5);
  }
}

const digest = (bytes: Uint8Array, encoding: "hex" | "base64" = "hex") => createHash("sha256").update(bytes).digest(encoding);

/** Briefcase's storage and the two JSON steps around it (POST and PUT /api/uploads/direct), for one file at a time. */
class Storage {
  /** The website's answers to POST, in order; then it reserves. */
  refusals: Array<[number, unknown]> = [];
  /** Statuses the parts call answers with instead of its own, in order (0: no answer at all). */
  partsAnswers: number[] = [];
  /** Answers to the PUT that publishes, in order (0: no answer); then it publishes. */
  finishAnswers: number[] = [];
  /** How often each part breaks on its way. */
  breaks = new Map<number, number>();
  asked = 0;
  puts: number[] = [];
  held = new Map<number, Uint8Array>();
  reserved: URLSearchParams | null = null;
  staged = false;

  async answer(url: string, method: string, init: RequestInit): Promise<Response> {
    if (url === "https://briefcase.test/parts") return this.parts(init);
    assert.match(url, /^\/api\/uploads\/direct\?/);
    const query = new URLSearchParams(url.split("?")[1]);
    if (method === "POST") {
      const refusal = this.refusals.shift();
      if (refusal) return json(...refusal);
      this.reserved = query;
      return json(200, { type: "upload.direct", data: { upload_id: "up-1", capability: "cap-1", parts_url: "https://briefcase.test/parts", stored_name: "20261225-101112-k3f9a2-big.zip", name: "big.zip", content_type: "application/zip" } });
    }
    const status = this.finishAnswers.shift();
    if (status === 0) throw new TypeError("Failed to fetch");
    if (status) return json(status, { error: { code: "briefcase_unavailable", message: "no answer" } });
    assert.equal(query.get("operation"), this.reserved!.get("operation"));
    assert.deepEqual([query.get("upload"), query.get("name")], ["up-1", "20261225-101112-k3f9a2-big.zip"]);
    if (!this.staged) return json(400, { error: { code: "upload_interrupted", message: "The file did not arrive completely, so nothing was saved." } });
    return json(200, { type: "upload", data: { url: "https://briefcase.test/api/v1/public/x/apps/dm/big.zip?view=inline" } });
  }

  private parts(init: RequestInit): Response {
    this.asked += 1;
    const headers = new Headers(init.headers);
    assert.equal(headers.get("x-briefcase-upload-capability"), "cap-1");
    assert.equal(init.credentials, "omit", "Briefcase gets the capability alone");
    if (this.staged) return json(404, { error: { code: "not_found" } });
    const { part_sha256: hashes } = JSON.parse(String(init.body)) as { part_sha256: string[] };
    const missing = hashes.map((_, index) => index + 1).filter(part => !this.held.has(part));
    if (!missing.length) this.staged = true;
    const forced = this.partsAnswers.shift();
    if (forced === 0) throw new TypeError("Failed to fetch");
    if (forced) return json(forced, { error: { code: "refused" } });
    if (this.staged) return json(200, { state: "staged" });
    return json(202, { upload_id: "up-1", parts: missing.map(part => ({ part_number: part, url: `https://storage.test/${part}?round=${this.asked}`, headers: { "x-amz-checksum-sha256": Buffer.from(hashes[part - 1]!, "hex").toString("base64") } })) });
  }

  async put(url: string, headers: Record<string, string>, body: Blob): Promise<number> {
    const part = Number(new URL(url).pathname.slice(1));
    this.puts.push(part);
    const bytes = new Uint8Array(await body.arrayBuffer());
    const left = this.breaks.get(part) ?? 0;
    if (left > 0) {
      this.breaks.set(part, left - 1);
      return 0;
    }
    assert.deepEqual(Object.keys(headers), ["x-amz-checksum-sha256"], "exactly the headers the link lists");
    if (headers["x-amz-checksum-sha256"] !== digest(bytes, "base64")) return 400;
    this.held.set(part, bytes);
    return 200;
  }
}
let storage = new Storage();

const json = (status: number, body: unknown, headers: Record<string, string> = {}) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", ...headers } });

/** One window for the whole file, as a page has: what the module listens for once (pagehide) stays registered. */
const fakeWindow = {
  addEventListener: (type: string, listener: Listener) => {
    if (!listeners.has(type)) listeners.set(type, new Set());
    listeners.get(type)!.add(listener);
  },
  removeEventListener: (type: string, listener: Listener) => listeners.get(type)?.delete(listener),
};

beforeEach(() => {
  storage = new Storage();
  posts = [];
  asks = [];
  sent.length = 0;
  fetched.length = 0;
  const scope = globalThis as Record<string, unknown>;
  scope.XMLHttpRequest = FakeXhr;
  scope.window = fakeWindow;
  scope.fetch = async (input: string, init: RequestInit & { keepalive?: boolean } = {}) => {
    const method = init.method ?? "GET";
    fetched.push({ url: String(input), method, keepalive: init.keepalive === true });
    if (method !== "GET" && method !== "DELETE") return storage.answer(String(input), method, init);
    if (method === "DELETE") return json(200, { type: "upload.cancel", data: { state: "cancelled" } });
    const next = asks.shift();
    if (!next) return json(404, { error: { code: "upload_unknown", message: "unknown", hint: "send again" } });
    const [status, body, headers] = await next(init.signal);
    return json(status, body, headers);
  };
});

afterEach(() => {
  const scope = globalThis as Record<string, unknown>;
  delete scope.window;
  delete scope.XMLHttpRequest;
});

const file = () => new File([new Uint8Array(4096).fill(7)], "plan.pdf", { type: "application/pdf" });
const saved = { type: "upload", data: { url: "https://briefcase.test/api/v1/public/x/apps/dm/plan.pdf?view=inline", name: "plan.pdf", content_type: "application/pdf", size: 4096 } };
const stillSaving = (id: string) => ({ type: "upload.saving", data: { id, name: "plan.pdf", content_type: "application/pdf", size: 4096 } });
const waiting = (ms: number, answer: [number, unknown]) => (signal?: AbortSignal | null) =>
  new Promise<[number, unknown]>((resolve, reject) => {
    const timer = setTimeout(() => resolve(answer), ms);
    signal?.addEventListener("abort", () => {
      clearTimeout(timer);
      reject(new DOMException("aborted", "AbortError"));
    });
  });

test("a 202 (Briefcase still storing the file): the page asks about the save until it has the link", async () => {
  posts = [[202, stillSaving("3f2b1c4d-0000-4000-8000-000000000001")]];
  asks = [waiting(30, [202, { type: "upload.saving", data: { id: "x" } }]), waiting(30, [200, saved])];
  const progress: Array<[number, number]> = [];
  let told = 0;
  const uploaded = await uploadFile(file(), { name: "plan.pdf", onProgress: (done, total) => progress.push([done, total]), onSaving: () => (told += 1) });
  assert.deepEqual(uploaded, saved.data);
  assert.equal(told, 1, "the tray is told Briefcase is storing it (Saving… this can take a few minutes)");
  const ask = fetched.filter(call => call.method === "GET");
  assert.equal(ask.length, 2);
  assert.match(ask[0]!.url, /^\/api\/uploads\/saving\?id=3f2b1c4d-0000-4000-8000-000000000001&wait=25$/);
  assert.deepEqual(progress.at(-1), [4096, 4096], "every byte sent: the tray says Saving… meanwhile");
  assert.equal(fetched.filter(call => call.method === "DELETE").length, 0);
});

test("cancelling while the website saves it: the ask stops and the save is cancelled there (a DELETE that outlives the page)", async () => {
  posts = [[202, stillSaving("3f2b1c4d-0000-4000-8000-000000000002")]];
  asks = [waiting(10_000, [200, saved])];
  const cancel = new AbortController();
  const upload = uploadFile(file(), { name: "plan.pdf", signal: cancel.signal });
  while (!fetched.some(call => call.method === "GET")) await new Promise(resolve => setTimeout(resolve, 5));
  cancel.abort();
  await assert.rejects(upload, (error: unknown) => (error as { name?: string }).name === "AbortError");
  const deletes = fetched.filter(call => call.method === "DELETE");
  assert.equal(deletes.length, 1);
  assert.match(deletes[0]!.url, /^\/api\/uploads\/saving\?id=3f2b1c4d-0000-4000-8000-000000000002$/);
  assert.equal(deletes[0]!.keepalive, true);
});

test("a save the website gave up (this page was gone too long) is sent again from its first byte", async () => {
  posts = [[202, stillSaving("3f2b1c4d-0000-4000-8000-000000000003")], [200, saved]];
  asks = [waiting(5, [409, { error: { code: "upload_abandoned", message: "This page stopped asking…", hint: "Send it again (it starts again from its first byte)." } }])];
  let restarts = 0;
  const uploaded = await uploadFile(file(), { name: "plan.pdf", onRestart: () => (restarts += 1) });
  assert.deepEqual(uploaded, saved.data);
  assert.equal(sent.length, 2, "the file went twice");
  assert.equal(restarts, 1);
});

test("a failure while saving is the upload's own, in its words", async () => {
  posts = [[202, stillSaving("3f2b1c4d-0000-4000-8000-000000000004")]];
  asks = [waiting(5, [409, { error: { code: "file_changed", message: "The file's bytes are not the ones prepared for it.", hint: "Choose the file again and send it." } }])];
  await assert.rejects(uploadFile(file(), { name: "plan.pdf" }), (error: unknown) => {
    const failure = error as { code?: string; status?: number; hint?: string };
    return failure.code === "file_changed" && failure.status === 409 && /Choose the file again/.test(failure.hint ?? "");
  });
});

test("leaving the page while the website saves a file cancels it there; a page kept for the back button does not", async () => {
  posts = [[202, stillSaving("3f2b1c4d-0000-4000-8000-000000000005")]];
  asks = [waiting(300, [200, saved])];
  const upload = uploadFile(file(), { name: "plan.pdf" });
  while (!fetched.some(call => call.method === "GET")) await new Promise(resolve => setTimeout(resolve, 5));
  for (const listener of listeners.get("pagehide") ?? []) listener({ persisted: true });
  assert.equal(fetched.filter(call => call.method === "DELETE").length, 0);
  for (const listener of listeners.get("pagehide") ?? []) listener({ persisted: false });
  const deletes = fetched.filter(call => call.method === "DELETE");
  assert.equal(deletes.length, 1);
  assert.ok(deletes[0]!.url.endsWith("id=3f2b1c4d-0000-4000-8000-000000000005"));
  assert.equal(deletes[0]!.keepalive, true);
  await upload;
});

test("an ask answered at once is never repeated faster than once a second", async () => {
  posts = [[202, stillSaving("3f2b1c4d-0000-4000-8000-000000000006")]];
  asks = [async () => [202, { type: "upload.saving", data: { id: "x" } }], async () => [200, saved]];
  const started = Date.now();
  await uploadFile(file(), { name: "plan.pdf" });
  assert.ok(Date.now() - started >= 950, `${Date.now() - started} ms`);
});

test("a gateway's 502 while the website saves (a restart, a blink) is asked again, not taken as the upload's failure", async () => {
  posts = [[202, stillSaving("3f2b1c4d-0000-4000-8000-000000000007")]];
  asks = [async () => [502, "Bad Gateway"], waiting(5, [200, saved])];
  const uploaded = await uploadFile(file(), { name: "plan.pdf" });
  assert.deepEqual(uploaded, saved.data);
  assert.equal(fetched.filter(call => call.method === "GET").length, 2);
});

test("a website that restarts while it saves the file (a deploy) lets it go: the ask hears website_restarting, and the file goes again after the wait asked for", async () => {
  posts = [[202, stillSaving("3f2b1c4d-0000-4000-8000-000000000008")], [200, saved]];
  asks = [async () => [503, { error: { code: "website_restarting", message: "This DM website is restarting, so the file was not saved.", hint: "Send it again in a moment, from its first byte (this website's pages do it by themselves)." } }, { "retry-after": "1" }]];
  let restarts = 0;
  const started = Date.now();
  const uploaded = await uploadFile(file(), { name: "plan.pdf", onRestart: () => (restarts += 1) });
  assert.deepEqual(uploaded, saved.data);
  assert.equal(sent.length, 2, "the file went twice");
  assert.equal(restarts, 1, "the tray is told it starts again");
  assert.ok(Date.now() - started >= 950, `waited ${Date.now() - started} ms (Retry-After: 1)`);
});

test("a gateway answering for the website (it is down for a moment, or a connection was cut on the way in): the file goes again by itself, not as a failure", async () => {
  posts = [[502, null], [200, saved]];
  const started = Date.now();
  const uploaded = await uploadFile(file(), { name: "plan.pdf" });
  assert.deepEqual(uploaded, saved.data);
  assert.equal(sent.length, 2);
  assert.ok(Date.now() - started >= 1_900, `waited ${Date.now() - started} ms before sending again`);
});

test("the website's own refusal in its words is never sent again by itself", async () => {
  posts = [[503, { error: { code: "briefcase_not_allowed", message: "Silicon Briefcase does not accept files from DM yet.", hint: "Send a link instead." } }]];
  await assert.rejects(uploadFile(file(), { name: "plan.pdf" }), (error: unknown) => (error as { code?: string }).code === "briefcase_not_allowed");
  assert.equal(sent.length, 1);
});

/* Straight to Briefcase's storage ------------------------------------------------------------------------------------ */

const MIB = 1024 * 1024;
/** 20 MiB in three parts (8, 8 and 4 MiB), each of its own bytes. */
const bigBytes = Uint8Array.from({ length: 20 * MIB }, (_, index) => (index * 31 + (index >> 16)) & 0xff);
const big = () => new File([bigBytes], "big.zip", { type: "application/zip" });
const bigSaved = { url: "https://briefcase.test/api/v1/public/x/apps/dm/big.zip?view=inline", name: "big.zip", content_type: "application/zip", size: bigBytes.length };
const cancels = () => fetched.filter(call => call.method === "DELETE").map(call => call.url);

test("a large file goes to the storage itself in parts, every byte in its place, and nothing of it through the website", async () => {
  const progress: number[] = [];
  const uploaded = await uploadFile(big(), { name: "big.zip", onProgress: done => progress.push(done) });
  assert.deepEqual(uploaded, bigSaved);
  assert.equal(sent.length, 0);
  assert.equal(storage.reserved!.get("sha256"), digest(bigBytes));
  assert.equal(storage.reserved!.get("size"), String(bigBytes.length));
  assert.deepEqual([...storage.held.keys()].sort(), [1, 2, 3]);
  assert.equal(digest(Buffer.concat([1, 2, 3].map(part => storage.held.get(part)!))), digest(bigBytes));
  assert.equal(progress.at(-1), bigBytes.length);
  assert.ok(progress.includes(0));
  assert.deepEqual(cancels(), [], "a finished upload is not cancelled");
});

test("a part that breaks is sent again, and only that one", async () => {
  storage.breaks = new Map([[2, 1]]);
  assert.deepEqual(await uploadFile(big(), { name: "big.zip" }), bigSaved);
  assert.deepEqual([...storage.puts].sort(), [1, 2, 2, 3]);
});

test("answers lost on the way: the parts are asked for again, a lost \"all there\" is found out by publishing, and a lost publish is repeated", async () => {
  // The first ask gets no answer; the one that finds every part there does not come back either, and the next says 404.
  storage.partsAnswers = [0];
  storage.finishAnswers = [0, 503];
  const answer = storage.answer.bind(storage);
  let lost = false;
  storage.answer = async (url, method, init) => {
    const response = await answer(url, method, init);
    if (url.endsWith("/parts") && response.status === 200 && !lost) {
      lost = true;
      throw new TypeError("Failed to fetch");
    }
    return response;
  };
  assert.deepEqual(await uploadFile(big(), { name: "big.zip" }), bigSaved);
  assert.equal(lost, true);
  assert.deepEqual([...storage.puts].sort(), [1, 2, 3], "no byte went twice");
  assert.equal(sent.length, 0);
});

test("where the storage cannot take it, the file goes through the website, once its reservation is let go", async () => {
  const relayed = { type: "upload", data: { ...bigSaved } };
  // This drive keeps its files elsewhere, or a Briefcase from before direct uploads.
  for (const status of [409, 404]) {
    storage = new Storage();
    storage.partsAnswers = [status];
    posts = [[200, relayed]];
    sent.length = fetched.length = 0;
    assert.deepEqual(await uploadFile(big(), { name: "big.zip" }), bigSaved);
    assert.equal(storage.puts.length, 0);
    assert.equal(sent.length, 1, String(status));
    assert.deepEqual(cancels(), [`/api/uploads/direct?operation=${storage.reserved!.get("operation")}`]);
  }
  // The storage's host is blocked where this Carbon is: two rounds that bring nothing.
  storage = new Storage();
  storage.breaks = new Map([1, 2, 3].map(part => [part, 9]));
  posts = [[200, relayed]];
  sent.length = 0;
  assert.deepEqual(await uploadFile(big(), { name: "big.zip" }), bigSaved);
  assert.equal(sent.length, 1);
  assert.ok(storage.puts.length <= 6, `${storage.puts.length} parts tried`);
  // The website has it switched off, or is older than this page.
  for (const refusal of [[409, { error: { code: "direct_upload_unavailable", message: "no" } }], [404, null]] as Array<[number, unknown]>) {
    storage = new Storage();
    storage.refusals = [refusal];
    posts = [[200, relayed]];
    sent.length = 0;
    assert.deepEqual(await uploadFile(big(), { name: "big.zip" }), bigSaved);
    assert.equal(storage.asked, 0);
    assert.equal(sent.length, 1);
  }
});

test("a refusal to reserve is the upload's own, in its words, and is not tried another way", async () => {
  storage.refusals = [[507, { error: { code: "briefcase_full", message: "Your Silicon Briefcase is full, so the file was not saved." } }]];
  await assert.rejects(uploadFile(big(), { name: "big.zip" }), (error: unknown) => (error as { code?: string }).code === "briefcase_full");
  assert.equal(sent.length, 0);
});

test("a file whose bytes changed since it was prepared is refused by the storage, and said so", async () => {
  const put = storage.put.bind(storage);
  storage.put = (url, headers, body) => put(url, headers, url.includes("/2?") ? new Blob(["other bytes"]) : body);
  await assert.rejects(uploadFile(big(), { name: "big.zip" }), (error: unknown) => (error as { code?: string }).code === "file_changed");
  assert.equal(cancels().length, 1);
});

test("cancelling, or leaving the page, during a direct upload lets its reservation go", async () => {
  storage.put = () => new Promise(() => undefined);
  const cancel = new AbortController();
  const upload = uploadFile(big(), { name: "big.zip", signal: cancel.signal });
  while (!storage.asked) await new Promise(resolve => setTimeout(resolve, 5));
  for (const listener of listeners.get("pagehide") ?? []) listener({ persisted: false });
  assert.equal(cancels().length, 1);
  cancel.abort();
  await assert.rejects(upload, (error: unknown) => (error as { name?: string }).name === "AbortError");
  assert.equal(new Set(cancels()).size, 1);
  assert.equal(cancels().length, 2);
  assert.ok(fetched.filter(call => call.method === "DELETE").every(call => call.keepalive));
});
