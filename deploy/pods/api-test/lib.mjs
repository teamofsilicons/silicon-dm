// What every area of the route test shares: calls that go to copy one and copy two in turn, the list of what was
// covered, and the checks that fill it.
import { randomUUID } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { isDeepStrictEqual } from 'node:util';
import { KNOWN } from './known.mjs';

/** With COPIES=1 both addresses are the same server. */
export const SINGLE = process.env.COPIES === '1';
export const COPIES = ['http://one:8080', SINGLE ? 'http://one:8080' : 'http://two:8080'];
/** What the name of a case says when it proves something only with two copies; with one it is shown as skipped. */
const NEEDS_TWO = /\b(other copy|another copy|both copies|copy 2)\b/;
const NEIGHBOURS = 'http://neighbours';
const REPO = process.env.REPO || '/repo';
export const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
export const enc = encodeURIComponent;
export const short = () => randomUUID().slice(0, 8);

/**
 * A word that is in every text, script, name, note and link of this test. api-test.sh looks for it in the logs of the
 * containers afterwards: what people write must not be there.
 */
export const PRIVATE = 'zqprivate';
export const words = (text) => `${text} ${PRIVATE} ${short()}`;

// ------------------------------------------------------------------------------------------------ the routes

const template = (path) => path.replace(/\{[^}]*\}/g, '{}');

/** Every route the service has, read from its router: `GET /api/v1/contacts/{}`. */
export function routerRoutes(root = REPO) {
  const found = [];
  const read = (file, prefix) => {
    const source = readFileSync(`${root}/${file}`, 'utf8').split('#[cfg(test)]')[0];
    for (let at = source.indexOf('.route('); at >= 0; at = source.indexOf('.route(', at + 1)) {
      let depth = 0;
      let end = at + '.route'.length;
      do {
        if (source[end] === '(') depth += 1;
        if (source[end] === ')') depth -= 1;
        end += 1;
      } while (depth);
      const [, path, handlers] = /^\.route\(\s*"([^"]+)",([\s\S]*)$/.exec(source.slice(at, end));
      const full = path.startsWith('/api/') || !prefix(at, source) ? path : `/api/v1${path}`;
      for (const [, method] of handlers.matchAll(/(?<![:\w])(get|post|put|patch|delete)\(/g)) found.push(`${method.toUpperCase()} ${template(full)}`);
    }
  };
  // The routes between `public_api` and `timed_routes` are nested under /api/v1.
  read('src/api/router.rs', (at, source) => at < source.indexOf('let timed_routes'));
  read('src/api/health.rs', () => false);
  return found;
}

/** Every operation openapi.yaml documents, but for the website's own upload routes: no DM service answers those. */
export function documentedRoutes(source = readFileSync(`${REPO}/openapi.yaml`, 'utf8')) {
  const found = [];
  let path = null;
  let inside = false;
  for (const line of source.split('\n')) {
    if (/^\S/.test(line)) inside = line.startsWith('paths:');
    if (!inside) continue;
    path = /^ {2}(\/[^\s:]*(?:\{[^}]*\}[^\s:]*)*):/.exec(line)?.[1] ?? path;
    const method = /^ {4}(get|put|post|patch|delete):/.exec(line)?.[1];
    if (method && !path.startsWith('/api/interface/')) found.push(`${method.toUpperCase()} ${template(path)}`);
  }
  return found;
}

const ROUTES = routerRoutes();
const patterns = ROUTES.map((route) => {
  const [method, path] = route.split(' ');
  return { route, method, fixed: path.split('/').filter((part) => part !== '{}').length, test: new RegExp(`^${path.replace(/[.]/g, '\\.').replace(/\{\}/g, '[^/]+')}$`) };
}).sort((a, b) => b.fixed - a.fixed);
const routeOf = (method, path) => patterns.find((one) => one.method === method && one.test.test(path.split('?')[0]))?.route ?? null;

// ------------------------------------------------------------------------------------------------ calls

let turn = 0;
export const counts = { calls: 0, byCopy: [0, 0] };
const answered = new Map(); // route -> number of calls

/**
 * One request. Without `on` (0 or 1) the calls go to copy one and copy two in turn, so that a value kept in one copy's
 * memory shows up. `as` is an account (or a token); changes get an Idempotency-Key of their own unless `key` says
 * another, or null for none.
 */
export async function call(method, path, { as, on, type, data, body, headers = {}, key } = {}) {
  const copy = on ?? turn++ % 2;
  const full = path.startsWith('/api/') || /^\/(webhook\/|live|ready|health|readyz)/.test(path) ? path : `/api/v1${path}`;
  const token = typeof as === 'string' ? as : as?.token;
  const sent = {
    ...(token && { authorization: token.startsWith('sap_') ? `Proof ${token}` : `Bearer ${token}` }),
    ...(type && { 'content-type': 'application/json' }),
    ...(key !== null && (key || method !== 'GET') && { 'idempotency-key': key ?? randomUUID() }),
    ...headers,
  };
  const response = await fetch(COPIES[copy] + full, { method, headers: sent, body: body ?? (type && JSON.stringify({ type, data })) });
  const bytes = Buffer.from(await response.arrayBuffer());
  let json = null;
  if (/json/.test(response.headers.get('content-type') ?? '')) json = JSON.parse(bytes.toString() || 'null');
  const route = routeOf(method, full);
  counts.calls += 1;
  counts.byCopy[copy] += 1;
  if (route) answered.set(route, (answered.get(route) ?? 0) + 1);
  return {
    method, path: full, route, copy, status: response.status, headers: response.headers, bytes, json,
    type: json?.type, data: json?.data ?? null, error: json?.type === 'error' ? json.data?.error ?? null : null,
  };
}
export const get = (path, as, more = {}) => call('GET', path, { as, ...more });

export async function control(method, path, data) {
  const response = await fetch(`${NEIGHBOURS}:9001/control/${path}`, { method, headers: { 'content-type': 'application/json' }, body: data && JSON.stringify(data) });
  const answer = await response.json();
  if (!response.ok) throw new Error(`the stand-in answered ${response.status} to ${method} ${path}`);
  return answer;
}
export const deepgram = async (method, path, data) => (await fetch(`${NEIGHBOURS}:4540/${path}`, { method, body: data && JSON.stringify(data) })).json();
export const renders = async () => (await deepgram('GET', '_requests')).items.filter((request) => /agent/.test(request.path)).length;

/** Asks until `test` is true, at most `seconds`; answers the last answer. */
export async function until(ask, test, seconds = 15) {
  const end = Date.now() + seconds * 1000;
  for (;;) {
    const answer = await ask();
    if (test(answer) || Date.now() > end) return answer;
    await sleep(100);
  }
}

// ------------------------------------------------------------------------------------------------ accounts

/** The four accounts of the stand-in, each with a token. */
export async function everybody() {
  const all = Object.fromEntries((await control('GET', 'accounts')).accounts.map((account) => [account.id, account]));
  return { ada: all['c:ada'], ben: all['c:ben'], cyd: all['c:cyd'], lab: all['si:lab'] };
}
/** A new account nobody has met: `kind` carbon or silicon. */
export async function fresh(name, { kind = 'carbon', custodian, ...more } = {}) {
  const id = `${kind === 'carbon' ? 'c' : 'si'}:${name}-${short()}`;
  const account = await control('POST', 'accounts', { uuid: randomUUID(), kind, id, display_name: `${name} ${PRIVATE}`, custodian: custodian?.uuid, ...more });
  return { ...account, token: (await control('POST', 'token', { id })).token };
}
export const tokenFor = async (id, more = {}) => (await control('POST', 'token', { id, ...more })).token;
export const proofFor = async (id, scopes, more = {}) => (await control('POST', 'proof', { for: id, issuing_app: 'interface', scopes, ...more })).proof_token;
/** The proof with which the app `briefcase` asks DM whether this account is in a conversation. */
export const askingAbout = async (uuid, { scopes = ['dm.memberships.check', `account:${uuid}`], ...more } = {}) =>
  (await control('POST', 'proof', { issuing_app: 'briefcase', scopes, ...more })).proof_token;
export const SCOPES = ['dm.conversations.read', 'dm.messages.read', 'dm.messages.write', 'dm.receipts.write', 'dm.drafts.write'];

export const at = (conversation, rest = '') => `/conversations/${enc(conversation)}${rest}`;
export const send = (as, recipient_id, message, more = {}, options = {}) =>
  call('POST', '/messages', { as, type: 'message.create', data: { recipient_id, message, ...more }, ...options });
export const idOf = (answer) => answer.data?.['message-id'];

// ------------------------------------------------------------------------------------------------ what was covered

export const KINDS = ['normal', 'sign-in', 'app', 'others', 'input'];
const covered = new Map(); // route -> kind -> number of cases
const excused = new Map(); // `route kind` -> why
export const totals = { ok: 0, failed: 0, known: 0, skipped: 0, byKind: {} };
const failures = [];
const mended = [];
export const hintless = new Map();
let area = '';
let areaCount = 0;

export function begin(name) {
  if (area) console.log(`ok   ${area}: ${areaCount} checks`);
  area = name;
  areaCount = 0;
}

function record(kind, answer, name, passed, detail) {
  const label = `${area}: ${name}`;
  if (SINGLE && passed && NEEDS_TWO.test(name)) {
    totals.skipped += 1;
    console.log(`SKIP ${label}`);
    return true;
  }
  if (answer?.route && KINDS.includes(kind)) {
    const kinds = covered.get(answer.route) ?? {};
    kinds[kind] = (kinds[kind] ?? 0) + 1;
    covered.set(answer.route, kinds);
  }
  areaCount += 1;
  totals.byKind[kind] = (totals.byKind[kind] ?? 0) + 1;
  if (passed) {
    totals.ok += 1;
    if (KNOWN.has(label)) mended.push(label);
    if (process.env.VERBOSE) console.log(`ok   ${label}`);
    return true;
  }
  const said = `${label}${detail ? `\n       ${detail}` : ''}`;
  if (KNOWN.has(label)) {
    totals.known += 1;
    console.log(`KNOWN ${said}`);
  } else {
    totals.failed += 1;
    failures.push(label);
    console.log(`FAIL ${said}`);
  }
  return false;
}
const shown = (answer) => `${answer.method} ${answer.path} at copy ${answer.copy + 1} answered ${answer.status} ${answer.bytes.toString().slice(0, 600)}`;

/** Every field of `wanted` is so in `actual`; otherwise it says which is not. */
export function has(actual, wanted) {
  for (const [field, value] of Object.entries(wanted)) {
    if (!isDeepStrictEqual(actual[field], value)) throw new Error(`${field} is ${JSON.stringify(actual[field])}, not ${JSON.stringify(value)};`);
  }
  return true;
}

/** A plain check that belongs to no route. */
export const check = (name, passed, detail = '') => record('other', null, name, Boolean(passed), detail);

/** The answer is `status` and `test` says that it means the right thing. */
export function good(name, answer, status = 200, test = () => true, kind = 'normal') {
  let right = false;
  let why = '';
  try {
    right = answer.status === status && Boolean(test(answer.data, answer));
  } catch (error) {
    why = `${error} `;
  }
  return record(kind, answer, name, right, `${why}wanted ${status}; ${shown(answer)}`);
}
/** `good` for what a custodian, a member or an app is allowed. */
export const allowed = (name, answer, status, test) => good(name, answer, status, test, 'others');

/** The answer refuses, in DM's shape: the status, the code, words, and a hint where there is one. */
export function refused(kind, name, answer, status, code, test = () => true) {
  const { error } = answer;
  const codes = [code].flat();
  let right = [status].flat().includes(answer.status) && Boolean(error) && codes.includes(error.code) && typeof error.message === 'string' && error.message.length > 5;
  right &&= error.hint === undefined || (typeof error.hint === 'string' && error.hint.length > 5);
  right &&= answer.headers.get('cache-control') === 'no-store' && Boolean(answer.headers.get('x-request-id'));
  if (error && !error.hint) hintless.set(error.code, (hintless.get(error.code) ?? 0) + 1);
  try {
    right &&= Boolean(test(error, answer));
  } catch {
    right = false;
  }
  return record(kind, answer, name, right, `wanted ${[status].flat().join(' or ')} ${codes.join(' or ')}; ${shown(answer)}`);
}

/** Says why a route has no case of a kind. */
export function excuse(kinds, why, ...routes) {
  for (const route of routes) for (const kind of kinds) excused.set(`${template(route.replace(/ (?!\/(api|webhook|live|ready|health|readyz))/, ' /api/v1'))} ${kind}`, why);
}

/** Compares the list with the router and openapi.yaml, prints it, and answers whether everything is well. */
export function finish() {
  begin('');
  const documented = documentedRoutes();
  const undocumented = ROUTES.filter((route) => !documented.includes(route));
  const gone = documented.filter((route) => !ROUTES.includes(route));
  const missing = [];
  let excuses = 0;
  for (const route of ROUTES) {
    const kinds = covered.get(route) ?? {};
    for (const kind of KINDS) {
      if (kinds[kind]) continue;
      if (excused.has(`${route} ${kind}`)) excuses += 1;
      else missing.push(`${route}: no case of the kind "${kind}"`);
    }
  }
  const unused = [...excused.keys()].filter((key) => covered.get(key.slice(0, key.lastIndexOf(' ')))?.[key.slice(key.lastIndexOf(' ') + 1)]);
  const strange = [...excused.keys()].filter((key) => !ROUTES.includes(key.slice(0, key.lastIndexOf(' '))));
  if (process.env.VERBOSE) {
    console.log('\nroute, then its cases by kind');
    for (const route of [...ROUTES].sort((a, b) => a.split(' ')[1].localeCompare(b.split(' ')[1]))) {
      console.log(`  ${route.padEnd(76)} ${KINDS.map((kind) => `${kind} ${covered.get(route)?.[kind] ?? '-'}`).join('  ')}`);
    }
  }
  console.log(`\nroutes: ${ROUTES.length} in the router, ${documented.length} in openapi.yaml, ${ROUTES.filter((route) => answered.has(route)).length} called`);
  for (const route of undocumented) console.log(`FAIL not in openapi.yaml: ${route}`);
  for (const route of gone) console.log(`FAIL in openapi.yaml and not in the router: ${route}`);
  for (const line of missing) console.log(`MISSING ${line}`);
  for (const line of strange) console.log(`FAIL an excuse for a route that is not there: ${line}`);
  for (const line of unused) console.log(`note an excuse is not needed any more: ${line}`);
  console.log(`cases by kind: ${KINDS.map((kind) => `${kind} ${totals.byKind[kind] ?? 0}`).join(', ')}, without a route ${totals.byKind.other ?? 0}; ${excuses} kinds excused`);
  console.log(`calls: ${counts.calls} (${SINGLE ? 'all to one copy' : counts.byCopy.join(' and ')})`);
  console.log(`codes answered without a hint: ${[...hintless.keys()].sort().join(', ')}`);
  for (const label of mended) console.log(`note this known failure passes now, take it out of known.mjs: ${label}`);
  if (failures.length) console.log(`\n${failures.length} failed:\n${failures.map((label) => `  ${label}`).join('\n')}`);
  console.log(`\n${totals.ok} checks passed, ${totals.failed} failed, ${totals.known} known failures, ${totals.skipped} skipped because they need two copies, ${missing.length} cases missing`);
  return totals.failed + missing.length + undocumented.length + gone.length + strange.length === 0;
}
