import { NextResponse, type NextRequest } from "next/server";
import { restarting, stopping, UploadFailure, uploadsSettings, type EnabledUploads } from "./briefcase";
import { basicAuth, EnvError, serverEnv, type ServerEnv } from "./env";
import { json, misconfigured } from "./responses";
import { errorBody, readSession, sameOriginProblem } from "./session";

export function interfaceUpload(request: NextRequest) {
  return (
    request.nextUrl.pathname === "/api/interface/uploads" ||
    request.nextUrl.pathname.startsWith("/api/interface/uploads/")
  );
}
export function uploadOriginProblem(request: NextRequest) {
  return interfaceUpload(request) ? null : sameOriginProblem(request);
}

type UploadIdentity = { at: string; ae: number; acct: { uuid: string } };
export async function uploadIdentity(request: NextRequest): Promise<UploadIdentity | NextResponse> {
  if (!interfaceUpload(request)) {
    return (
      readSession(request) ??
      json(401, errorBody("signed_out", "This browser is not signed in.", "Sign in to DM again."))
    );
  }
  const token = request.headers.get("authorization")?.match(/^Bearer ([^\s,]+)$/i)?.[1];
  const denied = () =>
    json(
      401,
      errorBody(
        "dm_token_required",
        "Use a current access token issued to DM.",
        "Renew the DM token through Silicon Accounts.",
      ),
    );
  if (!token || token.length > 8192) return denied();
  const env = serverEnv();
  try {
    const res = await fetch(`${env.accountsBackendUrl}/v1/oauth/introspect`, {
      method: "POST",
      headers: { Authorization: basicAuth(env) },
      body: new URLSearchParams({ token }),
      cache: "no-store",
      redirect: "error",
      signal: AbortSignal.timeout(5000),
    });
    if (!res.ok) throw new Error("introspection unavailable");
    const live = await res.json();
    if (
      live.active !== true ||
      live.token_type !== "access_token" ||
      live.client_id !== env.appId ||
      typeof live.sub !== "string" ||
      !live.sub ||
      !Number.isFinite(live.exp) ||
      live.exp * 1000 <= Date.now()
    )
      return denied();
    return { at: token, ae: live.exp * 1000, acct: { uuid: live.sub } };
  } catch {
    return json(
      503,
      errorBody("accounts_unavailable", "Silicon Accounts could not verify this sign-in.", "Retry in a moment."),
    );
  }
}

/** An access token with less than this left is not used for an upload (the browser renews its session first). */
const TOKEN_MARGIN_MS = 30_000;

export function failed(failure: UploadFailure): NextResponse {
  return json(failure.status, failure.body(), response => {
    if (failure.retryAfter) response.headers.set("Retry-After", String(Math.ceil(failure.retryAfter)));
  });
}

/** Who asks to save a file, and where it goes; or the answer that refuses it, decided before anything is read or asked. */
export async function uploadCaller(request: NextRequest): Promise<{ env: ServerEnv; settings: EnabledUploads; session: UploadIdentity } | NextResponse> {
  let env: ServerEnv;
  try {
    env = serverEnv();
  } catch (error) {
    if (error instanceof EnvError) return misconfigured(error);
    throw error;
  }
  const problem = uploadOriginProblem(request);
  if (problem) return json(403, errorBody("cross_site_request", problem, "Use this site's own pages."));
  // The server is stopping (a deploy): the page asks again in a moment, of the server that comes next.
  if (stopping()) return failed(restarting());
  const settings = uploadsSettings();
  if (!settings.enabled) return failed(new UploadFailure(503, "uploads_not_configured", settings.reason, "Send a link instead (+\u00a0→\u00a0Add a link)."));
  const session = await uploadIdentity(request);
  if (session instanceof Response) return session;
  if (session.ae - Date.now() < TOKEN_MARGIN_MS) {
    return failed(new UploadFailure(401, "session_refresh_needed", "Your sign-in needs renewing before the file can be saved.", "This page renews it and sends the file again by itself; if this stays, reload the page."));
  }
  return { env, settings, session };
}
