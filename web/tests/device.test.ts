/**
 * Device sign-in (SIGN_IN=device): the website on your own machine against the live DM service, signing in as DM's
 * public client the way `dm login` does. Without the app secret, every Accounts call names the app with `client_id` and
 * never sends HTTP Basic; the device code stays on the server; production refuses the mode.
 */
import assert from "node:assert/strict";
import { afterEach, beforeEach, test } from "node:test";
import { EnvError, readEnv } from "../lib/server/env";
import { filesSettings, uploadsSettings } from "../lib/server/briefcase";
import { startDevice } from "../lib/server/device";
import { DEVICE_CODE_GRANT, pollDevice, refreshSession, revokeSession } from "../lib/server/tokens";
import { applyTestEnv, json, mockFetch, TEST_ENV, tokenBody } from "./env";

const DEVICE = { SIGN_IN: "device", APP_SECRET: undefined };
const form = (init: RequestInit) => Object.fromEntries(new URLSearchParams(String(init.body)));
const headersOf = (init: RequestInit) => init.headers as Record<string, string>;

let restore: () => void = () => undefined;
beforeEach(() => applyTestEnv(DEVICE));
afterEach(() => {
  restore();
  restore = () => undefined;
  applyTestEnv();
});

const readWith = (overrides: Record<string, string | undefined>) => {
  const source: Record<string, string | undefined> = { ...TEST_ENV, ...overrides };
  for (const [key, value] of Object.entries(overrides)) if (value === undefined) delete source[key];
  return readEnv(source);
};
const problemsOf = (overrides: Record<string, string | undefined>) => {
  try {
    readWith(overrides);
  } catch (error) {
    assert.ok(error instanceof EnvError);
    return error.problems;
  }
  return [];
};

test("settings: device sign-in needs no app secret, defaults to redirect, and is refused in production", () => {
  const env = readWith(DEVICE);
  assert.equal(env.signIn, "device");
  assert.equal(env.appSecret, undefined);
  assert.equal(readWith({}).signIn, "redirect");
  assert.match(problemsOf({ APP_SECRET: undefined })[0]!, /^APP_SECRET is not set\./);
  assert.deepEqual(problemsOf({ SIGN_IN: "magic" }), ['SIGN_IN is "magic"; it is "redirect" (the default) or "device".']);
  assert.match(problemsOf({ ...DEVICE, NODE_ENV: "production" })[0]!, /^SIGN_IN is "device", which is only for running this site on your own machine/);
});

test("settings: uploads are off under device sign-in without the secret, and say why", () => {
  const off = uploadsSettings({ BRIEFCASE_API_URL: "https://api.briefcase.example", SIGN_IN: "device" });
  assert.equal(off.enabled, false);
  assert.match(off.enabled ? "" : off.problem, /APP_SECRET is not set \(device sign-in\)/);
  assert.equal(uploadsSettings({ BRIEFCASE_API_URL: "https://api.briefcase.example", SIGN_IN: "device", APP_SECRET: "sa_app_x" }).enabled, true);
  // Files in messages are still shown: that needs only the browser's session.
  assert.equal(filesSettings({ BRIEFCASE_API_URL: "https://api.briefcase.example", SIGN_IN: "device" }).enabled, true);
});

test("starting asks Accounts for a code as the public client; the device code never reaches the page", async () => {
  const mock = mockFetch(() => json(200, { device_code: "sad_secret", user_code: "WDJB-MJHT", verification_uri: "http://localhost:9590/device", verification_uri_complete: "http://localhost:9590/device?code=WDJB-MJHT", expires_in: 600, interval: 5 }));
  restore = mock.restore;
  const result = await startDevice("/c", "DM website on 127.0.0.1:4260", { "User-Agent": "test" });
  assert.equal(mock.calls[0]!.url, "http://127.0.0.1:9589/v1/device/authorize");
  assert.equal(headersOf(mock.calls[0]!.init).Authorization, undefined);
  assert.deepEqual(JSON.parse(String(mock.calls[0]!.init.body)), { client_id: "webkit", scope: "email timezone", client_label: "DM website on 127.0.0.1:4260" });
  assert.equal(result.ok, true);
  if (!result.ok) return;
  assert.equal(result.pending.d, "sad_secret");
  assert.equal(result.pending.r, "/c");
  assert.ok(!JSON.stringify(result.shown).includes("sad_secret"));
  assert.equal(result.shown.user_code, "WDJB-MJHT");
  assert.equal(result.shown.verification_uri_complete, "http://localhost:9590/device?code=WDJB-MJHT");
});

test("starting never links to anything but a web page", async () => {
  const mock = mockFetch(() => json(200, { device_code: "sad_x", user_code: "AAAA-BBBB", verification_uri: "javascript:alert(1)", verification_uri_complete: "data:text/html,x" }));
  restore = mock.restore;
  const result = await startDevice("/", "DM", {});
  assert.equal(result.ok, true);
  if (!result.ok) return;
  assert.equal(result.shown.verification_uri, "http://localhost:9590/device");
  assert.equal(result.shown.verification_uri_complete, null);
});

test("polling sends the device grant with client_id alone, passes pending through, and saves an approved sign-in", async () => {
  let mock = mockFetch(() => json(400, { error: "authorization_pending", error_description: "Not approved yet." }));
  restore = mock.restore;
  const waiting = await pollDevice("sad_code", {});
  assert.deepEqual(form(mock.calls[0]!.init), { grant_type: DEVICE_CODE_GRANT, device_code: "sad_code", client_id: "webkit" });
  assert.equal(headersOf(mock.calls[0]!.init).Authorization, undefined);
  assert.equal(waiting.ok, false);
  if (!waiting.ok) assert.equal(waiting.error, "authorization_pending");
  restore();
  mock = mockFetch(() => json(200, tokenBody(1)));
  restore = mock.restore;
  const done = await pollDevice("sad_code", {});
  assert.equal(done.ok, true);
  if (done.ok) {
    assert.equal(done.session.acct.id, "c:ada");
    assert.ok(done.session.sid, "a durable session, like a code exchange's");
  }
});

test("refresh and revoke go as the public client without a secret", async () => {
  // The sign-in's first access token is about to expire, so the refresh below goes to Accounts.
  const mock = mockFetch((url, init) => (url.endsWith("/v1/oauth/revoke") ? json(200, {}) : form(init).grant_type === DEVICE_CODE_GRANT ? json(200, { ...tokenBody(1), expires_in: 10 }) : json(200, tokenBody(2))));
  restore = mock.restore;
  const signedIn = await pollDevice("sad_code", {});
  assert.ok(signedIn.ok);
  if (!signedIn.ok) return;
  const refreshed = await refreshSession(signedIn.session, {});
  assert.equal(refreshed.ok, true);
  const refresh = mock.calls.find(call => form(call.init).grant_type === "refresh_token")!;
  assert.equal(form(refresh.init).client_id, "webkit");
  assert.equal(headersOf(refresh.init).Authorization, undefined);
  await revokeSession({ rt: "sar_refresh_2" }, {});
  const revoke = mock.calls.find(call => call.url.endsWith("/v1/oauth/revoke"))!;
  assert.deepEqual(form(revoke.init), { token: "sar_refresh_2", client_id: "webkit" });
  assert.equal(headersOf(revoke.init).Authorization, undefined);
});
