// Limits are counted per account and over both copies together: requests at once, half of them at each copy, and
// exactly as many pass as one copy alone would let through. Every limit has accounts of its own.
import { SINGLE, begin, call, check, enc, fresh, get, good, refused, send, short, words } from './lib.mjs';
import { say, transcribe } from './live.mjs';

/** Sends `most + extra` requests at once and says how many passed. */
async function exactly(name, most, extra, request, status, code, wanted = () => true) {
  const answers = await Promise.all(Array.from({ length: most + extra }, (_, n) => request(n, n % 2)));
  const passed = answers.filter((answer) => answer.status < 300).length;
  const late = answers.filter((answer) => answer.status === status);
  const other = answers.filter((answer) => answer.status >= 300 && answer.status !== status);
  const each = [0, 1].map((copy) => answers.filter((answer) => answer.copy === copy && answer.status < 300).length);
  const detail = `${passed} passed (${each.join(' and ')}), ${late.length} were refused with ${status}, others: ${other.slice(0, 3).map((answer) => `${answer.status} ${answer.bytes.toString().slice(0, 200)}`).join('; ') || 'none'}`;
  check(`${name}: ${most} pass, over both copies together`, passed === most && late.length === extra, detail);
  if (SINGLE) check(`${name}: ${most} pass`, passed === most && late.length === extra, detail);
  if (late[0]) refused('input', `${name}: the next is refused, and says when to come back`, late[0], status, code, (error, answer) => Number(answer.headers.get('retry-after')) > 0 && wanted(error));
  return answers;
}

export async function limits() {
  begin('limits');
  // The minute they are counted in must not end between the first and the last request.
  const left = 60 - (Math.floor(Date.now() / 1000) % 60);
  if (left < 12) await new Promise((done) => setTimeout(done, (left + 1) * 1000));
  const [amy, bob, cat, dan, eli] = await Promise.all(['amy', 'bob', 'cat', 'dan', 'eli'].map((name) => fresh(name)));
  for (const one of [amy, bob, cat, dan, eli]) await get('/me', one);
  await exactly('transcriptions, 20 a minute', 20, 6, (_, on) => transcribe(amy, { on }), 429, 'transcription_rate_limited');
  await exactly('renders, 30 a minute', 30, 6, (n, on) => call('POST', '/speech', { as: bob, on, type: 'speech.render', data: { script: words(`Render ${n}`), voice: 'mark' } }), 429, 'speech_rate_limited');
  // 6,000 characters a day here (api-test.sh): two scripts of 2,500 fit, a third does not.
  const long = (n) => `${`Word ${n} `.repeat(500)}`.slice(0, 2495) + String(n).padStart(5, '0');
  await exactly('characters a day', 2, 2, (n, on) => call('POST', '/speech', { as: cat, on, type: 'speech.render', data: { script: long(n), voice: 'mark' } }), 429, 'speech_budget_exceeded');
  good('a short one still fits', await say(cat, words('Short'), { voice: 'mark' }), 200);
  const bot = await fresh('talker', { kind: 'silicon', custodian: cat });
  await get('/me', bot);
  const speak = (n, on) => call('POST', '/messages', { as: bot, on, type: 'message.create', data: { recipient_id: cat.id, speech: { script: long(n), voice: 'mark' } } });
  await exactly('spoken messages count too', 2, 1, speak, 429, 'speech_budget_exceeded');
  await exactly('reports, 10 an hour', 10, 4, (n, on) => call('POST', '/reports', { as: dan, on, type: 'report', data: { message: words(`Report ${n}`), client_version: 'dm 0.17.1' } }), 429, 'rate_limited');
  await exactly('invitations to chat, 20 an hour', 20, 4, (n, on) => call('POST', '/chat-invitations', { as: eli, on, type: 'chat_invitation.create', data: { to: `guest-${n}-${short()}@example.test` } }), 429, 'rate_limited');
  // A hundred new conversations with eight accounts: each set of them is a conversation of its own.
  const eight = await Promise.all(Array.from({ length: 8 }, (_, n) => fresh(`many${n}`)));
  for (const one of eight) await get('/me', one);
  const sets = Array.from({ length: 255 }, (_, n) => eight.filter((_, bit) => ((n + 1) >> bit) & 1).map((one) => one.id)).filter((set) => set.length >= 2);
  const starter = await fresh('starter');
  await get('/me', starter);
  const start = (n) => call('POST', '/conversations', { as: starter, type: 'create_conversation', data: { participant_ids: sets[n] } });
  const started = [];
  for (let n = 0; n < 100; n += 1) started.push(await start(n));
  check('a hundred new conversations in an hour', started.every((answer) => answer.status === 201), started.filter((answer) => answer.status !== 201).map((answer) => answer.status).join(' '));
  refused('input', 'the next one is refused, and says when to come back', await start(100), 429, 'first_contact_limit', (error, answer) => Number(answer.headers.get('retry-after')) > 0 && error.details.limit === 100);
  good('one that is there still opens', await start(0), 201, (data) => data.id === started[0].data.id);
  const flood = await Promise.all(Array.from({ length: 60 }, (_, n) => send(eight[0], eight[1].id, words(`Many ${n}`), {}, { on: n % 2 })));
  check('sixty messages at once all pass, and each has its own number', flood.every((answer) => answer.status === 202) && new Set(flood.map((answer) => answer.data['message-id'])).size === 60, [...new Set(flood.map((answer) => answer.status))].join(' '));
  const listed = [];
  for (let cursor = ''; cursor !== null;) {
    const page = await get(`/conversations/${enc(flood[0].data.conversation_id)}/messages?limit=25${cursor && `&cursor=${enc(cursor)}`}`, eight[1]);
    listed.push(...page.data.items);
    cursor = page.data.next_cursor;
  }
  check('and all are listed once', listed.length === 60 && new Set(listed.map((one) => one['message-id'])).size === 60, `${listed.length}`);
}
