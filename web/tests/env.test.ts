/** The boot check: every setting read at once, one exact sentence per problem, never a secret's value. */
import assert from "node:assert/strict";
import { test } from "node:test";
import { allowedOrigins, callbackUrl, EnvError, readEnv, secureCookies } from "../lib/server/env";
import { TEST_ENV } from "./env";

const read = (overrides: Record<string, string | undefined>) => {
  const source: Record<string, string | undefined> = { ...TEST_ENV, ...overrides };
  for (const [key, value] of Object.entries(overrides)) if (value === undefined) delete source[key];
  return readEnv(source);
};

const problemsOf = (overrides: Record<string, string | undefined>): string[] => {
  try {
    read(overrides);
  } catch (error) {
    assert.ok(error instanceof EnvError, `expected an EnvError, got ${error}`);
    return error.problems;
  }
  assert.fail("expected the environment to be refused");
};

test("a complete environment is read and normalised", () => {
  const env = read({ SILICON_ACCOUNTS_BACKEND_URL: "http://127.0.0.1:9589/", SILICON_DM_BACKEND_URL: "http://127.0.0.1:4261/" });
  assert.equal(env.appId, "webkit");
  assert.equal(env.accountsBackendUrl, "http://127.0.0.1:9589");
  assert.equal(env.backendUrl, "http://127.0.0.1:4261");
  assert.equal(env.publicUrl, "http://127.0.0.1:4260");
  assert.equal(callbackUrl(env), "http://127.0.0.1:4260/auth/callback");
  assert.equal(secureCookies(env), false);
});

test("APP_ID defaults to lib/app.config.ts, and every address to lib/endpoints.ts", () => {
  const env = read({ APP_ID: undefined, SILICON_ACCOUNTS_BACKEND_URL: undefined, SILICON_DM_BACKEND_URL: undefined, SILICON_DM_URL: undefined });
  assert.equal(env.appId, "dm");
  assert.equal(env.accountsBackendUrl, "https://backend.accounts.teamofsilicons.com");
  assert.equal(env.backendUrl, "https://backend.dm.teamofsilicons.com");
  assert.equal(env.publicUrl, "https://dm.teamofsilicons.com");
  assert.equal(env.apiBrowserOrigin, "https://backend.dm.teamofsilicons.com");
});

test("every missing setting is named at once, with what to set", () => {
  const problems = problemsOf({ APP_SECRET: undefined, SESSION_SECRET: undefined });
  assert.equal(problems.length, 2);
  assert.match(problems[0]!, /^APP_SECRET is not set\. It is the app secret of "webkit" \(sa_app_…\)/);
  assert.match(problems[1]!, /^SESSION_SECRET is not set\. .*openssl rand -base64 48$/);
  const error = (() => { try { read({ SESSION_SECRET: undefined }); } catch (failure) { return failure as EnvError; } })()!;
  assert.match(error.message, /^DM cannot start: one setting is missing or wrong\.\n {2}- SESSION_SECRET is not set\./);
});

test("malformed values are refused with the reason, and secrets are never echoed", () => {
  const secret = "not-a-secret-value-123";
  const problems = problemsOf({ APP_SECRET: secret, SESSION_SECRET: "too short", APP_ID: "Web Kit!" });
  assert.ok(problems.some(problem => problem.startsWith('APP_ID is "Web Kit!"; an app_id is 2 to 40 characters')));
  assert.ok(problems.includes('APP_SECRET does not look like a Silicon Accounts app secret: those start with "sa_app_". Copy the secret of "Web Kit!" exactly.'));
  assert.ok(problems.includes("SESSION_SECRET is 9 bytes; it must be at least 32. Generate one with: openssl rand -base64 48"));
  assert.ok(!problems.join(" ").includes(secret), "the secret's value never appears");
  assert.ok(!problems.join(" ").includes("too short"), "the session secret's value never appears");
});

test("URLs must be http(s) origins where an origin is meant", () => {
  assert.deepEqual(problemsOf({ SILICON_ACCOUNTS_BACKEND_URL: "accounts.example" }), ['SILICON_ACCOUNTS_BACKEND_URL is "accounts.example", which is not a URL. Set it to something like https://backend.accounts.teamofsilicons.com.']);
  assert.deepEqual(problemsOf({ SILICON_DM_URL: "https://example.test/app" }), ['SILICON_DM_URL is "https://example.test/app"; it must be an origin alone (scheme://host[:port]) without the path "/app", like https://dm.teamofsilicons.com.']);
  assert.deepEqual(problemsOf({ SILICON_ACCOUNTS_BACKEND_URL: "ftp://accounts.example" }), ['SILICON_ACCOUNTS_BACKEND_URL is "ftp://accounts.example"; it must start with https:// (or http:// for a local stack), like https://backend.accounts.teamofsilicons.com.']);
  assert.deepEqual(problemsOf({ SILICON_DM_BACKEND_URL: "https://user:pw@api.example" }), ['SILICON_DM_BACKEND_URL is "https://user:pw@api.example"; it must not carry credentials, a query or a #fragment. Set it to something like https://backend.dm.teamofsilicons.com.']);
  assert.deepEqual(problemsOf({ EXTRA_IMG_ORIGINS: "http://127.0.0.1:9594, nope" }), ['EXTRA_IMG_ORIGINS has "nope", which is not an origin; each entry must look like https://example.com.']);
});

test("production needs https outside loopback", () => {
  assert.deepEqual(problemsOf({ NODE_ENV: "production", SILICON_DM_URL: "http://remind.example" }), ['SILICON_DM_URL is "http://remind.example"; in production it must use https:// (plain http is only for localhost and 127.0.0.1).']);
  const env = read({ NODE_ENV: "production", SILICON_DM_URL: "https://dm.example", SILICON_ACCOUNTS_BACKEND_URL: undefined });
  assert.equal(secureCookies(env), true);
  assert.equal(env.production, true);
  // A local production run (next start on a loopback address) is fine.
  assert.equal(read({ NODE_ENV: "production" }).publicUrl, "http://127.0.0.1:4260");
});

test("the same-origin guard accepts this site, EXTRA_ORIGINS and, in development, its loopback twin", () => {
  const dev = allowedOrigins(read({ EXTRA_ORIGINS: "https://webkit.example" }));
  assert.ok(dev.has("http://127.0.0.1:4260"));
  assert.ok(dev.has("http://localhost:4260"));
  assert.ok(dev.has("https://webkit.example"));
  assert.ok(!dev.has("http://localhost:4261"));
  const production = allowedOrigins(read({ NODE_ENV: "production", SILICON_DM_URL: "https://webkit.example" }));
  assert.deepEqual([...production], ["https://webkit.example"]);
});

test("Ting is optional and allows exactly one secure origin (HTTP only on loopback)", () => {
  assert.equal(read({}).tingBrowserOrigin, undefined);
  assert.equal(read({ SILICON_TING_BACKEND_URL: "https://ting.example/" }).tingBrowserOrigin, "https://ting.example");
  assert.equal(read({ SILICON_TING_BACKEND_URL: "http://127.0.0.1:4748" }).tingBrowserOrigin, "http://127.0.0.1:4748");
  for (const origin of ["http://ting.example", "https://ting.example/path", "https://ting.example?token=bad", "https://ting.example#fragment", "https://*.example", "https://ting.example https://evil.example"]) {
    assert.ok(problemsOf({ SILICON_TING_BACKEND_URL: origin }).some(problem => problem.startsWith("SILICON_TING_BACKEND_URL")));
  }
});

test("pages call the service themselves where this site's cookie reaches it, unless told otherwise", () => {
  const site = { SILICON_DM_URL: "https://dm.example" };
  const service = (url: string, calls?: string) => read({ ...site, SILICON_DM_BACKEND_URL: url, PAGES_CALL_SERVICE: calls }).apiBrowserOrigin;
  assert.equal(service("https://backend.dm.example/"), "https://backend.dm.example");
  assert.equal(service("https://backend.dm.example", "proxied"), undefined);
  for (const elsewhere of ["https://api.example", "https://evildm.example", "http://127.0.0.1:4521"]) {
    assert.equal(service(elsewhere), undefined, elsewhere);
    assert.ok(problemsOf({ ...site, SILICON_DM_BACKEND_URL: elsewhere, PAGES_CALL_SERVICE: "direct" }).some(problem => problem.startsWith("PAGES_CALL_SERVICE")), elsewhere);
  }
  // One machine: both share a host, and a dm-api may serve several sites, so pages go through this one unless asked.
  assert.equal(read({}).apiBrowserOrigin, undefined);
  assert.equal(read({ PAGES_CALL_SERVICE: "direct" }).apiBrowserOrigin, "http://127.0.0.1:4261");
  assert.ok(problemsOf({ PAGES_CALL_SERVICE: "yes" }).some(problem => problem.startsWith("PAGES_CALL_SERVICE")));
});
