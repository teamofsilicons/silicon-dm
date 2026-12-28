// The client of restart.sh: works without a pause while DM is stopped and started again, asks again with the same
// Idempotency-Key whenever no answer came, as DM's own clients do, and then compares what DM has with what it answered.
import { randomUUID } from 'node:crypto';

const DM = 'http://one:8080';
const NEIGHBOURS = 'http://neighbours:9001/control/';
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const asked_of_deepgram = async () => (await fetch('http://neighbours:4540/_requests')).json();
let failures = 0;
function check(name, ok, detail = '') {
  if (!ok) failures += 1;
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${name}${detail === '' ? '' : ` (${detail})`}`);
}
const control = async (method, path, data) =>
  (await fetch(NEIGHBOURS + path, { method, headers: { 'content-type': 'application/json' }, body: data && JSON.stringify(data) })).json();

const killed = process.argv[2] === 'KILL';
let stopping = false; // no new work
let gone = null; // when DM was killed
let asked_again = 0;
process.on('SIGUSR2', () => { gone = Date.now(); });
process.on('SIGTERM', () => { stopping = true; });

/** One change or question, asked until DM answers, always with the same key and body. */
async function ask(token, method, path, body, key = randomUUID()) {
  for (let tries = 0; ; tries += 1) {
    try {
      const response = await fetch(DM + path, {
        method, signal: AbortSignal.timeout(20_000),
        headers: { authorization: `Bearer ${token}`, ...(body && { 'content-type': 'application/json' }), ...(method !== 'GET' && { 'idempotency-key': key }) },
        body: body && JSON.stringify(body),
      });
      const answer = await response.json();
      if (response.status < 500) return { status: response.status, data: answer.data, key, body };
    } catch {
      // No answer: DM may have done it or not, and only the same key makes asking again safe.
    }
    if (method !== 'GET') asked_again += 1;
    if (tries > 300) throw new Error(`${method} ${path} got no answer for a minute`);
    await sleep(200);
  }
}
const at = (conversation, rest) => `/api/v1/conversations/${encodeURIComponent(conversation)}${rest}`;

const { accounts } = await control('GET', 'accounts');
const token = Object.fromEntries(accounts.map((account) => [account.id, account.token]));
const uuid = Object.fromEntries(accounts.map((account) => [account.id, account.uuid]));
await control('DELETE', 'log');
const rendered = (await asked_of_deepgram()).items.filter((request) => /agent/.test(request.path)).length;
// Ting takes a moment for each reference and accepts it at the end, whether or not DM is still there to hear it.
await control('POST', 'refuse', { service: 'ting', path: 'send', delay_ms: 60, count: 1e9 });

async function feed(who, from) {
  const events = [];
  for (let cursor = from; ;) {
    const { status, data } = await ask(token[who], 'GET', `/api/v1/sync${cursor ? `?cursor=${encodeURIComponent(cursor)}` : ''}`);
    if (status !== 200) throw new Error(`sync answered ${status}`);
    events.push(...data.events);
    cursor = data.cursor;
    if (!data.has_more) return { cursor, events };
  }
}
const places = {};
for (const who of ['c:ada', 'c:ben', 'si:lab']) places[who] = (await feed(who)).cursor;

const sent = []; // what DM answered: {id, key, body, from, conversation, text, read, spoken}
const wrong = [];
const expect = (what, answer, status) => { if (answer.status !== status) wrong.push(`${what}: ${answer.status} ${JSON.stringify(answer.data)}`); return answer.status === status; };
async function write(from, to) {
  while (!stopping) {
    const text = `${from} ${sent.length} ${randomUUID()}`;
    const answer = await ask(token[from], 'POST', '/api/v1/messages', { type: 'message.create', data: { recipient_id: to, message: text } });
    if (expect('send', answer, 202)) {
      const message = { id: answer.data['message-id'], key: answer.key, body: answer.body, from, conversation: answer.data.conversation_id, text };
      sent.push(message);
      if (sent.length % 3 === 0) {
        const edited = `${text}, edited`;
        if (expect('edit', await ask(token[from], 'PATCH', at(message.conversation, `/messages/${message.id}`), { type: 'message.updated', data: { message: edited } }), 200)) message.text = edited;
      }
      if (sent.length % 2 === 0) {
        message.read = (await ask(token[to], 'POST', at(message.conversation, `/messages/${message.id}/receipts`), { type: 'receipt', data: { status: 'read', device_id: 'restart' } })).status;
        if (message.read >= 300) wrong.push(`receipt: ${message.read}`);
      }
    }
    await sleep(50);
  }
}
async function speak(after) {
  await sleep(after);
  while (!stopping) {
    const script = `Said before the end. ${randomUUID().slice(0, 8)}`;
    const answer = await ask(token['si:lab'], 'POST', '/api/v1/messages', { type: 'message.create', data: { recipient_id: 'c:ada', speech: { script } } });
    if (expect('speak', answer, 202)) sent.push({ id: answer.data['message-id'], key: answer.key, body: answer.body, from: 'si:lab', conversation: answer.data.conversation_id, spoken: script });
    await sleep(3000); // Under the renders one account may cause in a minute.
  }
}
await Promise.all([write('c:ada', 'c:ben'), write('c:ben', 'c:ada'), speak(0), speak(1500)]); // One voice begins before the other ends.
const spoken = sent.filter((message) => message.spoken);
check('DM was gone, and what got no answer was asked again', gone !== null && asked_again > 0, `${sent.length} messages answered, ${spoken.length} of them spoken; ${asked_again} questions repeated`);
check('nothing was refused', wrong.length === 0, wrong.slice(0, 3).join('; '));

const all = {};
for (const conversation of new Set(sent.map((message) => message.conversation))) {
  all[conversation] = [];
  for (let cursor = ''; cursor !== null;) {
    const { data } = await ask(token['c:ada'], 'GET', at(conversation, `/messages?limit=100${cursor && `&cursor=${encodeURIComponent(cursor)}`}`));
    all[conversation].push(...data.items);
    cursor = data.next_cursor;
  }
}
const kept = (message) => all[message.conversation].filter((one) => one['message-id'] === message.id);
const lost = sent.filter((message) => kept(message).length !== 1 || (message.text && kept(message)[0].message !== message.text) || (message.read && !kept(message)[0].read_at));
check('every message DM answered is there, as it was edited and read', lost.length === 0, `${sent.length} looked at, ${sent.filter((message) => message.text?.endsWith('edited')).length} edited, ${sent.filter((message) => message.read).length} read${lost.length ? `; wrong: ${JSON.stringify(lost.slice(0, 2))}` : ''}`);
const twice = sent.filter((message) => all[message.conversation].filter((one) => (message.spoken ? one.speech?.script === message.spoken : one.message === message.text)).length !== 1);
check('no message is there twice', twice.length === 0, twice.length ? JSON.stringify(twice.slice(0, 2)) : '');
const again = [];
for (const message of [...sent.slice(0, 10), ...spoken.slice(0, 2)]) again.push((await ask(token[message.from], 'POST', '/api/v1/messages', message.body, message.key)).data?.['message-id'] === message.id);
check('a message from before, sent again with its key, is still the same one', again.every(Boolean), `${again.length} tried`);

// What was under way is finished by whoever finds it, once the claim of the one that died is over: 30 seconds.
let waiting = spoken;
while (waiting.length && Date.now() - gone < 90_000) {
  const states = await Promise.all(waiting.map(({ id, conversation }) => ask(token['c:ada'], 'GET', at(conversation, `/messages/${id}`))));
  waiting = waiting.filter((_, n) => states[n].data.speech.status !== 'ready');
  if (waiting.length) await sleep(500);
}
const spoke = Math.round((Date.now() - gone) / 1000);
check('every spoken message has its audio, by itself, soon after the claims end', waiting.length === 0 && spoke <= 45, waiting.length ? `${waiting.length} still have none after ${spoke} s` : `the last was seen ready ${spoke} s after the end`);
const { items } = await asked_of_deepgram();
const renders = items.filter((request) => /agent/.test(request.path)).length - rendered;
if (!killed) check('no render was cut off, and none was paid for twice', renders === spoken.length, `${renders} renders for ${spoken.length} spoken messages`);

// The key of a reference is the id of its event in the account's feed, so the two lists must become the same.
let ting = [];
let lists = [];
do {
  await sleep(500);
  ting = (await control('GET', 'log')).log.filter((entry) => entry.op === 'send');
  lists = [];
  for (const who of ['c:ada', 'c:ben', 'si:lab']) {
    const events = new Set((await feed(who, places[who])).events.map((event) => event.event_id));
    const keys = new Set(ting.filter((entry) => [uuid[who], who].includes(entry.for)).map((entry) => entry.key));
    lists.push({ who, events: events.size, missing: [...events].filter((id) => !keys.has(id)).length, extra: [...keys].filter((id) => !events.has(id)).length });
  }
} while (lists.some((list) => list.missing) && Date.now() - gone < 120_000);
console.log(`     Ting had them all ${Math.round((Date.now() - gone) / 1000)} s after the end`);
for (const { who, events, missing, extra } of lists) check(`Ting has every reference for ${who}, each under one key`, events > 0 && missing === 0 && extra === 0, `${events} events, ${missing} missing, ${extra} under another key`);
const repeated = ting.filter((entry) => entry.status === 'repeated').length;
check('and nothing it refused', ting.every((entry) => ['accepted', 'repeated'].includes(entry.status)));
console.log(`     ${ting.length} sends to Ting; ${repeated} of them again with the same key, which Ting answers as the first time`);
process.exit(failures ? 1 : 0);
