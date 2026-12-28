/**
 * POST, PUT and DELETE /api/uploads/direct (app/api/uploads/direct/route.ts): what this website does around a file the
 * browser sends to Briefcase's storage itself. Each request asks Silicon Accounts for a proof of its own and ends it;
 * the browser gets the capability and never a proof; nothing is kept here between them, and only this site's own signed-in
 * pages may ask.
 */
import assert from "node:assert/strict";
import { afterEach, beforeEach, test } from "node:test";
import { NextRequest } from "next/server";
import { DELETE, POST, PUT } from "../app/api/uploads/direct/route";
import { sealSession, type StoredSession } from "../lib/server/session";
import { applyTestEnv, json, mockFetch } from "./env";

const API = "https://api.briefcase.test";
const OWNER = "4143123f-b494-481c-adbf-c14b14cfccc0";
const OPERATION = "0b9e4c1a-3a51-4c79-9d0e-6b1f2f6f7a10";
const UPLOAD = "6d1f3c1e-6f2b-4b8e-9a51-2a8d7d0b6f11";
const ENTRY = "a1e3c9d2-1b7f-4c55-8d4e-9f0a1b2c3d4e";
const ORIGIN = "http://127.0.0.1:4260";
const DIGEST = "ab".repeat(32);

type Method = "POST" | "PUT" | "DELETE";
const handlers = { POST, PUT, DELETE };
const session = (left = 20 * 60_000): StoredSession => ({ v: 1, at: "eyJ.live.sig", rt: "sar_live", ae: Date.now() + left, re: Date.now() + 86_400_000, scope: "profile", acct: { uuid: OWNER, kind: "carbon", id: "c:ada", display_name: "Ada", pfp_url: null, custodian: null } });

async function ask(method: Method, params: Record<string, string>, options: { origin?: string; left?: number; signedOut?: boolean } = {}) {
  const headers: Record<string, string> = { origin: options.origin ?? ORIGIN, "content-type": "application/zip" };
  if (!options.signedOut) headers.cookie = `webkit_session=${sealSession(session(options.left))}`;
  const response = await handlers[method](new NextRequest(`${ORIGIN}/api/uploads/direct?${new URLSearchParams(params)}`, { method, headers }));
  return { status: response.status, body: (await response.json()) as { type?: string; data: Record<string, string>; error: { code: string } } };
}

/** What Silicon Accounts and Briefcase were asked, in order, with the bodies Briefcase got. */
let routes: string[] = [];
let bodies: Record<string, Record<string, unknown>> = {};
let proofs = 0;
let answers: Record<string, [number, unknown]> = {};
let restore: () => void = () => undefined;

beforeEach(() => {
  applyTestEnv({ SILICON_BRIEFCASE_BACKEND_URL: API, BRIEFCASE_STORAGE_ORIGINS: "https://bucket.storage.test", UPLOADS_MAX_BYTES: undefined });
  routes = [];
  bodies = {};
  proofs = 0;
  answers = {
    reserve: [200, { state: "reserved", upload_id: UPLOAD, capability: "cap" }],
    commit: [200, { state: "committed", upload_id: UPLOAD, published_entry_id: ENTRY }],
    cancel: [200, { state: "cancelled" }],
    "link-access": [200, { effective: true, url: null }],
  };
  ({ restore } = mockFetch((url, init) => {
    const route = url.split("/").at(-1)!;
    routes.push(route);
    if (route === "user-verification") return json(201, { proof_id: `proof-${++proofs}`, proof_token: `sap_${proofs}`, proof_refresh_token: "r", expires_at: new Date(Date.now() + 600_000).toISOString() });
    if (route === "refresh") return json(200, { proof_token: `sap_${proofs}_next`, proof_refresh_token: "r2" });
    if (route === "revoke") return json(200, {});
    assert.ok(url.startsWith(`${API}/api/v1/obo/`), url);
    assert.match(new Headers(init.headers).get("authorization") ?? "", /^Proof sap_/);
    bodies[route] = JSON.parse(String(init.body)) as Record<string, unknown>;
    return json(...answers[route]!);
  }));
});
afterEach(() => {
  restore();
  applyTestEnv({ SILICON_BRIEFCASE_BACKEND_URL: undefined, BRIEFCASE_STORAGE_ORIGINS: undefined });
});

const file = { operation: OPERATION, name: "Plans.zip", size: "20971520", sha256: DIGEST };

test("reserving answers what the browser needs to send the bytes itself, under the page's own operation", async () => {
  const { status, body } = await ask("POST", file);
  assert.equal(status, 200);
  const { stored_name: stored, ...rest } = body.data;
  assert.deepEqual(rest, { upload_id: UPLOAD, capability: "cap", parts_url: `${API}/api/v1/obo/uploads/${UPLOAD}/parts`, name: "Plans.zip", content_type: "application/zip" });
  assert.match(stored!, /^\d{8}-\d{6}-[0-9a-z]{6}-Plans\.zip$/);
  assert.deepEqual(bodies.reserve, { operation_id: OPERATION, parent_path: "", name: stored, content_type: "application/zip", size: 20971520, sha256: DIGEST });
  assert.deepEqual(routes, ["user-verification", "reserve", "revoke"]);
  assert.doesNotMatch(JSON.stringify(body), /sap_|proof/);
});

test("publishing commits that upload and opens its link; bytes that are not all there say so", async () => {
  const stored = "20261225-101112-k3f9a2-Plans.zip";
  const { status, body } = await ask("PUT", { operation: OPERATION, upload: UPLOAD, name: stored });
  assert.equal(status, 200);
  assert.deepEqual(body.data, { url: `${API}/api/v1/public/${OWNER}/apps/webkit/${stored}?view=inline` });
  assert.deepEqual(bodies.commit, { operation_id: OPERATION, upload_id: UPLOAD });
  assert.equal(bodies["link-access"]!.entry_id, ENTRY);
  answers.commit = [409, { error: { code: "delegated_upload_not_staged" } }];
  const early = await ask("PUT", { operation: OPERATION, upload: UPLOAD, name: stored });
  assert.deepEqual([early.status, early.body.error.code], [400, "upload_interrupted"]);
  assert.equal(routes.filter(route => route === "revoke").length, 2, "every proof ends, whatever happened");
});

test("cancelling says what Briefcase did, and an upload it never reserved is let go", async () => {
  assert.deepEqual((await ask("DELETE", { operation: OPERATION })).body.data, { state: "cancelled" });
  answers.cancel = [404, { error: { code: "not_found" } }];
  assert.deepEqual((await ask("DELETE", { operation: OPERATION })).body.data, { state: "cancelled" });
  answers.cancel = [200, { state: "receiving" }];
  assert.deepEqual((await ask("DELETE", { operation: OPERATION })).body.data, { state: "stopped" });
});

test("refused before anything is asked of Accounts or Briefcase", async () => {
  const cases: Array<[Method, Record<string, string>, Parameters<typeof ask>[2], number, string]> = [
    ["POST", file, { origin: "https://elsewhere.test" }, 403, "cross_site_request"],
    ["DELETE", { operation: OPERATION }, { origin: "https://elsewhere.test" }, 403, "cross_site_request"],
    ["POST", file, { signedOut: true }, 401, "signed_out"],
    ["POST", file, { left: 10_000 }, 401, "session_refresh_needed"],
    ["POST", { ...file, operation: "../commit" }, {}, 400, "invalid_upload"],
    ["PUT", { operation: OPERATION, upload: "x", name: "a" }, {}, 400, "invalid_upload"],
  ];
  for (const [method, params, options, status, code] of cases) {
    const answer = await ask(method, params, options);
    assert.deepEqual([answer.status, answer.body.error.code], [status, code]);
  }
  applyTestEnv({ SILICON_BRIEFCASE_BACKEND_URL: API, BRIEFCASE_STORAGE_ORIGINS: undefined });
  const off = await ask("POST", file);
  assert.deepEqual([off.status, off.body.error.code], [409, "direct_upload_unavailable"]);
  assert.deepEqual(routes.filter(route => route !== "user-verification" && route !== "revoke"), []);
});

test("a file this website would not take is refused without a reservation", async () => {
  for (const [change, code] of [[{ size: "0" }, "file_empty"], [{ size: "6000000000000" }, "file_too_large"], [{ sha256: "nope" }, "invalid_digest"], [{ name: " " }, "invalid_name"]] as const) {
    assert.equal((await ask("POST", { ...file, ...change })).body.error.code, code);
  }
  assert.ok(!routes.includes("reserve"));
});
