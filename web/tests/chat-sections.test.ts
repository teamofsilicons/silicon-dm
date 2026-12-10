/** The conversation list's sections (lib/chat/sections.ts): Silicons as a roster, then Groups and People by activity. */
import assert from "node:assert/strict";
import { test } from "node:test";
import { conversationSections, inSectionOrder, keepPlaces, sectionOf } from "../lib/chat/sections";
import type { AccountRef } from "../lib/chat/types";

const ada: AccountRef = { type: "carbon", id: "c:ada", uuid: "u-ada", display_name: "Ada" };
const bo: AccountRef = { type: "carbon", id: "c:bo", uuid: "u-bo", display_name: "Bo" };
const cy: AccountRef = { type: "carbon", id: "c:cy", uuid: "u-cy", display_name: "Cy" };
const scout: AccountRef = { type: "silicon", id: "si:scout", uuid: "u-scout", display_name: "Scout", custodian: ada };
const atlas: AccountRef = { type: "silicon", id: "si:atlas", uuid: "u-atlas", display_name: "Atlas" };
const zed: AccountRef = { type: "silicon", id: "si:zed", uuid: "u-zed", display_name: "Zed" };
const sol: AccountRef = { type: "silicon", id: "si:sol", uuid: "u-sol", display_name: "Sol" };

const chat = (id: string, ...others: AccountRef[]) => ({ id, participants: [ada, ...others], group: undefined });
const group = (id: string, name: string) => ({ id, participants: [ada, bo, scout], group: { name } as never });

test("sectionOf puts one Silicon in Silicons, a group or several in Groups, and one Carbon or yourself in People", () => {
  assert.equal(sectionOf(chat("a", scout), ada), "silicons");
  assert.equal(sectionOf(group("g:design", "Design"), ada), "groups");
  assert.equal(sectionOf(chat("b", bo, cy), ada), "groups");
  assert.equal(sectionOf(chat("c", bo), ada), "people");
  assert.equal(sectionOf({ id: "self", participants: [ada], group: undefined }, ada), "people");
});

test("Silicons are a roster by name with yours first; Groups and People keep the list's order", () => {
  // The list's own order: newest activity first.
  const items = [chat("zed", zed), chat("bo", bo), group("g:b", "Beta"), chat("atlas", atlas), chat("sol", sol), group("g:a", "Alpha"), chat("scout", scout), chat("cy", cy)];
  const sections = conversationSections(items, ada, [sol]);
  assert.deepEqual(sections.map(section => section.key), ["silicons", "groups", "people"]);
  const [silicons, groups, people] = sections;
  // Scout names Ada as its custodian, Sol is in custodian_of: both are hers, then the others, each by name.
  assert.deepEqual(silicons!.rows.map(row => row.id), ["scout", "sol", "atlas", "zed"]);
  assert.equal(silicons!.yours, 2);
  assert.deepEqual(groups!.rows.map(row => row.id), ["g:b", "g:a"]);
  assert.deepEqual(people!.rows.map(row => row.id), ["bo", "cy"]);
  assert.deepEqual(inSectionOrder(items, ada, [sol]).map(row => row.id), ["scout", "sol", "atlas", "zed", "g:b", "g:a", "bo", "cy"]);
});

test("in a custodian's view nothing is 'yours', and an empty section is still there", () => {
  const sections = conversationSections([chat("scout", scout), chat("atlas", atlas)], ada);
  // Without custodian_of, Scout still names Ada as its custodian.
  assert.equal(sections[0]!.yours, 1);
  const viewed = conversationSections([{ id: "x", participants: [scout, bo], group: undefined }], scout);
  assert.equal(viewed[0]!.yours, 0);
  assert.deepEqual(viewed.map(section => section.rows.length), [0, 0, 1]);
});

test("keepPlaces holds rows where they were while the pointer is over the list; newcomers go last", () => {
  const rows = [{ id: "b" }, { id: "new" }, { id: "a" }, { id: "c" }];
  assert.deepEqual(keepPlaces(rows, null).map(row => row.id), ["b", "new", "a", "c"]);
  const frozen = new Map([["a", 0], ["b", 1], ["c", 2]]);
  assert.deepEqual(keepPlaces(rows, frozen).map(row => row.id), ["a", "b", "c", "new"]);
});
