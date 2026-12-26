/**
 * Silicon UI comes from npm (@teamofsilicons/silicon-ui), never from files copied into this repository again. Its look
 * changes between versions, so the version is exact and an update is a deliberate change someone has looked at. It
 * shares this site's one copy of motion: with a second one, <MotionConfig reducedMotion="user"> (providers.tsx) would
 * not reach Silicon UI's components.
 */
import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const WEB = new URL("..", import.meta.url).pathname;
const read = (path: string) => readFileSync(join(WEB, path), "utf8");

test("Silicon UI is pinned to one exact version, with one copy of motion", () => {
  const { dependencies } = JSON.parse(read("package.json")) as { dependencies: Record<string, string> };
  assert.match(dependencies["@teamofsilicons/silicon-ui"] ?? "", /^\d+\.\d+\.\d+$/, "pin the exact version, without ^ or ~");
  const copies = new Set([...read("pnpm-lock.yaml").matchAll(/^ {2}motion@([^:(]+)/gm)].map(match => match[1]));
  assert.deepEqual([...copies], [dependencies.motion], "Silicon UI must use this site's motion: see the overrides in pnpm-workspace.yaml");
});

test("nothing imports a copied Silicon UI", () => {
  assert.ok(!existsSync(join(WEB, "components/silicon-ui")), "components/silicon-ui is back: import from @teamofsilicons/silicon-ui instead");
  const files = ["app", "components", "lib", "styles"].flatMap(folder =>
    readdirSync(join(WEB, folder), { recursive: true, encoding: "utf8" }).filter(path => /\.(tsx?|css)$/.test(path)).map(path => join(folder, path)));
  assert.ok(files.length > 100, "the walk found the site's files");
  const old = files.filter(path => /(?:from|import|@import)\s*\(?\s*["'][^"']*components\/silicon-ui\//.test(read(path)));
  assert.deepEqual(old, []);
});
