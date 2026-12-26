/**
 * Browser gates against the local chat stack (scripts/chat-stack/up.sh; .dev/stack.json): Silicon Accounts on 9840/9839,
 * dm-api on 4521, and this website as a production build on 4530 (`next build` + `next start`, in .next-e2e so it never
 * shares a build with `pnpm dev` on 4520). web/.env.local (written by up.sh) supplies the secrets; TEST_STACK_JSON or
 * APP_SECRET work too. Override ports with E2E_PORT and API_PORT, and the build directory with E2E_DIST_DIR
 * (`.next-<name>`), so parallel runs on different ports never share a build.
 */
import { randomBytes } from "node:crypto";
import { existsSync, readFileSync } from "node:fs";
import { defineConfig } from "@playwright/test";

function dotenv(path: string): Record<string, string> {
  if (!existsSync(path)) return {};
  const out: Record<string, string> = {};
  for (const line of readFileSync(path, "utf8").split("\n")) {
    const match = /^\s*([A-Z_][A-Z0-9_]*)\s*=\s*(.*?)\s*$/.exec(line);
    if (match && !line.trimStart().startsWith("#")) out[match[1]!] = match[2]!.replace(/^(['"])(.*)\1$/, "$2");
  }
  return out;
}

const local = dotenv(".env.local");
const pick = (name: string, fallback?: string) => process.env[name] || local[name] || fallback;

function appSecret(): string {
  const direct = pick("APP_SECRET");
  if (direct) return direct;
  const stack = process.env.TEST_STACK_JSON;
  if (stack && existsSync(stack)) {
    const secret = (JSON.parse(readFileSync(stack, "utf8")) as { apps?: Record<string, { app_secret?: string }> }).apps?.[pick("APP_ID", "dm")!]?.app_secret;
    if (secret) return secret;
  }
  throw new Error("The browser tests need the app secret of the app on the Accounts stack: set APP_SECRET (or put it in .env.local), or TEST_STACK_JSON=<path to test-stack.json>.");
}

// One session secret for the whole run: workers inherit it from the main process, so the tests can open the cookie.
const sessionSecret = process.env.E2E_SESSION_SECRET || pick("SESSION_SECRET") || randomBytes(48).toString("base64");
process.env.E2E_SESSION_SECRET = sessionSecret;

const PORT = Number(process.env.E2E_PORT || 4530);
const API_PORT = Number(process.env.API_PORT || 4521);
const env = {
  ...(process.env.E2E_TING === "1" ? { SILICON_TING_BACKEND_URL: "http://127.0.0.1:4748" } : {}),
  APP_ID: pick("APP_ID", "dm")!,
  APP_SECRET: appSecret(),
  SILICON_ACCOUNTS_BACKEND_URL: pick("SILICON_ACCOUNTS_BACKEND_URL", "http://127.0.0.1:9839")!,
  SILICON_DM_BACKEND_URL: `http://127.0.0.1:${API_PORT}`,
  // Pages calling DM's service themselves, as in production: needs a dm-api whose SILICON_DM_URL is this site.
  PAGES_CALL_SERVICE: process.env.E2E_DIRECT === "1" ? "direct" : "proxied",
  SESSION_SECRET: sessionSecret,
  REFRESH_STATE_PATH: process.env.REFRESH_STATE_PATH || `.dev/refresh-state-e2e-${PORT}.sqlite`,
  SILICON_DM_URL: `http://127.0.0.1:${PORT}`,
  EXTRA_IMG_ORIGINS: pick("EXTRA_IMG_ORIGINS", "http://127.0.0.1:9844")!,
};
// The tests read these too (e2e/support.ts).
process.env.E2E_BASE_URL = env.SILICON_DM_URL;
process.env.E2E_ACCOUNTS_URL = pick("E2E_ACCOUNTS_URL", "http://localhost:9840");
process.env.E2E_MESSAGING_URL = pick("MOCK_MESSAGING_URL", "http://127.0.0.1:9842");

export default defineConfig({
  testDir: "./e2e",
  // Playwright empties its output directory when a run starts: one per port, so parallel runs keep their own.
  outputDir: `test-results/run-${PORT}`,
  timeout: 120_000,
  expect: { timeout: 15_000 },
  fullyParallel: false,
  workers: 1,
  reporter: [["list"]],
  use: { baseURL: env.SILICON_DM_URL, headless: true, viewport: { width: 1440, height: 900 }, trace: "retain-on-failure", locale: "en-US", timezoneId: "Asia/Kolkata" },
  projects: [
    // Two Carbons sign in with an email code once per run; the specs continue as them (e2e/accounts.setup.ts).
    { name: "setup", testMatch: /accounts\.setup\.ts/, use: { browserName: "chromium" } },
    { name: "e2e", testIgnore: [/screens\.spec\.ts/, /\.setup\.ts/], dependencies: ["setup"], use: { browserName: "chromium" } },
    { name: "screens", testMatch: /screens\.spec\.ts/, dependencies: ["setup"], use: { browserName: "chromium" } },
  ],
  webServer: [
    ...(process.env.E2E_TING === "1" ? [{ command: "node e2e/ting-fixture.mjs", url: "http://127.0.0.1:4747/live", timeout: 10_000 }] : []),
    { command: `./node_modules/.bin/next build && ./node_modules/.bin/next start --port ${PORT}`, url: `http://127.0.0.1:${PORT}/robots.txt`, env: { ...env, PORT: String(PORT), NEXT_DIST_DIR: process.env.E2E_DIST_DIR || ".next-e2e", NEXT_TELEMETRY_DISABLED: "1" }, reuseExistingServer: true, timeout: 420_000 },
  ],
});
