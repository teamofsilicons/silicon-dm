/**
 * The server's settings, read from the environment at request time (never baked into the build, so one build serves any
 * stack) and checked together: instrumentation.ts stops the server at boot when anything is missing or malformed, with
 * one exact line per problem, and a route that needs a setting answers the same words instead of guessing.
 *
 *   APP_ID             this app's Silicon Accounts app_id                   [default: appConfig.appId]
 *   APP_SECRET         the app secret (sa_app_…). Server only: the code exchange, refresh and revoke send it (HTTP Basic)
 *   SILICON_ACCOUNTS_BACKEND_URL   the Silicon Accounts service, called server to server; its pages (the hosted sign-in)
 *                      follow from it (lib/server/accounts-pages.ts)        [default: lib/endpoints.ts]
 *   SILICON_DM_BACKEND_URL         this app's own service; /api/* and apiFetch() call it with Authorization: Bearer
 *                                                                           [default: lib/endpoints.ts]
 *   SILICON_DM_URL     this site's origin; the redirect URI registered at Accounts is exactly
 *                      {SILICON_DM_URL}/auth/callback                       [default: lib/endpoints.ts]
 *   PAGES_CALL_SERVICE optional, "direct" or "proxied": whether pages call the service themselves, with the access token
 *                      in a cookie only it gets, or through this site's /api. [default: direct when the service's host is
 *                      beneath this site's, as in production]
 *   SILICON_TING_BACKEND_URL       optional: Ting's service, for live updates in open pages; unset, pages ask DM alone
 *   SESSION_SECRET     at least 32 bytes of randomness; seals the session cookies (openssl rand -base64 48)
 *   EXTRA_IMG_ORIGINS  optional, comma separated: more origins the CSP lets images load from (a local mock Iris)
 *   EXTRA_ORIGINS      optional, comma separated: more origins allowed to send state-changing requests (CSRF guard)
 *
 * Framework-free (no Next imports), so the unit tests and the boot check use it directly.
 */
import { appConfig } from "../app.config";
import { ACCOUNTS_BACKEND_URL, DM_BACKEND_URL, DM_URL } from "../endpoints";

export interface ServerEnv {
  appId: string;
  appSecret: string;
  /** Where this server calls Silicon Accounts (an origin). */
  accountsBackendUrl: string;
  /** The app's own service (an origin). */
  backendUrl: string;
  /** The same service where pages call it themselves; absent: they go through this site's /api proxy. */
  apiBrowserOrigin?: string;
  sessionSecret: string;
  /** This site's origin (no trailing slash). */
  publicUrl: string;
  extraImgOrigins: string[];
  extraOrigins: string[];
  /** Ting's service, for its cookie sign-in and WebSocket; absent keeps HTTP recovery only. */
  tingBrowserOrigin?: string;
  production: boolean;
}

/** Thrown when the environment cannot run the kit; `problems` has one exact sentence per setting. */
export class EnvError extends Error {
  readonly problems: string[];
  constructor(problems: string[]) {
    super(
      `${appConfig.name} cannot start: ${problems.length === 1 ? "one setting is" : `${problems.length} settings are`} missing or wrong.\n` +
        problems.map(problem => `  - ${problem}`).join("\n") +
        "\nSee .env.example and README.md (Environment) for what each one is.",
    );
    this.name = "EnvError";
    this.problems = problems;
  }
}

export const APP_ID_PATTERN = /^[a-z0-9][a-z0-9_-]{1,39}$/;
const LOOPBACK = new Set(["localhost", "127.0.0.1", "[::1]"]);

type Source = Record<string, string | undefined>;

function value(source: Source, name: string): string | undefined {
  const raw = source[name];
  if (raw === undefined) return undefined;
  const trimmed = raw.trim();
  return trimmed === "" ? undefined : trimmed;
}

/**
 * An address setting: an origin alone (no path, query or fragment) over http(s), https outside loopback in production.
 * Returns the normalised value (no trailing slash) or pushes a problem.
 */
function origin(name: string, raw: string, production: boolean, problems: string[], example: string): string | null {
  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    problems.push(`${name} is "${raw}", which is not a URL. Set it to something like ${example}.`);
    return null;
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    problems.push(`${name} is "${raw}"; it must start with https:// (or http:// for a local stack), like ${example}.`);
    return null;
  }
  if (parsed.username || parsed.password || parsed.search || parsed.hash) {
    problems.push(`${name} is "${raw}"; it must not carry credentials, a query or a #fragment. Set it to something like ${example}.`);
    return null;
  }
  if (parsed.pathname !== "/") {
    problems.push(`${name} is "${raw}"; it must be an origin alone (scheme://host[:port]) without the path "${parsed.pathname}", like ${example}.`);
    return null;
  }
  if (production && parsed.protocol === "http:" && !LOOPBACK.has(parsed.hostname)) {
    problems.push(`${name} is "${raw}"; in production it must use https:// (plain http is only for localhost and 127.0.0.1).`);
    return null;
  }
  return parsed.origin;
}

function origins(name: string, raw: string | undefined, problems: string[]): string[] {
  if (!raw) return [];
  const out: string[] = [];
  for (const entry of raw.split(",").map(part => part.trim()).filter(Boolean)) {
    try {
      const parsed = new URL(entry);
      if ((parsed.protocol === "http:" || parsed.protocol === "https:") && parsed.pathname === "/" && !parsed.search && !parsed.hash) out.push(parsed.origin);
      else problems.push(`${name} has "${entry}"; each entry must be an origin (scheme://host[:port]), separated by commas.`);
    } catch {
      problems.push(`${name} has "${entry}", which is not an origin; each entry must look like https://example.com.`);
    }
  }
  return out;
}

/** Reads and checks every setting at once. Throws EnvError listing every problem (never a secret's value). */
export function readEnv(source: Source = process.env): ServerEnv {
  const problems: string[] = [];
  const production = source.NODE_ENV === "production";

  const appId = value(source, "APP_ID") ?? appConfig.appId;
  if (!APP_ID_PATTERN.test(appId)) {
    problems.push(`APP_ID is "${appId}"; an app_id is 2 to 40 characters of a-z, 0-9, "-" and "_" (the one Silicon Apps gave this app).`);
  }

  const appSecret = value(source, "APP_SECRET");
  if (!appSecret) {
    problems.push(`APP_SECRET is not set. It is the app secret of "${appId}" (sa_app_…), shown once when the app was created in Silicon Apps; set it on the server only.`);
  } else if (!appSecret.startsWith("sa_app_")) {
    problems.push(`APP_SECRET does not look like a Silicon Accounts app secret: those start with "sa_app_". Copy the secret of "${appId}" exactly.`);
  }

  const address = (name: string, fallback: string) => origin(name, value(source, name) ?? fallback, production, problems, fallback);
  const accountsBackendUrl = address("SILICON_ACCOUNTS_BACKEND_URL", ACCOUNTS_BACKEND_URL);
  const backendUrl = address("SILICON_DM_BACKEND_URL", DM_BACKEND_URL);
  const publicUrl = address("SILICON_DM_URL", DM_URL);

  const sessionSecret = value(source, "SESSION_SECRET");
  if (!sessionSecret) {
    problems.push("SESSION_SECRET is not set. It seals the session cookies: at least 32 random bytes, for example the output of: openssl rand -base64 48");
  } else {
    const bytes = Buffer.byteLength(sessionSecret, "utf8");
    if (bytes < 32) problems.push(`SESSION_SECRET is ${bytes} bytes; it must be at least 32. Generate one with: openssl rand -base64 48`);
  }

  const tingRaw = value(source, "SILICON_TING_BACKEND_URL");
  if (tingRaw?.includes("*")) problems.push("SILICON_TING_BACKEND_URL must name one exact host, without wildcards.");
  // It goes into the pages' security policy, so plain http is for this machine alone, in development too.
  const tingBrowserOrigin = tingRaw ? origin("SILICON_TING_BACKEND_URL", tingRaw, true, problems, "https://ting.example") ?? undefined : undefined;

  const calls = value(source, "PAGES_CALL_SERVICE");
  if (calls && calls !== "direct" && calls !== "proxied") problems.push(`PAGES_CALL_SERVICE is "${calls}"; it must be direct or proxied, or stay unset.`);
  let apiBrowserOrigin: string | undefined;
  if (backendUrl && publicUrl && calls !== "proxied") {
    const [service, site] = [new URL(backendUrl), new URL(publicUrl)];
    const sameScheme = service.protocol === site.protocol;
    const beneath = service.hostname.endsWith(`.${site.hostname}`);
    if (sameScheme && (beneath || (calls === "direct" && service.hostname === site.hostname))) apiBrowserOrigin = backendUrl;
    else if (calls === "direct") {
      problems.push(`PAGES_CALL_SERVICE is direct, and SILICON_DM_BACKEND_URL is "${backendUrl}"; its host must be ${site.hostname} or one under it, over ${site.protocol}// too, or no cookie of this site would reach it.`);
    }
  }

  const extraImgOrigins = origins("EXTRA_IMG_ORIGINS", value(source, "EXTRA_IMG_ORIGINS"), problems);
  const extraOrigins = origins("EXTRA_ORIGINS", value(source, "EXTRA_ORIGINS"), problems);

  if (problems.length || !appSecret || !accountsBackendUrl || !backendUrl || !sessionSecret || !publicUrl) {
    throw new EnvError(problems.length ? problems : ["The environment could not be read."]);
  }
  return { appId, appSecret, accountsBackendUrl, backendUrl, sessionSecret, publicUrl, extraImgOrigins, extraOrigins, production, ...(apiBrowserOrigin ? { apiBrowserOrigin } : {}), ...(tingBrowserOrigin ? { tingBrowserOrigin } : {}) };
}

const KEYS = ["NODE_ENV", "APP_ID", "APP_SECRET", "SILICON_ACCOUNTS_BACKEND_URL", "SILICON_DM_BACKEND_URL", "SILICON_DM_URL", "PAGES_CALL_SERVICE", "SESSION_SECRET", "EXTRA_IMG_ORIGINS", "EXTRA_ORIGINS", "SILICON_TING_BACKEND_URL"];
let cached: { fingerprint: string; env: ServerEnv } | null = null;

/** The checked settings (cached until the environment changes). Throws EnvError like readEnv. */
export function serverEnv(): ServerEnv {
  const fingerprint = KEYS.map(key => process.env[key] ?? "").join("\u0000");
  if (cached?.fingerprint === fingerprint) return cached.env;
  const env = readEnv(process.env);
  cached = { fingerprint, env };
  return env;
}

/** The redirect URI registered for this app at Silicon Accounts: exactly {SILICON_DM_URL}/auth/callback. */
export const callbackUrl = (env: ServerEnv = serverEnv()) => `${env.publicUrl}/auth/callback`;

/** Cookies are Secure and `__Host-` prefixed when this site is served over https. */
export const secureCookies = (env: ServerEnv = serverEnv()) => env.publicUrl.startsWith("https://");

/** HTTP Basic credentials of this app (the code exchange, refresh, revoke). */
export function basicAuth(env: ServerEnv = serverEnv()): string {
  return `Basic ${Buffer.from(`${env.appId}:${env.appSecret}`, "utf8").toString("base64")}`;
}

/** Origins allowed to send state-changing requests: this site, EXTRA_ORIGINS, and its loopback twin in development. */
export function allowedOrigins(env: ServerEnv = serverEnv()): Set<string> {
  const out = new Set<string>([env.publicUrl, ...env.extraOrigins]);
  if (!env.production) {
    const own = new URL(env.publicUrl);
    if (LOOPBACK.has(own.hostname)) for (const host of ["localhost", "127.0.0.1"]) out.add(`${own.protocol}//${host}${own.port ? `:${own.port}` : ""}`);
  }
  return out;
}
