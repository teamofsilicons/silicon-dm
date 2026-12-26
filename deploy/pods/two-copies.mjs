// The checks of two-copies.sh, run inside its Docker network. One argument, the part to run:
//
//   together   two copies and a worker: what one saves the other knows, live events cross, work is done once
//   load       requests on both copies, as a load balancer sends them, until SIGTERM; then says whether one failed
//   again      after everything was started again with nothing kept: all of it is still there
import { randomUUID } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import http from 'node:http';

const ONE = 'http://one:8080';
const TWO = 'http://two:8080';
const STATE = '/state/state.json';
const NEIGHBOURS = 'http://neighbours';
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
let failures = 0;
function check(name, ok, detail = '') {
  if (!ok) failures += 1;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail === '' ? '' : ` (${detail})`}`);
}

async function call(base, method, path, { token, type, data, headers = {}, raw } = {}) {
  const response = await fetch(base + path, {
    method,
    headers: {
      ...(token && { authorization: token.startsWith('sap_') ? `Proof ${token}` : `Bearer ${token}` }),
      ...(type && { 'content-type': 'application/json' }),
      ...(method !== 'GET' && { 'idempotency-key': randomUUID() }),
      ...headers,
    },
    body: raw ?? (type && JSON.stringify({ type, data })),
  });
  const bytes = Buffer.from(await response.arrayBuffer());
  let json = null;
  try {
    json = JSON.parse(bytes.toString());
  } catch {
    json = null;
  }
  return { status: response.status, headers: response.headers, bytes, data: json?.data ?? json };
}
const control = async (method, path, data) =>
  (await fetch(`${NEIGHBOURS}:9001/control/${path}`, { method, headers: { 'content-type': 'application/json' }, body: data && JSON.stringify(data) })).json();
const send = (base, token, recipient_id, message, more = {}) =>
  call(base, 'POST', '/api/v1/messages', { token, type: 'message.create', data: { recipient_id, message, ...more } });
const at = (conversation, rest = '') => `/api/v1/conversations/${encodeURIComponent(conversation)}${rest}`;

/** Reads a feed to its end; answers the cursor and the events passed on the way. */
async function catchUp(base, token, cursor) {
  const events = [];
  for (;;) {
    const page = await call(base, 'GET', `/api/v1/sync?include=conversations${cursor ? `&cursor=${encodeURIComponent(cursor)}` : ''}`, { token });
    if (page.status !== 200) throw new Error(`sync answered ${page.status} ${page.bytes}`);
    events.push(...page.data.events);
    cursor = page.data.cursor;
    if (!page.data.has_more) return { cursor, events };
  }
}

/** `token` waits for news at `listen` while `act` runs elsewhere; answers how long the news took after it was saved. */
async function arrives(name, listen, token, act, wanted) {
  let { cursor } = await catchUp(listen, token);
  const waiting = (async () => {
    const until = Date.now() + 10_000;
    while (Date.now() < until) {
      const page = await call(listen, 'GET', `/api/v1/sync?include=conversations&wait=9&cursor=${encodeURIComponent(cursor)}`, { token });
      cursor = page.data.cursor;
      if (page.data.events?.some(wanted)) return Date.now();
    }
    return null;
  })();
  await sleep(300);
  const answer = await act();
  const saved = Date.now();
  const heard = await waiting;
  // Every copy also looks by itself once a second; under that, it was the other copy that woke it.
  check(`live, ${name}`, answer.status < 300 && heard !== null && heard - saved < 700, heard === null ? `never came; the action answered ${answer.status} ${answer.bytes}` : `${Math.max(0, heard - saved)} ms after it was saved`);
  return answer.data;
}

async function together() {
  const people = Object.fromEntries((await control('GET', 'accounts')).accounts.map((account) => [account.id, account]));
  const [ada, bo, lab] = ['c:ada', 'c:ben', 'si:lab'].map((id) => people[id].token);

  // ---- 1: what copy one saves, copy two reads at once; the same for a sign-in
  for (const [name, base] of [['one', ONE], ['two', TWO], ['the worker', 'http://worker:8080']]) {
    const [alive, ready] = [await call(base, 'GET', '/healthz'), await call(base, 'GET', '/readyz')];
    check(`${name} is alive and ready`, alive.status === 200 && ready.status === 200, `${alive.status} ${ready.status}`);
  }
  const old = [await call(ONE, 'GET', '/live'), await call(ONE, 'GET', '/ready')];
  check('/live and /ready answer 204 as before', old.every((answer) => answer.status === 204));
  const nobody = await call(ONE, 'GET', '/api/v1/me');
  check('without a sign-in: 401', nobody.status === 401);

  const key = randomUUID();
  const hello = await send(ONE, ada, 'c:ben', 'Hello from copy one', {});
  const id = hello.data?.['message-id'];
  check('one saves a message', hello.status === 202 && Boolean(id), `${hello.status} ${hello.status === 202 ? id : hello.bytes}`);
  const talk = 'c:ada::c:ben';
  const read = await call(TWO, 'GET', at(talk, `/messages/${id}`), { token: bo });
  check('two reads it at once', read.data?.message === 'Hello from copy one', read.status);
  const twice = [];
  for (const base of [ONE, TWO]) twice.push(await call(base, 'POST', '/api/v1/messages', { token: ada, type: 'message.create', data: { recipient_id: 'c:ben', message: 'Once' }, headers: { 'idempotency-key': key } }));
  check('the same change sent to both copies happens once', twice[0].status < 300 && twice[0].data?.['message-id'] === twice[1].data?.['message-id'], twice.map((answer) => answer.status).join(' '));

  // ---- 2: news for a client waiting on one copy, made on the other
  const from = (conversation, type) => (event) => event.conversation_id === conversation && (!type || event.type === type);
  const second = await arrives('a message: two → one', ONE, bo, () => send(TWO, ada, 'c:ben', 'Live'), from(talk, 'message'));
  const message = second['message-id'];
  await arrives('a message: one → two', TWO, bo, () => send(ONE, ada, 'c:ben', 'Live too'), from(talk, 'message'));
  await arrives('an edit', ONE, bo, () => call(TWO, 'PATCH', at(talk, `/messages/${message}`), { token: ada, type: 'message.updated', data: { message: 'Live, edited' } }), from(talk, 'message'));
  await arrives('a reaction', ONE, ada, () => call(TWO, 'PUT', at(talk, `/messages/${message}/reactions`), { token: bo, type: 'reaction.add', data: { emoji: '👍' } }), from(talk));
  await arrives('a pin', ONE, bo, () => call(TWO, 'PUT', at(talk, `/messages/${message}/pin`), { token: ada }), from(talk));
  await arrives('a receipt', ONE, ada, () => call(TWO, 'POST', at(talk, `/receipts`), { token: bo, type: 'receipts.read', data: { up_to: message } }), from(talk, 'message_status'));
  await arrives('what was read, on another device', TWO, bo, async () => {
    const fresh = await send(ONE, ada, 'c:ben', 'Read me');
    return call(ONE, 'POST', at(talk, '/receipts'), { token: bo, type: 'receipts.read', data: { up_to: fresh.data['message-id'] } });
  }, (event) => event.change === 'read');
  await arrives('a deletion', ONE, bo, () => call(TWO, 'DELETE', at(talk, `/messages/${message}`), { token: ada }), from(talk, 'message'));
  const group = await arrives('an invitation to a new group', TWO, bo, () => call(ONE, 'POST', '/api/v1/groups', { token: ada, type: 'create_group', data: { name: 'Two copies', member_ids: ['c:ben'] } }), (event) => event.change === 'invited');
  const groupId = group.group.id;
  await arrives('an accepted invitation', ONE, ada, () => call(TWO, 'POST', at(groupId, '/accept').replace('/conversations/', '/groups/'), { token: bo }), (event) => event.change === 'members_changed');
  const device = `test-${randomUUID().slice(0, 8)}`;
  const present = await call(ONE, 'PUT', `/api/v1/presence/devices/${device}`, { token: ada, type: 'renew_presence', data: {} });
  const seen = await call(TWO, 'GET', '/api/v1/presence/c:ada', { token: bo });
  check('who is here: one hears it, two says it', present.status < 300 && seen.status === 200 && /online|active/.test(JSON.stringify(seen.data)), `${present.status} ${present.status < 300 ? '' : present.bytes} ${JSON.stringify(seen.data)}`);

  // ---- 1, sign-ins: an ended one ends on both copies
  const { token: machine } = await control('POST', 'token', { id: 'c:ben' });
  check('a sign-in works on both copies', (await call(ONE, 'GET', '/api/v1/me', { token: machine })).status === 200 && (await call(TWO, 'GET', '/api/v1/me', { token: machine })).status === 200);
  const { proof_token } = await control('POST', 'proof', { for: 'c:ben', issuing_app: 'interface', scopes: ['dm.messages.read', 'dm.conversations.read', 'dm.messages.write'] });
  const byProof = [];
  for (const base of [ONE, TWO]) byProof.push((await call(base, 'GET', at(talk, '/messages'), { token: proof_token })).status);
  check('a proof works on both copies', byProof.every((status) => status === 200), byProof.join(' '));
  await control('POST', 'end-proof', { proof: proof_token });
  const refused = await call(ONE, 'POST', '/api/v1/messages', { token: proof_token, type: 'message.create', data: { recipient_id: 'c:ada', message: 'Never' } });
  const elsewhere = await call(TWO, 'GET', at(talk, '/messages'), { token: proof_token });
  check('one sees that a proof has ended, and two refuses it at once', refused.status === 401 && elsewhere.status === 401, `${refused.status} ${elsewhere.status}`);
  const out = await control('POST', 'webhook', { type: 'membership.signed_out', data: { uuid: people['c:cyd'].uuid, membership_id: `dm:${people['c:cyd'].uuid}`, reason: 'user_revoked' }, occurred_at: new Date(Date.now() + 1000).toISOString() });
  const cy = people['c:cyd'].token;
  const before = await call(ONE, 'GET', '/api/v1/me', { token: cy });
  const taken = await fetch(`${TWO}/webhook/`, { method: 'POST', headers: out.headers, body: out.body });
  const after = await call(ONE, 'GET', '/api/v1/me', { token: cy });
  check('two hears of a sign-out, and one refuses the sign-in at once', before.status === 200 && taken.ok && after.status === 401, `${before.status}, webhook ${taken.status}, ${after.status}`);

  // ---- 3: work that must happen once, with two copies and a worker looking for it
  await control('DELETE', 'log');
  await fetch(`${NEIGHBOURS}:4540/_requests`, { method: 'DELETE' });
  const burst = await Promise.all(Array.from({ length: 40 }, (_, n) => send(n % 2 ? ONE : TWO, n % 2 ? ada : bo, n % 2 ? 'c:ben' : 'c:ada', `Burst ${n}`)));
  check('40 messages at once, half on each copy', burst.every((answer) => answer.status === 202), [...new Set(burst.map((answer) => answer.status))].join(' '));
  // Until all have gone out and nothing more came for three seconds, which is when a second one would.
  let sends = [];
  const until = Date.now() + 40_000;
  for (let quiet = 0; quiet < 6 && Date.now() < until;) {
    await sleep(500);
    const now = (await control('GET', 'log')).log.filter((entry) => entry.op === 'send');
    quiet = now.length === sends.length && now.length >= 40 ? quiet + 1 : 0;
    sends = now;
  }
  const keys = new Set(sends.map((entry) => entry.key));
  check('every reference went to Ting exactly once', sends.length >= 40 && keys.size === sends.length && sends.every((entry) => entry.status === 'accepted'), `${sends.length} sends, ${keys.size} different`);

  const agents = async () => (await (await fetch(`${NEIGHBOURS}:4540/_requests`)).json()).items.filter((request) => /agent/.test(request.path)).length;
  const spoken = await send(ONE, lab, 'c:ada', undefined, { message: undefined, speech: { script: `[excited] Two copies, one voice. ${randomUUID().slice(0, 4)}` } });
  const speech = at('c:ada::si:lab', `/messages/${spoken.data?.['message-id']}/speech`);
  const heard = await Promise.all([ONE, TWO, ONE, TWO].map((base) => call(base, 'GET', speech, { token: ada })));
  check('a spoken message asked for on both copies at once is rendered once', heard.every((answer) => answer.status === 200 && answer.bytes.equals(heard[0].bytes)) && (await agents()) === 1, `${heard.map((answer) => answer.status).join(' ')}, ${await agents()} renders`);
  const script = { token: ada, type: 'speech.render', data: { script: `Say this once. ${randomUUID().slice(0, 4)}` } };
  const said = await Promise.all([ONE, TWO, ONE, TWO].map((base) => call(base, 'POST', '/api/v1/speech', script)));
  check('a script sent to both copies at once is paid for once', said.every((answer) => answer.status === 200 && answer.bytes.equals(said[0].bytes)) && (await agents()) === 2, `${said.map((answer) => answer.status).join(' ')}, ${(await agents()) - 1} renders`);

  writeFileSync(STATE, JSON.stringify({ ada, bo, talk, id, groupId, speech, audio: heard[0].bytes.toString('base64'), cursor: (await catchUp(ONE, bo)).cursor }));
}

// ---------------------------------------------------------------------------------------------------- point 4

/** Sends requests as a load balancer does: only to copies that say they are ready, over kept connections. */
async function load() {
  const { ada, bo, talk } = JSON.parse(readFileSync(STATE));
  const copies = [ONE, TWO].map((base) => ({ base, ready: true, agent: new http.Agent({ keepAlive: true }), ok: 0, last: 0 }));
  let stopping = false;
  process.on('SIGTERM', () => { stopping = true; });
  const failed = [];
  const request = (copy, method, path, token, body) => new Promise((done) => {
    const started = http.request(copy.base + path, {
      method, agent: copy.agent,
      headers: { authorization: `Bearer ${token}`, ...(body && { 'content-type': 'application/json', 'idempotency-key': randomUUID() }) },
    }, (response) => {
      const chunks = [];
      response.on('data', (chunk) => chunks.push(chunk));
      response.on('error', (error) => done({ error: error.code ?? String(error) }));
      response.on('end', () => done({ status: response.statusCode, body: Buffer.concat(chunks).toString() }));
    });
    started.on('error', (error) => done({ error: error.code ?? String(error) }));
    started.end(body && JSON.stringify(body));
  });
  const watch = async (copy) => {
    while (!stopping) {
      const answer = await request({ ...copy, agent: undefined }, 'GET', '/readyz', ada);
      copy.ready = answer.status === 200;
      await sleep(250);
    }
  };
  const longest = { ms: 0 };
  let turn = 0;
  const sent = [];
  const worker = async (kind) => {
    while (!stopping) {
      const ready = copies.filter((copy) => copy.ready);
      const copy = ready[turn++ % ready.length];
      if (!copy) { failed.push('no copy was ready'); await sleep(250); continue; }
      const began = Date.now();
      const answer = kind === 'send'
        ? await request(copy, 'POST', '/api/v1/messages', ada, { type: 'message.create', data: { recipient_id: 'c:ben', message: `Load ${turn}` } })
        : kind === 'speak'
          ? await request(copy, 'POST', '/api/v1/speech', ada, { type: 'speech.render', data: { script: `A long one. ${'word '.repeat(60)}${randomUUID()}` } })
          : await request(copy, 'GET', kind === 'wait' ? '/api/v1/sync?wait=20' : at(talk, '/messages'), bo);
      if (answer.error || answer.status >= 500 || (answer.status >= 400 && kind !== 'speak')) failed.push(`${kind} at ${copy.base}: ${answer.error ?? `${answer.status} ${answer.body.slice(0, 200)}`}`);
      else { copy.ok += 1; copy.last = Date.now(); if (kind === 'send') sent.push(JSON.parse(answer.body).data['message-id']); }
      if (kind === 'speak') await sleep(2500);
      longest.ms = Math.max(longest.ms, Date.now() - began);
      if (kind === 'send') await sleep(60); // Under the sending limit of one account.
    }
  };
  await Promise.all([...copies.map(watch), ...['read', 'read', 'read', 'send', 'send', 'wait', 'wait', 'speak'].map(worker)]);
  const total = copies.reduce((sum, copy) => sum + copy.ok, 0);
  check('no request failed while the copies were replaced one after the other', failed.length === 0 && total > 200, `${total} answered: ${copies.map((copy) => copy.ok).join(' and ')}; ${failed.length} failed; the longest took ${longest.ms} ms`);
  for (const line of failed.slice(0, 10)) console.log(`     ${line}`);
  const found = [];
  for (let cursor = ''; cursor !== null;) {
    const page = await call(TWO, 'GET', at(talk, `/messages?limit=100${cursor && `&cursor=${encodeURIComponent(cursor)}`}`), { token: bo });
    found.push(...page.data.items.map((item) => item['message-id']));
    cursor = page.data.next_cursor;
  }
  check('every message that was answered is there, once', sent.every((one) => found.filter((other) => other === one).length === 1), `${sent.length} sent`);
}

// ---------------------------------------------------------------------------------------------------- point 5

async function again() {
  const { ada, bo, talk, id, groupId, speech, audio, cursor } = JSON.parse(readFileSync(STATE));
  await fetch(`${NEIGHBOURS}:4540/_requests`, { method: 'DELETE' });
  const answers = await Promise.all([ONE, TWO].flatMap((base) => [
    call(base, 'GET', '/api/v1/me', { token: ada }), call(base, 'GET', at(talk, `/messages/${id}`), { token: bo }),
    call(base, 'GET', at(groupId), { token: bo }), call(base, 'GET', speech, { token: ada }),
  ]));
  check('after a start with nothing kept: the sign-in, a message, a group and its audio are there', answers.every((answer) => answer.status === 200), answers.map((answer) => answer.status).join(' '));
  const requests = (await (await fetch(`${NEIGHBOURS}:4540/_requests`)).json()).items;
  check('the audio is the same and was not rendered again', answers[3].bytes.toString('base64') === audio && answers[7].bytes.toString('base64') === audio && requests.length === 0, `${requests.length} requests to Deepgram`);
  const feed = await catchUp(TWO, bo, cursor);
  check('a client goes on from the place it had saved', feed.events.length > 0, `${feed.events.length} events since`);
}

await { together, load, again }[process.argv[2]]();
process.exit(failures ? 1 : 0);
