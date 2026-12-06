/**
 * Device sign-in (SIGN_IN=device): how this site signs a Carbon in without DM's app secret, so it can run on your own
 * machine against the live DM service. It is the flow `dm login` uses (RFC 8628, DM's public client):
 *
 *   1. POST /auth/device asks Silicon Accounts for a code (POST /v1/device/authorize, `client_id` alone). The browser
 *      gets the short user code and the page to approve it on; the device code stays sealed in an httpOnly cookie.
 *   2. The Carbon approves the code at Silicon Accounts, in another tab, choosing the account and what to share.
 *   3. POST /auth/device/poll polls the token endpoint (no faster than Accounts' interval); once approved, the tokens
 *      become the same durable server session a hosted sign-in makes, and the browser goes on to where it started.
 *
 * The browser never sees a device code or a token, as with the hosted sign-in. Framework-free apart from the cookie
 * helpers, so the unit tests drive it directly.
 */
import type { NextRequest, NextResponse } from "next/server";
import { appConfig } from "../app.config";
import { serverEnv } from "./env";
import { seal, unseal } from "./seal";
import { cookieOptions, deviceCookieName } from "./session";

/** A device sign-in in progress, sealed in its cookie. */
export interface PendingDevice {
  /** The device code (sad_…): only ever sent back to Accounts. */
  d: string;
  /** Where to go once signed in (a same-site path, already checked). */
  r: string;
  /** When the codes expire (epoch ms). */
  x: number;
  /** Seconds Accounts asks between polls (5 more after each slow_down). */
  i: number;
  /** The earliest the next poll goes to Accounts (epoch ms). */
  n: number;
}

/** What the browser is shown: never the device code. */
export interface DeviceStart {
  user_code: string;
  verification_uri: string;
  verification_uri_complete: string | null;
  expires_at: string;
  interval: number;
}

const PURPOSE = "device";

export function readDevice(request: NextRequest, now = Date.now()): PendingDevice | null {
  return deviceFromCookie(request.cookies.get(deviceCookieName())?.value, now);
}

/** The device sign-in a cookie's value holds, or null (the sign-in page reads it to pick a waiting sign-in back up). */
export function deviceFromCookie(cookie: string | undefined | null, now = Date.now()): PendingDevice | null {
  const value = unseal<PendingDevice>(cookie, PURPOSE);
  if (!value || typeof value.d !== "string" || typeof value.r !== "string" || typeof value.x !== "number" || value.x <= now) return null;
  return value;
}

export function writeDevice(response: NextResponse, pending: PendingDevice): void {
  response.cookies.set(deviceCookieName(), seal(pending, PURPOSE), cookieOptions(Math.max(1, Math.ceil((pending.x - Date.now()) / 1000))));
}

export function clearDevice(response: NextResponse): void {
  response.cookies.set(deviceCookieName(), "", cookieOptions(0));
}

export type StartResult =
  | { ok: true; pending: PendingDevice; shown: DeviceStart }
  | { ok: false; status: number; error: string; description: string };

/** Asks Silicon Accounts for a device code for this app, with the details the hosted sign-in asks for. */
export async function startDevice(returnTo: string, label: string, headers: Record<string, string>): Promise<StartResult> {
  const env = serverEnv();
  const scopes = appConfig.signIn.scopes.filter(scope => /^[a-z_]+$/.test(scope));
  let response: Response;
  try {
    response = await fetch(`${env.accountsApiUrl}/v1/device/authorize`, {
      method: "POST",
      headers: { ...headers, "Content-Type": "application/json", Accept: "application/json" },
      body: JSON.stringify({ client_id: env.appId, ...(scopes.length ? { scope: scopes.join(" ") } : {}), client_label: label }),
      cache: "no-store",
      signal: AbortSignal.timeout(20_000),
    });
  } catch (error) {
    return { ok: false, status: 502, error: "accounts_unreachable", description: `Silicon Accounts could not be reached at ${env.accountsApiUrl}: ${error instanceof Error ? error.message : String(error)}.` };
  }
  const body = (await response.json().catch(() => ({}))) as Record<string, unknown>;
  const deviceCode = body.device_code;
  const userCode = body.user_code;
  const page = body.verification_uri;
  if (!response.ok || typeof deviceCode !== "string" || typeof userCode !== "string" || typeof page !== "string") {
    const error = typeof body.error === "string" ? body.error : (body.error as { code?: unknown } | undefined)?.code;
    return {
      ok: false,
      status: response.ok ? 502 : response.status,
      error: typeof error === "string" ? error : "device_start_failed",
      description: typeof body.error_description === "string" ? body.error_description : `Silicon Accounts answered HTTP ${response.status} when asked for a sign-in code.`,
    };
  }
  // Only ever link the Carbon to a web page: anything else falls back to Accounts' own device page.
  const web = (value: unknown) => {
    try {
      const url = typeof value === "string" ? new URL(value) : null;
      return url && (url.protocol === "https:" || url.protocol === "http:") ? url.href : null;
    } catch {
      return null;
    }
  };
  const now = Date.now();
  const lifetime = typeof body.expires_in === "number" && body.expires_in > 0 ? body.expires_in : 600;
  const interval = typeof body.interval === "number" && body.interval >= 1 ? Math.ceil(body.interval) : 5;
  const expires = now + lifetime * 1000;
  return {
    ok: true,
    pending: { d: deviceCode, r: returnTo, x: expires, i: interval, n: now + interval * 1000 },
    shown: {
      user_code: userCode,
      verification_uri: web(page) ?? `${env.accountsUrl}/device`,
      verification_uri_complete: web(body.verification_uri_complete),
      expires_at: new Date(expires).toISOString(),
      interval,
    },
  };
}
