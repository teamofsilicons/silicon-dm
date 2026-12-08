/**
 * POST /auth/device {"return_to": "/c"}: starts a device sign-in (SIGN_IN=device only; lib/server/device.ts has the
 * flow). Answers the user code and the Silicon Accounts page to approve it on; the device code goes into a sealed,
 * httpOnly cookie and never reaches the page. Same-origin only (CSRF guard), and never cached.
 */
import type { NextRequest } from "next/server";
import { EnvError, serverEnv } from "@/lib/server/env";
import { startDevice, writeDevice } from "@/lib/server/device";
import { json, misconfigured } from "@/lib/server/responses";
import { clientHeaders, errorBody, safeReturnPath, sameOriginProblem } from "@/lib/server/session";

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
  const body = (await request.json().catch(() => ({}))) as { return_to?: unknown };
  const returnTo = safeReturnPath(typeof body.return_to === "string" ? body.return_to : null);
  // The label Accounts shows on its approval page, so the Carbon knows which sign-in they are approving.
  const label = `DM website on ${new URL(env.publicUrl).host}`;
  const result = await startDevice(returnTo, label, clientHeaders(request));
  if (!result.ok) {
    console.warn(`sign-in: the device code request failed: ${result.status} ${result.error}`);
    const unreachable = result.error === "accounts_unreachable";
    return json(unreachable ? 502 : 503, errorBody(
      unreachable ? "accounts_unreachable" : "device_start_failed",
      unreachable ? "Silicon Accounts could not be reached for a sign-in code." : `Silicon Accounts did not give a sign-in code (${result.error}).`,
      unreachable ? "Check your connection, then try again." : "Try again in a moment; if it keeps happening, DM's sign-in setup may not allow the device flow.",
    ));
  }
  return json(200, { type: "device.started", data: result.shown }, response => writeDevice(response, result.pending));
}
