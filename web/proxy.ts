/**
 * Next 16 proxy (formerly middleware), run before every page, prefetches included (route handlers under /api and /auth,
 * the agent files and static files set their own headers and never pass through here, so request bodies stream):
 *
 * - Keeps the session fresh: under 2 minutes left on the access token, it refreshes (single-flight, lib/server/tokens.ts),
 *   writes the new cookie on the response and hands it to the page render as a request cookie, so Server Components
 *   (which cannot write cookies) see a token that is good for the render. A sign-in that ended is cleared.
 * - Sends `/` to the workspace (appConfig.home) when signed in, and a workspace address to the hosted sign-in when not.
 * - A fresh CSP nonce per request and the security headers: script-src 'self' 'nonce-…' 'strict-dynamic' (Next adds the
 *   nonce to its own scripts, the root layout to the theme boot script), img-src for Silicon Accounts and Iris profile
 *   photos (plus EXTRA_IMG_ORIGINS), connect-src 'self' plus DM's service where pages call it themselves (PAGES_CALL_SERVICE), the configured Ting origin for receiver sessions and Briefcase's files, frame-ancestors 'none'.
 *   X-Frame-Options DENY, nosniff, a strict referrer policy, HSTS in production over https.
 */
import { NextResponse, type NextRequest } from "next/server";
import { appConfig } from "./lib/app.config";
import { IRIS_URL } from "./lib/endpoints";
import { accountsPages } from "./lib/server/accounts-pages";
import { EnvError, serverEnv, type ServerEnv } from "./lib/server/env";
import { directOrigins } from "./lib/server/briefcase";
import { freshSession } from "./lib/server/fresh";
import { clearSession, clientHeaders, readSession, sealSession, sessionCookieName, writeAccess, writeSession } from "./lib/server/session";

const isDev = process.env.NODE_ENV === "development";

function contentSecurityPolicy(nonce: string, env: ServerEnv, accounts: string | undefined): string {
  // Files are shown, read (a voice note's waveform) and sent straight from and to Briefcase and its storage.
  const files = directOrigins().map(origin => ` ${origin}`).join("");
  const service = env.apiBrowserOrigin ? ` ${env.apiBrowserOrigin}` : "";
  const images = [...new Set([...(accounts ? [accounts] : []), IRIS_URL, ...env.extraImgOrigins])].join(" ");
  return [
    "default-src 'self'",
    `script-src 'self' 'nonce-${nonce}' 'strict-dynamic'${isDev ? " 'unsafe-eval'" : ""}`,
    "style-src 'self' 'unsafe-inline'",
    `img-src 'self' data: blob: ${images} https:${files}${service}`,
    "font-src 'self' data:",
    `connect-src 'self'${service}${files}${env.tingBrowserOrigin ? ` ${env.tingBrowserOrigin} ${env.tingBrowserOrigin.replace(/^http/, "ws")}` : ""}`,
    `media-src 'self' blob: https:${files}`,
    "object-src 'none'",
    "frame-ancestors 'none'",
    "form-action 'self'",
    "base-uri 'none'",
  ].join("; ");
}

/** Workspace addresses: the nav's sections and everything under them. */
function inWorkspace(pathname: string): boolean {
  return pathname.startsWith("/invite/") || appConfig.nav.some(item => pathname === item.href || pathname.startsWith(`${item.href}/`)) || pathname === appConfig.home;
}

export async function proxy(request: NextRequest) {
  let env: ServerEnv;
  try {
    env = serverEnv();
  } catch (error) {
    if (!(error instanceof EnvError)) throw error;
    console.error(error.message);
    return new NextResponse(`${error.message}\n`, { status: 500, headers: { "Content-Type": "text/plain; charset=utf-8", "Cache-Control": "no-store" } });
  }
  const { pathname } = request.nextUrl;
  // The address as the reader sees it: a client navigation's own `_rsc` marker is not part of it.
  const query = new URLSearchParams(request.nextUrl.search);
  query.delete("_rsc");
  const here = `${pathname}${query.size ? `?${query.toString()}` : ""}`;
  const state = await freshSession(readSession(request), "page", clientHeaders(request));
  const signedIn = state.kind === "fresh" || state.kind === "unavailable";

  let response: NextResponse;
  if (pathname === "/" && signedIn) {
    response = NextResponse.redirect(new URL(appConfig.home, request.url), 307);
  } else if (!signedIn && inWorkspace(pathname)) {
    response = NextResponse.redirect(new URL(`/auth/sign-in?return_to=${encodeURIComponent(here)}`, request.url), 307);
  } else {
    const nonce = btoa(crypto.randomUUID());
    const csp = contentSecurityPolicy(nonce, env, (await accountsPages().catch(() => null))?.origin);
    // The render sees the refreshed (or cleared) session as if the browser had sent it.
    if (state.kind === "fresh" && state.rotated) request.cookies.set(sessionCookieName(), sealSession(state.session));
    if (state.kind === "signed_out" && state.clear) request.cookies.delete(sessionCookieName());
    const requestHeaders = new Headers(request.headers);
    requestHeaders.set("x-nonce", nonce);
    requestHeaders.set("x-kit-path", here);
    requestHeaders.set("Content-Security-Policy", csp);
    response = NextResponse.next({ request: { headers: requestHeaders } });
    response.headers.set("Content-Security-Policy", csp);
    response.headers.set("X-Frame-Options", "DENY");
    response.headers.set("X-Content-Type-Options", "nosniff");
    response.headers.set("Referrer-Policy", "strict-origin-when-cross-origin");
    // The microphone is this site's own (voice notes and dictation ask for it when used); nothing else is.
    response.headers.set("Permissions-Policy", "camera=(), microphone=(self), geolocation=(), payment=()");
    const https = request.nextUrl.protocol === "https:" || request.headers.get("x-forwarded-proto") === "https";
    if (env.production && https) response.headers.set("Strict-Transport-Security", "max-age=63072000; includeSubDomains");
  }
  // The browser's own sign-in to the service is renewed with every page: this server never sees whether it still has it.
  if (state.kind === "fresh") (state.rotated ? writeSession : writeAccess)(response, state.session);
  if (state.kind === "signed_out" && state.clear) clearSession(response);
  return response;
}

export const config = {
  matcher: [
    {
      // Route handlers (the BFF under /api and /auth, the agent files, the icons and the social image) and static files
      // set their own headers. Uploads (POST /api/uploads, files of any size) depend on this exclusion: Next copies a
      // request's body into memory for the paths a proxy runs on (up to experimental.proxyClientMaxBodySize), so the
      // proxy must never run on /api/ (tests/upload-paths.test.ts checks it with Next's own matcher).
      source: "/((?!api/|auth/|_next/static|_next/image|fonts/|favicon\\.ico|icon|apple-icon|og\\.png|robots\\.txt|sitemap\\.xml|llms\\.txt|llms-full\\.txt|manifest\\.webmanifest).*)",
    },
  ],
};
