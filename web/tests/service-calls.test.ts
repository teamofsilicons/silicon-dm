/** Where the browser's calls to DM's service go (lib/client/api.ts serviceFetch). */
import assert from "node:assert/strict";
import { test } from "node:test";
import { callsService, request, serviceUrl } from "../lib/client/api";
import { applyTestEnv, json, mockFetch } from "./env";

applyTestEnv();

const VERSION = { "x-dm-contract-version": "4" };
const headersOf = (init: RequestInit) => Object.keys(init.headers as Record<string, string>).map(name => name.toLowerCase()).sort();

test("calls go to the service itself where the site names it: reads without a header that needs a preflight", async () => {
  const net = mockFetch(() => json(200, { ok: true }));
  try {
    await request("/api/v1/me", { headers: VERSION });
    assert.equal(net.calls[0]!.url, "/api/api/v1/me");
    assert.equal(net.calls[0]!.init.credentials, "same-origin");
    assert.equal(serviceUrl("/api/v1/x"), "/api/api/v1/x");

    callsService("https://api.dm.example");
    await request("/api/v1/sync", { query: { wait: 30 }, headers: VERSION });
    await request("/api/v1/groups", { body: { a: 1 }, headers: VERSION, idempotencyKey: "one-change-1" });
    const [, read, change] = net.calls;
    assert.equal(read!.url, "https://api.dm.example/api/v1/sync?wait=30");
    assert.equal(read!.init.credentials, "include");
    assert.deepEqual(headersOf(read!.init), ["accept"]);
    assert.deepEqual(headersOf(change!.init), ["accept", "content-type", "idempotency-key", "x-dm-contract-version"]);
    assert.deepEqual([read!.init.cache, change!.init.cache], ["no-store", "default"]);
    assert.equal(net.calls.length, 3);
    assert.equal(serviceUrl("/api/v1/x"), "https://api.dm.example/api/v1/x");
  } finally {
    callsService(null);
    net.restore();
  }
});

test("a 401 from the service is asked once more through the site, as the same change", async () => {
  let site = 200;
  const net = mockFetch(url => (url.startsWith("https://") ? json(401, { error: { code: "unauthorized", message: "No sign-in." } }) : json(site, site === 200 ? { ok: true } : { error: { code: "signed_out", message: "Over." } })));
  try {
    callsService("https://api.dm.example", "a8K");
    assert.deepEqual(await request("/api/v1/groups", { body: { a: 1 }, headers: VERSION, idempotencyKey: "one-change-2" }), { ok: true });
    assert.equal(new Headers(net.calls[0]!.init.headers).get("x-dm-account"), "a8K");
    assert.deepEqual(net.calls.map(call => call.url), ["https://api.dm.example/api/v1/groups", "/api/api/v1/groups"]);
    assert.equal(net.calls[1]!.init.body, net.calls[0]!.init.body);
    assert.deepEqual(net.calls[1]!.init.headers, net.calls[0]!.init.headers);
    site = 401;
    await assert.rejects(request("/api/v1/me", { headers: VERSION }), { code: "signed_out" });
  } finally {
    callsService(null);
    net.restore();
  }
});
