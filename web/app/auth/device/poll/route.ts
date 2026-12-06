/**
 * POST /auth/device/poll: one check on the device sign-in this browser started (POST /auth/device). The page calls it
 * every few seconds; this route only asks Silicon Accounts once Accounts' interval has passed, so a fast or second tab
 * never earns a slow_down. Answers:
 *
 *   200 {"type": "device.pending", "data": {"interval": 5}}          not approved yet: ask again after `interval` seconds
 *   200 {"type": "device.signed_in", "data": {"return_to": "/c"}}    approved: the session cookie is set
 *   400 device_not_started / 410 device_expired / 403 device_denied   start again
 *
 * Same-origin only (CSRF guard), and never cached.
 */
import type { NextRequest } from "next/server";
import { EnvError, serverEnv } from "@/lib/server/env";
import { clearDevice, readDevice, writeDevice } from "@/lib/server/device";
import { json, misconfigured } from "@/lib/server/responses";
import { clientHeaders, errorBody, readSession, sameOriginProblem, writeSession } from "@/lib/server/session";
import { pollDevice, revokeSession } from "@/lib/server/tokens";

export const dynamic = "force-dynamic";

export async function POST(request: NextRequest) {
  let env;
  try {
    env = serverEnv();
  } catch (error) {
    if (error instanceof EnvError) return misconfigured(error);
    throw error;
  }
  const problem = sameOriginProblem(request);
  if (problem) return json(403, errorBody("cross_site_request", problem, "Sign in from this site's own sign-in page."));
  if (env.signIn !== "device") {
    return json(404, errorBody("device_sign_in_off", "This site signs in with the hosted Silicon Accounts sign-in, not with a code.", "Use Continue with Silicon Accounts on the sign-in page."));
  }
  const pending = readDevice(request);
  if (!pending) {
    return json(400, errorBody("device_not_started", "No sign-in code is waiting in this browser, or it expired.", "Get a new code."), clearDevice);
  }
  const now = Date.now();
  if (now < pending.n) return json(200, { type: "device.pending", data: { interval: Math.ceil((pending.n - now) / 1000) } });

  const headers = clientHeaders(request);
  const result = await pollDevice(pending.d, headers);
  if (result.ok) {
    const replaced = readSession(request);
    if (replaced && replaced.rt !== result.session.rt && (!replaced.sid || replaced.sid !== result.session.sid)) await revokeSession(replaced, headers);
    return json(200, { type: "device.signed_in", data: { return_to: pending.r } }, response => {
      writeSession(response, result.session);
      clearDevice(response);
    });
  }
  switch (result.error) {
    case "authorization_pending":
    case "slow_down": {
      // RFC 8628: slow_down adds 5 seconds to the interval for the rest of this sign-in.
      const interval = result.error === "slow_down" ? pending.i + 5 : pending.i;
      const next = { ...pending, i: interval, n: Date.now() + interval * 1000 };
      return json(200, { type: "device.pending", data: { interval } }, response => writeDevice(response, next));
    }
    case "access_denied":
      return json(403, errorBody("device_denied", "The sign-in was declined at Silicon Accounts.", "Get a new code if that was a mistake."), clearDevice);
    case "expired_token":
      return json(410, errorBody("device_expired", "The sign-in code expired before it was approved (codes last 10 minutes).", "Get a new code."), clearDevice);
    default: {
      console.warn(`sign-in: the device poll failed: ${result.status} ${result.error}`);
      const unreachable = result.error === "accounts_unreachable";
      // Anything else ends this code: a device code that already gave its tokens, or a refusal, never works again.
      const ended = result.error === "invalid_grant" || (result.status >= 400 && result.status < 500);
      return json(ended ? 400 : 503, errorBody(
        unreachable ? "accounts_unreachable" : ended ? "device_failed" : "device_poll_failed",
        unreachable ? "Silicon Accounts could not be reached to finish the sign-in." : `Silicon Accounts did not finish the sign-in (${result.error}).`,
        ended ? "Get a new code." : "This page keeps trying.",
      ), ended ? clearDevice : undefined);
    }
  }
}
