/** Switching conversations in place (lib/chat/switch.ts) and reading the open one from the URL (address.ts). */
import assert from "node:assert/strict";
import { afterEach, test } from "node:test";
import { addressFromPath } from "../lib/chat/address";
import { switchInPlace } from "../lib/chat/switch";

test("addressFromPath reads a conversation's address from its path, encoded or not, and nothing else", () => {
  assert.equal(addressFromPath("/c/c:ada::si:scout"), "c:ada::si:scout");
  assert.equal(addressFromPath("/c/c%3Aada%3A%3Asi%3Ascout"), "c:ada::si:scout");
  assert.equal(addressFromPath("/c/g:product%20design/"), "g:product design");
  assert.equal(addressFromPath("/c"), null);
  assert.equal(addressFromPath("/c/"), null);
  assert.equal(addressFromPath("/settings"), null);
  assert.equal(addressFromPath("/c/g:x/more"), null);
  assert.equal(addressFromPath(null), null);
});

/** A stand-in for the browser's location and history: the pushes it was asked for. */
function at(href: string): string[] {
  const pushed: string[] = [];
  const location = new URL(href);
  (globalThis as { window?: unknown }).window = {
    location,
    history: { pushState: (_state: unknown, _title: string, url: string) => { pushed.push(url); } },
  };
  return pushed;
}

afterEach(() => {
  delete (globalThis as { window?: unknown }).window;
});

test("from one conversation to another in the same view, the address changes in place", () => {
  const pushed = at("http://dm.test/c/c:ada::si:scout");
  assert.equal(switchInPlace("/c/g:launch#00a"), true);
  assert.deepEqual(pushed, ["/c/g:launch#00a"]);
});

test("the custodian's view switches in place within itself", () => {
  const pushed = at("http://dm.test/c/si:scout::c:bo?for=si:scout");
  assert.equal(switchInPlace("/c/si:scout::c:cy?for=si:scout"), true);
  assert.deepEqual(pushed, ["/c/si:scout::c:cy?for=si:scout"]);
});

test("the conversation already open is not pushed again", () => {
  const pushed = at("http://dm.test/c/g:launch");
  assert.equal(switchInPlace("/c/g:launch"), true);
  assert.deepEqual(pushed, []);
});

test("anything that needs another page is left to the router", () => {
  for (const [here, there] of [
    ["http://dm.test/c", "/c/g:launch"], // the inbox is its own page (the list on a phone)
    ["http://dm.test/settings", "/c/g:launch"],
    ["http://dm.test/c/g:launch", "/settings"],
    ["http://dm.test/c/g:launch", "/c/si:scout::c:bo?for=si:scout"], // into a custodian's view
    ["http://dm.test/c/si:scout::c:bo?for=si:scout", "/c/g:launch"], // and out of it
    ["http://dm.test/c/g:launch", "https://elsewhere.test/c/g:launch"],
  ] as const) {
    const pushed = at(here);
    assert.equal(switchInPlace(there), false, `${here} → ${there}`);
    assert.deepEqual(pushed, []);
  }
});

test("without a browser it does nothing", () => {
  assert.equal(switchInPlace("/c/g:launch"), false);
});
