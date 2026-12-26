/**
 * Next.js config of DM's website, built from the Silicon web kit.
 *
 * Topology: pages call the DM service themselves where its host is beneath this one (PAGES_CALL_SERVICE, lib/client/api.ts), and through this
 * site's proxy otherwise or when their sign-in needs renewing; the optional Ting receiver uses its explicitly permitted
 * cookie origin. The Next server holds the account's Silicon Accounts tokens in a sealed httpOnly cookie:
 *   /api/*          → ${SILICON_DM_BACKEND_URL}/* with Authorization: Bearer (app/api/[...path]/route.ts)
 *   /auth/sign-in   → the hosted sign-in (lib/server/accounts-pages.ts; PKCE S256, state in a sealed cookie)
 *   /auth/callback  → exchanges the code with the app secret, seals the tokens into the session cookie
 *   /auth/sign-out  → revokes the refresh token and clears the cookie
 * No rewrites and nothing from the environment at build time: every value is read per request (lib/server/env.ts), so
 * one build serves any stack.
 *
 * NEXT_DIST_DIR gives a build its own directory (`.next-<name>`), so the e2e run never shares a build with `next dev`.
 * NEXT_OUTPUT=standalone builds a self-contained server for self-hosting (Vercel needs nothing).
 */
import { existsSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import type { NextConfig } from "next";

const root = dirname(fileURLToPath(import.meta.url));

function distDirFromEnv(): string {
  const wanted = process.env.NEXT_DIST_DIR?.trim() || ".next";
  if (!/^\.next(-[A-Za-z0-9_.-]+)?$/.test(wanted)) {
    throw new Error(`NEXT_DIST_DIR must look like .next-<name> (a directory next to package.json, e.g. .next-e2e), got "${wanted}"`);
  }
  return wanted;
}

const distDir = distDirFromEnv();

/**
 * A build in its own directory runs beside the others: point Next's TypeScript setup at a per-directory config that
 * only extends tsconfig.json, so tsconfig.json is never rewritten, and skip the type pass (`pnpm typecheck` is the type
 * gate). As the developer site does.
 */
function isolatedBuild(dir: string): NextConfig["typescript"] {
  const tsconfig = `${dir}.tsconfig.json`;
  const content = `${JSON.stringify({ extends: "./tsconfig.json" }, null, 2)}\n`;
  const path = join(root, tsconfig);
  if (!existsSync(path) || readFileSync(path, "utf8") !== content) {
    const temporary = `${path}.${process.pid}.tmp`;
    writeFileSync(temporary, content);
    renameSync(temporary, path);
  }
  return { tsconfigPath: tsconfig, ignoreBuildErrors: true };
}

const nextConfig: NextConfig = {
  distDir,
  ...(distDir === ".next" ? {} : { typescript: isolatedBuild(distDir) }),
  ...(process.env.NEXT_OUTPUT === "standalone" ? { output: "standalone" as const } : {}),
  reactStrictMode: true,
  poweredByHeader: false,
  devIndicators: false,
  // AGENTS.md is kept by hand; `next dev` must not rewrite it.
  agentRules: false,
  // Keep the listener's exact origin for internal rewrites behind a TLS-terminating proxy.
  skipProxyUrlNormalize: true,
  // The kit lives in an app repository's web/ next to other lockfiles: this directory is its own root.
  turbopack: { root },
  outputFileTracingRoot: root,
  // Profile photos are arbitrary https URLs from Silicon Accounts and Iris: shown as they are, never fetched here.
  images: { unoptimized: true },
  // `next dev` answers its dev assets to localhost only by default; a local stack is also opened on 127.0.0.1.
  allowedDevOrigins: ["127.0.0.1", "localhost"],
  experimental: {
    // How much of a request's body Next copies into memory for proxy.ts, which runs on pages only: never on /api/
    // (uploads of any size stream through app/api/uploads untouched; proxy.ts's matcher and tests/upload-paths.test.ts).
    // No page reads a body (there are no server actions), so this only bounds what a POST to a page can make the server
    // hold: at 128 MB, three such requests from anyone moved a server by 450 MB (production gives it 512 MB).
    proxyClientMaxBodySize: "1mb",
    proxyTimeout: 90_000,
    ...(distDir === ".next" ? {} : { turbopackFileSystemCacheForBuild: false }),
  },
  async headers() {
    return [
      { source: "/api/interface/uploads/:path*", headers: [
        {key:"Access-Control-Allow-Origin",value:"*"},
        {key:"Access-Control-Allow-Methods",value:"GET, HEAD, POST, PUT, DELETE, OPTIONS"},
        {key:"Access-Control-Allow-Headers",value:"Authorization, Content-Type, Range, If-Range, If-None-Match, X-DM-Contract-Version, Idempotency-Key"},
        {key:"Access-Control-Expose-Headers",value:"ETag, Content-Range, Accept-Ranges, Retry-After"}] },
      // The font files never change in place (a new cut gets a new name).
      { source: "/fonts/:path*", headers: [{ key: "Cache-Control", value: "public, max-age=31536000, immutable" }] },
    ];
  },
};

export default nextConfig;
