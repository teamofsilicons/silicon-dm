#!/usr/bin/env node
// Stand-ins for the services DM asks, for tests of the finished image. One Node process without packages, never
// deployed: it knows everybody's sign-in and invents every answer.
//
//   9001 Silicon Accounts   keys and issuer, introspection, account lookups, proofs, signed webhooks
//   9002 Ting               subscriptions and the publisher WebSocket; it checks DM's proofs
//   9003 Silicon Contacts   an address book in memory per account
//   9004 Postmark           takes mail and sends none
//   4540 Deepgram, 4543 Giphy   the stand-ins of scripts/chat-stack
//
// Accounts: c:ada and c:ben (Carbons), si:lab (a Silicon, custodian c:ada), c:cyd (a third Carbon who is in nothing).
// More with POST /control/accounts.
//
// Test controls, all on 9001 (JSON in, JSON out):
//   GET  /control/accounts                                    everybody, with a fresh access token each
//   POST /control/accounts   {uuid, kind, id, display_name?, pfp_url?, custodian?}   add or change an account
//   POST /control/token      {id, claims?, key?}               an access token; `claims` replaces claims (exp, aud, iss,
//                                                             fid: null removes one), key "other" signs with a foreign key
//   POST /control/sign-out   {token}                           this sign-in has ended (introspection says so)
//   POST /control/proof      {for, issuing_app, scopes, seconds?}   a User verification proof for DM; without `for`,
//                            an App verification proof: the app speaks for itself
//   POST /control/end-proof  {proof}                           this proof has ended
//   POST /control/webhook    {type, data, occurred_at?, event_id?, age_seconds?}   {headers, body}, signed for DM
//   POST /control/refuse     {service: "accounts"|"ting"|"contacts"|"postmark", path?, status?, code?, count?, delay_ms?}
//   GET|DELETE /control/log  what DM asked: service, method, path, status; Ting's sends with key, type, event, message and for
import { createHash, createHmac, createPrivateKey, createPublicKey, randomUUID, sign } from 'node:crypto';
import http from 'node:http';
import { fileURLToPath } from 'node:url';
import { acceptWebSocket } from '../../scripts/chat-stack/lib/ws.mjs';

const HOST = process.env.STANDIN_HOST || '127.0.0.1';
// The issuer DM learns from the discovery document. Plain http is fine for *.localhost.
const ORIGIN = process.env.NEIGHBOURS_ORIGIN || 'http://localhost:9001';
const APP = { id: process.env.DM_APP_ID || 'dm', secret: process.env.DM_APP_SECRET || 'test-app-secret' };
const WEBHOOK_SECRET = process.env.DM_ACCOUNTS_WEBHOOK_SECRET || 'whsec_test-webhook-secret';

// ------------------------------------------------------------------------------------------------ keys and tokens

/** An Ed25519 key from a fixed seed: only this stand-in trusts it, and only a DM that is told to asks this stand-in. */
function testKey(seed, kid) {
  const pkcs8 = Buffer.concat([Buffer.from('302e020100300506032b657004220420', 'hex'), Buffer.alloc(32, seed)]);
  const key = createPrivateKey({ key: pkcs8, format: 'der', type: 'pkcs8' });
  const { x } = createPublicKey(key).export({ format: 'jwk' });
  return { kid, key, jwk: { kty: 'OKP', crv: 'Ed25519', alg: 'EdDSA', use: 'sig', kid, x } };
}
const KEY = testKey(7, 'neighbours-1');
const OTHER_KEY = testKey(9, 'neighbours-1');

const part = (value) => Buffer.from(JSON.stringify(value)).toString('base64url');
function jwt(claims, { kid, key } = KEY) {
  const signed = `${part({ alg: 'EdDSA', typ: 'JWT', kid })}.${part(claims)}`;
  return `${signed}.${sign(null, Buffer.from(signed), key).toString('base64url')}`;
}
const seconds = () => Math.floor(Date.now() / 1000);

const accounts = new Map();
function addAccount({ uuid, kind, id, display_name, pfp_url, custodian }) {
  const account = { uuid, kind, id, display_name: display_name ?? id.replace(/^(c|si):/, ''), pfp_url: pfp_url ?? '', custodian: custodian ?? null };
  accounts.set(uuid, account);
  return account;
}
addAccount({ uuid: 'aDa', kind: 'carbon', id: 'c:ada', display_name: 'Ada' });
addAccount({ uuid: 'bO1', kind: 'carbon', id: 'c:ben', display_name: 'Ben' });
addAccount({ uuid: 'cY1', kind: 'carbon', id: 'c:cyd', display_name: 'Cyd' });
addAccount({ uuid: 'Lb1', kind: 'silicon', id: 'si:lab', display_name: 'Lab', custodian: 'aDa' });
const find = (name) => accounts.get(name) ?? [...accounts.values()].find((account) => account.id === name);

function accessToken(account, changes = {}, key = KEY) {
  const now = seconds();
  const claims = {
    iss: ORIGIN, sub: account.uuid, aud: APP.id, iat: now - 1, nbf: now - 1, exp: now + 1800, jti: randomUUID(),
    kind: account.kind, id: account.id, mid: `${APP.id}:${account.uuid}`, fid: `family-${randomUUID()}`, scope: 'profile email', ...changes,
  };
  for (const [name, value] of Object.entries(claims)) if (value === null) delete claims[name];
  return jwt(claims, key);
}
const claimsOf = (token) => {
  try {
    return JSON.parse(Buffer.from(token.split('.')[1], 'base64url').toString());
  } catch {
    return {};
  }
};
const ended = new Set();

// ------------------------------------------------------------------------------------------------ proofs

const proofs = new Map(); // proof token -> proof
const refreshes = new Map(); // refresh token -> proof (each works once)
function issueProof({ kind, issuing_app, receiving_app, scopes = [], user = null, lasts = 1800 }) {
  const at = (ahead) => new Date(Date.now() + ahead * 1000).toISOString();
  const proof = {
    proof_id: `prf_${randomUUID()}`, kind, proof_token: `sap_${randomUUID()}`, proof_refresh_token: `sapr_${randomUUID()}`,
    issuing_app, receiving_app, scopes, user, expires_at: at(lasts), refresh_expires_at: at(30 * 86400), ended: false,
  };
  proofs.set(proof.proof_token, proof);
  refreshes.set(proof.proof_refresh_token, proof);
  const { user: _user, ended: _ended, ...shown } = proof;
  return shown;
}
function verifyProof(token, receiving_app) {
  const proof = proofs.get(token);
  if (!proof || proof.ended || proof.receiving_app !== receiving_app || Date.parse(proof.expires_at) <= Date.now()) return { valid: false, expires_at: null };
  const app = (id) => ({ app_id: id, name: id });
  const user = proof.user && { uuid: proof.user.uuid, id: proof.user.id, kind: proof.user.kind, membership_id: `${proof.issuing_app}:${proof.user.uuid}` };
  return {
    valid: true, proof_id: proof.proof_id, kind: proof.kind, expires_at: proof.expires_at, scopes: proof.scopes,
    issuing_app: app(proof.issuing_app), receiving_app: app(proof.receiving_app), user,
  };
}

// ------------------------------------------------------------------------------------------------ plumbing

const log = [];
const refusals = [];
class Answer extends Error {
  constructor(status, body) {
    super(String(status));
    Object.assign(this, { status, body });
  }
}
const refuse = (status, code, message = code) => new Answer(status, { error: { code, message, hint: 'A stand-in answered.' } });

async function read(request) {
  const chunks = [];
  for await (const chunk of request) chunks.push(chunk);
  const raw = Buffer.concat(chunks);
  const type = request.headers['content-type'] || '';
  if (!raw.length) return {};
  if (type.includes('json')) return JSON.parse(raw.toString());
  if (type.includes('urlencoded')) return Object.fromEntries(new URLSearchParams(raw.toString()));
  return { raw };
}

async function planned(service, path) {
  const plan = refusals.find((one) => one.service === service && one.count > 0 && (!one.path || path.startsWith(one.path)));
  if (!plan) return null;
  plan.count -= 1;
  if (plan.delay_ms) await new Promise((done) => setTimeout(done, plan.delay_ms));
  return plan.status || plan.code ? plan : null;
}

function serve(service, port, answer) {
  const server = http.createServer(async (request, response) => {
    const url = new URL(request.url, 'http://stand-in');
    let status = 200;
    let body;
    try {
      const plan = url.pathname.startsWith('/control/') ? null : await planned(service, url.pathname);
      if (plan) throw refuse(plan.status ?? 503, plan.code ?? 'planned_refusal');
      body = await answer(request, url, await read(request));
      if (body === undefined) throw refuse(404, 'not_found', `The ${service} stand-in has no ${request.method} ${url.pathname}.`);
      if (body instanceof Answer) ({ status, body } = body);
    } catch (error) {
      ({ status, body } = error instanceof Answer ? error : refuse(500, 'stand_in_failed', String(error)));
    }
    if (!url.pathname.startsWith('/control/') && url.pathname !== '/_health') log.push({ service, method: request.method, path: url.pathname, status });
    const bytes = Buffer.isBuffer(body) ? body : Buffer.from(JSON.stringify(body));
    response.writeHead(status, { 'content-type': Buffer.isBuffer(body) ? 'image/png' : 'application/json', 'content-length': bytes.length });
    response.end(bytes);
  });
  server.keepAliveTimeout = 60_000;
  server.listen(port, HOST, () => process.stdout.write(`${service} stand-in on ${HOST}:${port}\n`));
  return server;
}

// ------------------------------------------------------------------------------------------------ Silicon Accounts

const summary = (account) => {
  const custodian = account.custodian && find(account.custodian);
  return { uuid: account.uuid, kind: account.kind, id: account.id, status: 'active', custodian: custodian ? { uuid: custodian.uuid, id: custodian.id } : null };
};
const lookup = (account) => {
  if (!account) throw refuse(404, 'account_not_found', 'No account has this id.');
  return account;
};
function asApp(request) {
  const [scheme, value = ''] = (request.headers.authorization || '').split(' ');
  if (scheme !== 'Basic' || Buffer.from(value, 'base64').toString() !== `${APP.id}:${APP.secret}`) throw refuse(401, 'invalid_client', 'Unknown app credentials.');
}

function control(request, path, body) {
  const called = `${request.method} ${path.slice('/control/'.length)}`;
  switch (called) {
    case 'GET accounts':
      return { accounts: [...accounts.values()].map((account) => ({ ...account, token: accessToken(account) })) };
    case 'POST accounts':
      return addAccount(body);
    case 'POST token':
      return { token: accessToken(lookup(find(body.id)), body.claims, body.key === 'other' ? OTHER_KEY : KEY) };
    case 'POST sign-out':
      ended.add(body.token);
      return { ended: true };
    case 'POST proof':
      if (!body.for) return issueProof({ kind: 'app_verification', issuing_app: body.issuing_app, receiving_app: APP.id, scopes: body.scopes, lasts: body.seconds });
      return issueProof({ kind: 'user_verification', issuing_app: body.issuing_app, receiving_app: APP.id, scopes: body.scopes, user: lookup(find(body.for)), lasts: body.seconds });
    case 'POST end-proof':
      lookup(proofs.get(body.proof)).ended = true;
      return { ended: true };
    case 'POST webhook': {
      const event_id = body.event_id ?? randomUUID();
      const sent = JSON.stringify({ app_id: APP.id, data: body.data ?? {}, event_id, occurred_at: body.occurred_at ?? new Date().toISOString(), silicon: null, type: body.type });
      const timestamp = String(seconds() - (body.age_seconds ?? 0));
      const signature = `v1=${createHmac('sha256', WEBHOOK_SECRET).update(`${timestamp}.${sent}`).digest('hex')}`;
      return {
        body: sent,
        headers: {
          'content-type': 'application/json', 'x-accounts-event-id': event_id, 'x-accounts-event-type': body.type,
          'x-accounts-timestamp': timestamp, 'x-accounts-signature': signature,
        },
      };
    }
    case 'POST refuse':
      refusals.push({ count: 1, ...body });
      return { planned: true };
    case 'GET log':
      return { log };
    case 'DELETE log':
      log.length = 0;
      refusals.length = 0;
      return { forgotten: true };
    default:
      return undefined;
  }
}

serve('accounts', 9001, (request, url, body) => {
  const path = url.pathname;
  if (path === '/_health') return { ok: true };
  if (path.startsWith('/control/')) return control(request, path, body);
  if (path === '/.well-known/jwks.json') return { keys: [KEY.jwk] };
  if (path === '/.well-known/openid-configuration') {
    return { issuer: ORIGIN, authorization_endpoint: `${ORIGIN}/authorize`, token_endpoint: `${ORIGIN}/v1/oauth/token`, jwks_uri: `${ORIGIN}/.well-known/jwks.json` };
  }
  if (path === '/v1/userinfo') {
    const account = lookup(accounts.get(claimsOf((request.headers.authorization || '').slice('Bearer '.length)).sub));
    return { sub: account.uuid, ...summary(account), display_name: account.display_name, email: `${account.id.replace(/^.*:/, '')}@example.test`, email_verified: true };
  }
  asApp(request);
  if (path === '/v1/oauth/introspect') {
    const claims = claimsOf(body.token || '');
    const active = accounts.has(claims.sub) && !ended.has(body.token) && claims.exp > seconds();
    return active ? { active, sub: claims.sub, exp: claims.exp, token_type: 'access_token', client_id: APP.id } : { active: false };
  }
  if (path.startsWith('/v1/accounts/by-id/')) return summary(lookup(find(decodeURIComponent(path.slice('/v1/accounts/by-id/'.length)))));
  if (path.startsWith('/v1/accounts/')) return summary(lookup(accounts.get(path.slice('/v1/accounts/'.length))));
  if (path.startsWith(`/v1/apps/${APP.id}/users/`)) {
    const { uuid, kind, id, display_name, pfp_url } = lookup(accounts.get(path.split('/').pop()));
    return { user: { membership_id: `${APP.id}:${uuid}`, uuid, kind, id, display_name, pfp_url, status: 'active', source: 'signin', granted_scopes: ['profile'] } };
  }
  switch (path) {
    case '/v1/proofs/user-verification': {
      const claims = claimsOf(body.subject_token);
      if (ended.has(body.subject_token)) throw refuse(400, 'invalid_subject_token');
      return new Answer(201, issueProof({ kind: 'user_verification', issuing_app: APP.id, receiving_app: body.receiving_app, scopes: body.scopes, user: lookup(accounts.get(claims.sub)) }));
    }
    case '/v1/proofs/app-verification':
      return new Answer(201, issueProof({ kind: 'app_verification', issuing_app: APP.id, receiving_app: body.receiving_app, scopes: body.scopes }));
    case '/v1/proofs/refresh': {
      const proof = refreshes.get(body.proof_refresh_token);
      if (!proof) throw refuse(400, 'invalid_proof_refresh_token');
      refreshes.delete(body.proof_refresh_token);
      proof.ended = true;
      return issueProof({ ...proof, lasts: undefined });
    }
    case '/v1/proofs/verify':
      return verifyProof(body.proof_token, APP.id);
    case '/v1/proofs/revoke': {
      for (const proof of proofs.values()) if (proof.proof_id === body.proof_id) proof.ended = true;
      return { revoked: true };
    }
    default:
      return undefined;
  }
});

// ------------------------------------------------------------------------------------------------ Ting

const acceptable = (proof, kind, scope) => proof.valid && proof.kind === kind && proof.issuing_app.app_id === APP.id && proof.scopes.includes(scope);
const accepted = new Map(); // key -> acceptance: Ting stores a key once and answers a repeat the same way

function tingSend(frame) {
  const answer = (value) => ({ request_id: frame.request_id, ...value });
  const body = JSON.parse(frame.body || '{}');
  const entry = { service: 'ting', op: 'send', key: body.key, type: body.type, event: body.data?.event, message: body.data?.message_id, for: body.for?.uuid ?? body.for };
  if (!acceptable(verifyProof(frame.proof_token, 'ting'), 'app_verification', 'tings.send')) {
    log.push({ ...entry, status: 'invalid_proof' });
    return answer({ op: 'error', error: { code: 'invalid_proof' } });
  }
  const repeated = accepted.has(body.key);
  if (!repeated) accepted.set(body.key, { id: `tng_${randomUUID()}`, created_at: new Date().toISOString().replace(/\.\d+Z$/, 'Z') });
  log.push({ ...entry, status: repeated ? 'repeated' : 'accepted' });
  return answer({ op: 'accepted', status: 'accepted', key: body.key, silent: false, ...accepted.get(body.key) });
}

serve('ting', 9002, (request, url, body) => {
  if (url.pathname !== '/v1/subscriptions') return undefined;
  const proof = verifyProof((request.headers.authorization || '').replace(/^(Bearer|Proof) /, ''), 'ting');
  if (!acceptable(proof, 'user_verification', 'subscriptions.register') || proof.user.uuid !== body.for || body.app_id !== APP.id) throw refuse(401, 'invalid_proof');
  return new Answer(201, { id: `sub_${createHash('sha256').update(body.for).digest('hex').slice(0, 12)}` });
}).on('upgrade', (request, socket, head) => {
  const connection = acceptWebSocket(request, socket, head);
  if (!connection) return;
  connection.sendText(JSON.stringify({ op: 'ready', protocol: 'v1', receiver_id: `stand-in-${randomUUID()}` }));
  connection.on('text', async (message) => {
    const frame = JSON.parse(message);
    const plan = await planned('ting', 'send');
    connection.sendText(JSON.stringify(plan ? { op: 'error', request_id: frame.request_id, error: { code: plan.code } } : tingSend(frame)));
  });
});

// ------------------------------------------------------------------------------------------------ Silicon Contacts

const books = new Map(); // owner uuid -> peer uuid -> contact
const photos = new Map();
serve('contacts', 9003, (request, url, body) => {
  const { method } = request;
  const [, , area, peer] = url.pathname.split('/').map(decodeURIComponent);
  const proof = verifyProof((request.headers.authorization || '').replace(/^Proof /, ''), 'silicon-contacts');
  if (url.pathname === '/v1/integrations/dm/contact-check') {
    if (!acceptable(proof, 'app_verification', 'dm.contact.check')) throw refuse(401, 'invalid_proof');
    return { saved: books.get(body.recipient)?.has(body.sender) ?? false };
  }
  if (!acceptable(proof, 'user_verification', method === 'GET' ? 'contacts.read' : 'contacts.write')) throw refuse(401, 'invalid_proof');
  if (!books.has(proof.user.uuid)) books.set(proof.user.uuid, new Map());
  const book = books.get(proof.user.uuid);
  const publicAccount = (account) => ({ uuid: account.uuid, id: account.id, kind: account.kind, display_name: account.display_name, status: 'active' });
  const save = (account, { name, trust, blocked, photo_id }) => {
    const contact = { uuid: account.uuid, account: publicAccount(account), name: name ?? account.display_name, trust: trust ?? 50, blocked: blocked ?? false, photo_id: photo_id ?? null };
    book.set(account.uuid, contact);
    return contact;
  };
  const found = () => {
    const contact = book.get(find(peer)?.uuid);
    if (!contact) throw refuse(404, 'contact_not_found', 'This account is not a contact.');
    return contact;
  };
  switch (`${method} ${area}${peer ? '/…' : ''}`) {
    case 'GET contacts': {
      const q = (url.searchParams.get('q') || '').toLowerCase();
      const all = [...book.values()].filter((contact) => `${contact.name} ${contact.account.id}`.toLowerCase().includes(q));
      const offset = Number(url.searchParams.get('offset') || 0);
      return { items: all.slice(offset, offset + Number(url.searchParams.get('limit') || 50)), total: all.length };
    }
    case 'POST contacts':
      return new Answer(201, save(lookup(find(body.account ?? body.id ?? body.uuid)), body));
    case 'GET contacts/…':
      return found();
    case 'PUT contacts/…':
      return save(lookup(find(peer)), { ...found(), ...body });
    case 'DELETE contacts/…':
      book.delete(found().uuid);
      return { deleted: true };
    case 'GET lookup':
      return publicAccount(lookup(find(url.searchParams.get('q'))));
    case 'POST photos': {
      const id = randomUUID();
      photos.set(id, body.raw ?? Buffer.alloc(0));
      return new Answer(201, { id });
    }
    case 'GET photos/…':
      return lookup(photos.get(peer));
    default:
      return undefined;
  }
});

// ------------------------------------------------------------------------------------------------ Postmark

serve('postmark', 9004, (request, url, body) => {
  if (url.pathname !== '/email') return undefined;
  log.push({ service: 'postmark', op: 'mail', key: body.Metadata?.report_id ?? body.Metadata?.invitation_id, status: 'accepted' });
  return { ErrorCode: 0, Message: 'OK', MessageID: randomUUID() };
});

// ------------------------------------------------------------------------------------------------ Deepgram and Giphy

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  process.env.DEEPGRAM_STANDIN_LOG ||= '/dev/null';
  process.env.GIPHY_STANDIN_LOG ||= '/dev/null';
  await import('../../scripts/chat-stack/deepgram-standin.mjs');
  await import('../../scripts/chat-stack/giphy-standin.mjs');
}
