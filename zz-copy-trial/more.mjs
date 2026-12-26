// After the copy: DM reads old messages (two-copies.mjs again), sends new ones, and opens a stored Ting proof.
import { readFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
const N = 'http://neighbours:9001/control/';
const { ada, ben, bo, talk } = JSON.parse(readFileSync('/state/state.json'));
const reader = ben ?? bo;
const json = { 'content-type': 'application/json' };
const control = async (m, p, d) => (await fetch(N + p, { method: m, headers: json, body: d && JSON.stringify(d) })).json();
const call = async (base, m, p, token, body) => {
  const r = await fetch(base + p, { method: m, headers: { ...json, authorization: `Bearer ${token}`, 'idempotency-key': randomUUID() }, body: body && JSON.stringify(body) });
  return { status: r.status, data: (await r.json()).data };
};
await control('DELETE', 'log');
// Ting says that it no longer knows the next recipients: DM opens the proof it stored and registers them again.
await control('POST', 'refuse', { service: 'ting', path: 'send', code: 'recipient_not_registered', count: 2 });
const sent = await call('http://one:8080', 'POST', '/api/v1/messages', ada, { type: 'message.create', data: { recipient_id: 'c:ben', message: 'After the copy' } });
const read = await call('http://two:8080', 'GET', `/api/v1/conversations/${encodeURIComponent(talk)}/messages/${sent.data['message-id']}`, reader);
console.log(sent.status === 202 && read.data?.message === 'After the copy' ? 'ok   new messages work on the copy' : `FAIL new message ${sent.status} ${read.status}`, sent.data['message-id']);
let log = [];
for (let i = 0; i < 40; i++) {
  await new Promise((r) => setTimeout(r, 500));
  log = (await control('GET', 'log')).log.filter((e) => /proofs\/refresh|subscriptions/.test(e.path) || e.op === 'send');
  if (log.some((e) => e.path?.includes('refresh')) && log.filter((e) => e.op === 'send').length >= 2) break;
}
const refreshed = log.filter((e) => e.path?.includes('refresh'));
console.log(refreshed.length && refreshed.every((e) => e.status < 300) ? 'ok   a stored Ting proof was opened with the same DM_DATA_KEY' : 'FAIL no stored proof was used', JSON.stringify(log));
