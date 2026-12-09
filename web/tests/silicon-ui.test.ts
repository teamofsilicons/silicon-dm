/**
 * Silicon UI comes from its npm package, @teamofsilicons/silicon-ui, pinned to one exact version (Silicon UI's rules,
 * §3: never copy library code into the app). DM vendored it in components/silicon-ui until 2026-12-04; this keeps that
 * folder from coming back, and keeps the one temporary copy (the ⌘K palette, web/README.md) marked as an exception.
 */
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

// fileURLToPath, not URL.pathname: on Windows .pathname is "/C:/…", which join() turns into a path that never exists.
const WEB = fileURLToPath(new URL("..", import.meta.url));

test("Silicon UI is the npm package, pinned exactly, with no vendored copy beside it", () => {
  const pkg = JSON.parse(readFileSync(join(WEB, "package.json"), "utf8")) as { dependencies: Record<string, string> };
  assert.match(pkg.dependencies["@teamofsilicons/silicon-ui"] ?? "", /^\d+\.\d+\.\d+$/, "pin @teamofsilicons/silicon-ui to an exact version");
  assert.equal(existsSync(join(WEB, "components", "silicon-ui")), false, "import components from @teamofsilicons/silicon-ui, never a local copy");
  assert.equal(existsSync(join(WEB, "silicon-ui-registry.json")), false);
});

test("the ⌘K palette's local copy says it is temporary and why", () => {
  const source = readFileSync(join(WEB, "components", "foundation", "shell", "command-palette", "command-palette.tsx"), "utf8");
  assert.match(source, /TEMPORARY LOCAL COPY/);
  assert.match(source, /filter/);
});
