// What reaches somebody by itself: the feed with its long poll across both copies, who is here, speech that the worker
// renders, hand-offs to Ting, and what Silicon Accounts tells DM.
import { randomUUID } from 'node:crypto';
import { PRIVATE, SINGLE, allowed, at, begin, call, check, control, deepgram, enc, fresh, get, good, idOf, refused, renders, send, short, sleep, tokenFor, until, words } from './lib.mjs';

/** Reads a feed to its end; answers the cursor and what was passed. */
async function feed(as, cursor, on) {
  const events = [];
  for (;;) {
    const page = await get(`/sync?include=conversations${cursor ? `&cursor=${enc(cursor)}` : ''}`, as, { on });
    if (page.status !== 200) throw new Error(`the feed answered ${page.status} ${page.bytes}`);
    events.push(...page.data.events);
    cursor = page.data.cursor;
    if (!page.data.has_more) return { cursor, events };
  }
}

export async function sync(s) {
  const { cyd } = s;
  begin('the feed');
  const [vic, wes, xia] = [await fresh('vic'), await fresh('wes'), await fresh('xia')];
  let slowest = 0;
  /**
   * Each of `listeners` waits at one copy while `act` runs at the other, and must hear of it well within the second
   * after which a copy looks by itself; so it was the other copy that woke it.
   */
  async function arrives(name, listeners, act) {
    const [here, there] = [counter++ % 2, counter % 2];
    const waits = [];
    for (const [who, wanted] of listeners) {
      let { cursor } = await feed(who, null, here);
      const passed = [];
      waits.push((async () => {
        const end = Date.now() + 8000;
        while (Date.now() < end) {
          const page = await get(`/sync?include=conversations&wait=8&cursor=${enc(cursor)}`, who, { on: here });
          if (page.status !== 200) return { problem: `${page.status} ${page.bytes}` };
          cursor = page.data.cursor;
          passed.push(...page.data.events);
          if (page.data.events.some(wanted)) return { at: Date.now(), page };
        }
        return { problem: `never came; passed were ${JSON.stringify(passed.map((event) => event.change ?? event.type))}` };
      })());
    }
    await sleep(150); // Both must be waiting before it happens; there is nothing to ask whether they are.
    const answer = await act(there);
    const saved = Date.now();
    const heard = await Promise.all(waits);
    const late = Math.max(...heard.map((one) => (one.at ?? Infinity) - saved));
    slowest = Math.max(slowest, late);
    const passed = answer.status < 300 && late < 800;
    const detail = `the action answered ${answer.status} ${answer.status < 300 ? '' : answer.bytes}; ${heard.map((one) => one.problem ?? `${one.at - saved} ms`).join('; ')}`;
    const report = (said) => (heard[0].page ? good(said, heard[0].page, 200, () => passed) : check(said, false, detail));
    report(`${name}, saved at the other copy`);
    if (SINGLE) report(name);
    if (!passed) console.log(`       ${detail}`);
    return answer.data;
  }
  let counter = 0;
  const message = (type = 'message') => (event) => event.type === type;
  const changed = (change) => (event) => event.change === change;

  const reset = await get('/sync?reset=true', vic);
  good('starts from now', reset, 200, (data) => data.events.length === 0 && data.has_more === false && Boolean(data.cursor));
  const { conversation_id: talk, 'message-id': one } = await arrives('a first message, and its conversation', [[wes, message()], [wes, changed('created')], [vic, changed('created')]], (on) => send(vic, wes.id, words('Hello'), {}, { on }));
  const path = (rest = '') => at(talk, `/messages/${one}${rest}`);
  const page = await get('/sync', wes);
  good('without asking for them no conversation events come', page, 200, (data) => data.events.length > 0 && data.events.every((event) => event.type !== 'conversation') && data.upper_sequence > 0);
  allowed('nothing of it reaches somebody else', await get('/sync?include=conversations', cyd), 200, (data) => data.events.every((event) => event.conversation_id !== talk));
  await arrives('an edit', [[wes, message()], [vic, message()]], (on) => call('PATCH', path(), { as: vic, on, type: 'message.updated', data: { message: words('Edited') } }));
  // Ting's taking it may count as delivered before this does; either way its sender hears of it once.
  await arrives('that it was delivered', [[vic, message('message_status')]], async (on) => {
    const other = await send(vic, xia.id, words('Did you get it?'), {}, { on });
    return call('POST', at(other.data.conversation_id, `/messages/${idOf(other)}/receipts`), { as: xia, on, type: 'receipt', data: { status: 'delivered', device_id: 'phone' } });
  });
  await arrives('that it was read, and on one’s other devices', [[vic, message('message_status')], [wes, (event) => event.change === 'read' && event.unread_count === 0 && event.last_read_message_id === one]], (on) => call('POST', at(talk, '/receipts'), { as: wes, on, type: 'receipts.read', data: { up_to: one } }));
  await arrives('a reaction', [[vic, message()]], (on) => call('PUT', path('/reactions'), { as: wes, on, type: 'reaction.add', data: { emoji: '👍' } }));
  await arrives('a reaction taken off', [[vic, message()]], (on) => call('DELETE', path(`/reactions?emoji=${enc('👍')}`), { as: wes, on }));
  await arrives('a pin', [[vic, message()]], (on) => call('PUT', path('/pin'), { as: wes, on }));
  await arrives('a pin taken off', [[vic, message()]], (on) => call('DELETE', path('/pin'), { as: wes, on }));
  await arrives('a deletion', [[wes, message()]], (on) => call('DELETE', path(), { as: vic, on }));

  const made = await arrives('a new group for its maker, and an invitation', [[vic, changed('created')], [wes, changed('invited')], [xia, changed('invited')]], (on) => call('POST', '/groups', { as: vic, on, type: 'create_group', data: { name: `Live ${short()}`, member_ids: [wes.id, xia.id] } }));
  const group = (rest = '') => `/groups/${enc(made.id)}${rest}`;
  await arrives('it is accepted', [[wes, changed('invitation_accepted')], [vic, changed('members_changed')]], (on) => call('POST', group('/accept'), { as: wes, on }));
  await arrives('it is declined', [[xia, changed('invitation_declined')]], (on) => call('POST', group('/decline'), { as: xia, on }));
  await call('POST', group('/members'), { as: vic, type: 'invite_group_members', data: { member_ids: [xia.id] } });
  await arrives('it is taken back', [[xia, changed('invitation_cancelled')]], (on) => call('DELETE', group('/members'), { as: vic, on, type: 'remove_group_members', data: { member_ids: [xia.id] } }));
  let settings = { name: `Live ${short()}`, description: '' };
  const change = (more) => async (on) => {
    settings = { ...settings, ...more };
    const { version } = (await get(group(), vic)).data.group;
    return call('PATCH', group(), { as: vic, on, type: 'update_group', data: settings, headers: { 'if-match': String(version) } });
  };
  await arrives('a new name', [[wes, changed('renamed')]], change({ name: `Live again ${short()}` }));
  await arrives('a description', [[wes, changed('description_changed')]], change({ description: words('What for') }));
  await arrives('a picture', [[wes, changed('picture_changed')]], change({ picture_url: 'https://files.example/live.png' }));
  await arrives('who may do what', [[wes, changed('permissions_changed')]], change({ permissions: { name: 'owners', description: 'owners', picture: 'owners', invite: 'owners' } }));
  await arrives('a new owner', [[wes, changed('owners_changed')]], (on) => call('POST', group('/owners'), { as: vic, on, type: 'add_group_owners', data: { member_ids: [wes.id] } }));
  await arrives('a message in the group', [[wes, message()]], (on) => send(vic, made.id, words('To the group'), {}, { on }));
  await arrives('somebody leaves', [[vic, changed('left')], [wes, changed('members_changed')]], (on) => call('POST', group('/leave'), { as: vic, on }));
  await call('POST', group('/members'), { as: wes, type: 'invite_group_members', data: { member_ids: [xia.id] } });
  await call('POST', group('/accept'), { as: xia });
  await arrives('somebody is taken out', [[xia, changed('removed')]], (on) => call('DELETE', group('/members'), { as: wes, on, type: 'remove_group_members', data: { member_ids: [xia.id] } }));
  const bot = await fresh('listener', { kind: 'silicon', custodian: wes });
  await get('/me', bot);
  await arrives('one’s own Silicon joins at once', [[bot, changed('added')]], (on) => call('POST', group('/members'), { as: wes, on, type: 'invite_group_members', data: { member_ids: [bot.id] } }));
  check('the slowest took', slowest < 800, `${slowest} ms`);
  if (process.env.VERBOSE) console.log(`     the slowest took ${slowest} ms`);

  // Four of the same account wait at both copies, and all hear it.
  const { cursor } = await feed(wes);
  const four = [0, 1, 0, 1].map((on) => get(`/sync?wait=8&cursor=${enc(cursor)}`, wes, { on }));
  await sleep(150);
  await send(vic, wes.id, words('To all your devices'));
  check('four devices, waiting at both copies, all hear it', (await Promise.all(four)).every((answer) => answer.status === 200 && answer.data.events.length === 1));
  const began = Date.now();
  const nothing = await get(`/sync?wait=2&cursor=${enc((await feed(cyd)).cursor)}`, cyd);
  good('nothing new answers when the wait is over', nothing, 200, (data) => data.events.length === 0 && Date.now() - began >= 1900 && Date.now() - began < 6000);
  const all = [];
  for (let next = null, more = true; more;) {
    const part = await get(`/sync?include=conversations&limit=3${next ? `&cursor=${enc(next)}` : ''}`, wes);
    all.push(...part.data.events);
    ({ cursor: next, has_more: more } = part.data);
    if (all.length > 500) break;
  }
  check('page after page, at one copy and the other, gives each event once and in order', all.length > 10 && new Set(all.map((event) => event.event_id)).size === all.length && all.every((event, n) => n === 0 || event.sequence > all[n - 1].sequence), `${all.length} events`);
  refused('others', 'the place of somebody else', await get(`/sync?cursor=${enc(cursor)}`, vic), 409, 'sync_reset_required');
  for (const query of ['wait=241', 'wait=-1', 'wait=x', 'limit=0', 'limit=101', 'cursor=nonsense', 'other=1', `reset=true&cursor=${enc(cursor)}`, `cursor=${'x'.repeat(2049)}`]) refused('input', `the feed with ${query.slice(0, 30)}`, await get(`/sync?${query}`, wes), 422, 'validation_error');
  refused('input', 'the feed with something else included', await get('/sync?include=people', wes), 422, 'validation_error', (error) => error.details.valid.join() === 'conversations,updates');
  refused('input', 'a place that was changed', await get(`/sync?cursor=${enc(`x${cursor.slice(1)}`)}`, wes), [409, 422], ['sync_reset_required', 'validation_error']);
}

export async function presence(s) {
  const { cyd } = s;
  begin('presence');
  const [yan, zoe, abe] = [await fresh('yan'), await fresh('zoe'), await fresh('abe')];
  const talk = (await send(yan, zoe.id, words('Hello'))).data.conversation_id;
  const other = (await send(yan, abe.id, words('Hello'))).data.conversation_id;
  const here = (as, data = {}, device = 'laptop') => call('PUT', `/presence/devices/${device}`, { as, type: 'renew_presence', data });
  const see = (as, who, rest = '') => get(`/presence/${enc(who.id)}${rest}`, as);
  good('nobody is here at first', await see(yan, zoe), 200, (data) => data.availability === 'offline' && data.activity === null && data.member_id === zoe.id);
  good('somebody comes', await here(zoe), 200, (data) => data.presence.availability === 'online' && Boolean(data.lease_expires_at) && data.conversation_id === null);
  good('and is seen at the other copy', await see(yan, zoe), 200, (data) => data.availability === 'online');
  good('starts typing', await here(yan, { activity: 'typing', conversation_id: talk }), 200, (data) => data.conversation_id === talk && data.presence.activity === 'typing' && Boolean(data.activity_expires_at));
  good('which is seen in that conversation', await see(zoe, yan, `?conversation=${enc(talk)}`), 200, (data) => data.activity === 'typing');
  const all = (as, conversation) => get(at(conversation, '/presence'), as);
  const typing = (data) => data.items.filter((one) => one.activity === 'typing').map((one) => one.member_id).join();
  good('everybody in it at once', await all(zoe, talk), 200, (data) => data.items.map((one) => one.member_id).sort().join() === [yan.id, zoe.id].sort().join() && data.items.every((one) => one.availability === 'online' && Boolean(one.member_uuid)) && typing(data) === yan.id);
  allowed('but not what is typed elsewhere', await all(abe, other), 200, (data) => data.items.length === 2 && typing(data) === '');
  refused('others', 'nor who is in a conversation of others', await all(abe, talk), 404, 'not_found');
  refused('input', 'who is in an address of three', await all(yan, `${yan.id}::${zoe.id}::${abe.id}`), 422, 'validation_error');
  refused('input', 'who is in a conversation that is not there', await all(yan, 'g:there-is-none'), 404, 'not_found');
  allowed('and not by whom it is not for', await see(abe, yan), 200, (data) => data.availability === 'online' && data.activity === null);
  allowed('nor in another conversation', await see(abe, yan, `?conversation=${enc(other)}`), 200, (data) => data.activity === null);
  refused('others', 'nor by asking for that conversation', await see(abe, yan, `?conversation=${enc(talk)}`), 404, 'not_found', (error) => error.details.field === 'conversation');
  refused('others', 'a stranger does not see who is here', await see(cyd, yan), 404, 'not_found');
  refused('others', 'nor types in a conversation of others', await here(cyd, { activity: 'typing', conversation_id: talk }), 404, 'not_found', (error) => error.details.field === 'conversation_id');
  good('and which ends by itself after ten seconds', await until(() => see(zoe, yan, `?conversation=${enc(talk)}`), (answer) => answer.data?.activity === null, 14), 200, (data) => data.activity === null && data.availability === 'online');
  await here(yan, { activity: 'typing', conversation_id: talk });
  good('types no more', await here(yan), 200, (data) => data.presence.activity === null);
  await here(zoe, {}, 'phone');
  good('leaves on one device', await call('DELETE', '/presence/devices/laptop', { as: zoe }), 204);
  good('and is still here on the other', await see(yan, zoe), 200, (data) => data.availability === 'online');
  allowed('nobody ends the device of somebody else', await call('DELETE', '/presence/devices/phone', { as: yan }), 204);
  allowed('which is still here', await see(yan, zoe), 200, (data) => data.availability === 'online');
  await call('DELETE', '/presence/devices/phone', { as: zoe });
  good('is gone, and one sees since when', await see(yan, zoe), 200, (data) => data.availability === 'offline' && Boolean(data.last_seen_at));
  for (const [name, data] of [['an activity that is none', { activity: 'dancing' }], ['an empty conversation', { conversation_id: ' ' }]]) refused('input', name, await here(yan, data), 422, 'validation_error');
  refused('input', 'nobody', await get('/presence/c:nobody-is-this', yan), 404, 'account_not_found');
  refused('input', 'an empty conversation to look in', await see(zoe, yan, '?conversation='), 422, 'validation_error');
  refused('input', 'a very long name of a device', await here(yan, {}, 'd'.repeat(256)), 422, 'validation_error');
  refused('input', 'to end a very long one', await call('DELETE', `/presence/devices/${'d'.repeat(256)}`, { as: yan }), 422, 'validation_error');
}

/** A second of a tone as WAV, 16 kHz mono. */
function wav(seconds = 1) {
  const samples = Math.round(16000 * seconds);
  const bytes = Buffer.alloc(44 + samples * 2);
  bytes.write('RIFF', 0); bytes.writeUInt32LE(36 + samples * 2, 4); bytes.write('WAVEfmt ', 8);
  bytes.writeUInt32LE(16, 16); bytes.writeUInt16LE(1, 20); bytes.writeUInt16LE(1, 22); bytes.writeUInt32LE(16000, 24);
  bytes.writeUInt32LE(32000, 28); bytes.writeUInt16LE(2, 32); bytes.writeUInt16LE(16, 34); bytes.write('data', 36); bytes.writeUInt32LE(samples * 2, 40);
  for (let n = 0; n < samples; n += 1) bytes.writeInt16LE(Math.round(Math.sin(n / 6) * 12000), 44 + n * 2);
  return bytes;
}
export const transcribe = (as, more = {}) => call('POST', `/speech/transcriptions${more.query ?? ''}`, { as, body: more.body ?? wav(), headers: { 'content-type': more.media ?? 'audio/wav' }, on: more.on });
export const say = (as, script, more = {}) => call('POST', '/speech', { as, type: 'speech.render', data: { script, ...more } });

export async function speech(s) {
  const { cyd } = s;
  begin('speech');
  const guy = await fresh('guy');
  const bot = await fresh('speaker', { kind: 'silicon', custodian: guy });
  const riff = (answer) => answer.bytes.subarray(0, 4).toString() === 'RIFF' && answer.headers.get('content-type') === 'audio/wav' && Number(answer.headers.get('content-length')) === answer.bytes.length;
  const line = words('[warmly] Listen to this');
  const first = await say(guy, line, { voice: 'mark' });
  good('a line is rendered', first, 200, (_, answer) => riff(answer) && answer.headers.get('x-dm-voice') === 'mark' && answer.headers.get('x-dm-cache') === 'miss' && Number(answer.headers.get('x-dm-duration-ms')) > 0);
  good('and kept, for the other copy too', await say(guy, line, { voice: 'mark' }), 200, (_, answer) => answer.headers.get('x-dm-cache') === 'hit' && answer.bytes.equals(first.bytes));
  allowed('for this account alone', await say(bot, line, { voice: 'mark' }), 200, (_, answer) => answer.headers.get('x-dm-cache') === 'miss');
  for (const script of ['', '[warmly]', 'An [open cue', 'A [nested [cue]]', 'x'.repeat(5001), `[${'c'.repeat(121)}] too long`]) refused('input', `the script ${JSON.stringify(script.slice(0, 20))}`, await say(guy, script), 422, 'invalid_speech_script');
  refused('input', 'a voice that is not there', await say(guy, line, { voice: 'robot' }), 422, 'voice_not_found');
  refused('input', 'a request larger than 64 KiB', await say(guy, 'x'.repeat(70_000)), 413, 'payload_too_large');

  const before = await renders();
  const script = words('[excited] It works!');
  const spoken = await call('POST', '/messages', { as: bot, type: 'message.create', data: { recipient_id: guy.id, speech: { script, voice: 'jessa' } } });
  good('a message is spoken', spoken, 202, (data) => data.speech.voice === 'jessa' && data.speech.script === script && data.speech.status === 'pending' && data.voice_transcript.startsWith('It works!'));
  const talk = spoken.data.conversation_id;
  const path = (rest = '', id = idOf(spoken)) => at(talk, `/messages/${id}${rest}`);
  good('the worker renders it', await until(() => get(path(), guy), (answer) => answer.data?.speech?.status === 'ready', 20), 200, (data) => data.speech.status === 'ready' && data.speech.duration_milliseconds > 0 && data.speech.peaks.length === 64);
  const heard = await get(path('/speech'), guy);
  good('and it is heard from what is kept', heard, 200, (_, answer) => riff(answer) && answer.headers.get('x-dm-voice') === 'jessa' && answer.headers.get('x-dm-cache') === 'hit' && answer.headers.get('accept-ranges') === 'bytes');
  check('rendered once', (await renders()) - before === 1, `${(await renders()) - before} renders`);
  const opus = await get(path('/speech?format=opus'), guy);
  good('as Opus', opus, 200, (_, answer) => /^audio\/ogg/.test(answer.headers.get('content-type')) && answer.bytes.subarray(0, 4).toString() === 'OggS' && answer.bytes.length < heard.bytes.length);
  const etag = heard.headers.get('etag');
  good('not again when one has it', await get(path('/speech'), guy, { headers: { 'if-none-match': etag } }), 304, (_, answer) => answer.bytes.length === 0);
  check('each form has a tag of its own', etag !== opus.headers.get('etag'));
  const part = async (range, more = {}) => get(path('/speech'), guy, { headers: { range, ...more } });
  good('a part of it', await part('bytes=0-99'), 206, (_, answer) => answer.bytes.equals(heard.bytes.subarray(0, 100)) && answer.headers.get('content-range') === `bytes 0-99/${heard.bytes.length}`);
  good('the end of it', await part('bytes=-50'), 206, (_, answer) => answer.bytes.equals(heard.bytes.subarray(-50)));
  good('all of it when the part is of another', await part('bytes=0-99', { 'if-range': '"other"' }), 200, (_, answer) => answer.bytes.equals(heard.bytes));
  refused('input', 'a part beyond its end', await part('bytes=999999999-'), 416, 'range_not_satisfiable');
  refused('input', 'one that is not there', await get(path('/speech', 'zz9'), guy), 404, 'not_found');
  refused('others', 'a stranger does not hear it', await get(path('/speech'), cyd), 404, 'not_found');
  refused('others', 'nor in the name of the Silicon', await get(path(`/speech?for=${enc(bot.id)}`), cyd), [403, 404], ['not_custodian', 'not_found']);
  const file = await call('POST', '/messages', { as: guy, type: 'message.create', data: { recipient_id: bot.id, attachments: ['https://files.example/a.pdf'] } });
  refused('input', 'a file alone says nothing', await get(path('/speech', idOf(file)), guy), 404, 'nothing_to_speak');
  const written = await send(guy, bot.id, words('Read me aloud'));
  good('a written one is read aloud', await get(path('/speech', idOf(written)), bot), 200, (_, answer) => riff(answer));
  const again = words('[sadly] It did not.');
  good('what it says is edited', await call('PATCH', path(), { as: bot, type: 'message.updated', data: { speech: { script: again } } }), 200, (data) => data.speech.script === again && data.speech.voice === 'jessa');
  good('and then heard', await get(path('/speech'), guy), 200, (_, answer) => riff(answer) && answer.headers.get('etag') !== etag && !answer.bytes.equals(heard.bytes));
  refused('input', 'a spoken message with a script that is none', await call('POST', '/messages', { as: bot, type: 'message.create', data: { recipient_id: guy.id, speech: { script: '[only a cue]' } } }), 422, 'invalid_speech_script');
  await deepgram('POST', '_faults', { target: 'agent', mode: 'reject', status: 503, count: 5 });
  refused('input', 'when the voice service fails it says so', await say(guy, words('Fail once')), 503, 'speech_unavailable');
  await deepgram('DELETE', '_faults');

  begin('transcription');
  good('a recording is written down', await transcribe(guy), 200, (data) => data.transcript.length > 5 && data.duration_milliseconds >= 900 && data.duration_milliseconds <= 1100 && data.confidence > 0.5);
  good('in a language one names', await transcribe(guy, { query: '?language=pt-BR' }), 200, (data) => data.transcript.length > 5);
  refused('input', 'something that is no sound', await transcribe(guy, { media: 'image/png' }), 415, 'unsupported_audio_type', (error) => error.details.accepted.length === 8);
  refused('input', 'nothing', await transcribe(guy, { body: Buffer.alloc(0) }), 422, 'audio_empty');
  refused('input', 'a language that is none', await transcribe(guy, { query: '?language=!!' }), 422, 'validation_error');
  await deepgram('POST', '_faults', { target: 'listen', status: 503, count: 5 });
  refused('input', 'when the service fails it says so', await transcribe(guy), 503, ['transcription_unavailable', 'speech_unavailable']);
  await deepgram('DELETE', '_faults');

  begin('GIFs');
  good('what is popular', await get('/gifs/trending', guy), 200, (data) => data.items.length > 0 && data.items.every((gif) => gif.provider_id && gif.url.startsWith('https://')));
  good('what one looks for', await get('/gifs/search?q=hello', guy), 200, (data) => data.items.length > 0);
  for (const query of ['', '?q=', `?q=${'x'.repeat(51)}`]) refused('input', `a search with ${query.slice(0, 6) || 'nothing'}`, await get(`/gifs/search${query}`, guy), 422, 'validation_error');
}

export async function neighbours(s) {
  const { ada } = s;
  begin('hand-offs to Ting');
  const [ike, joy] = [await fresh('ike'), await fresh('joy')];
  await get('/me', joy);
  const seen = async () => (await control('GET', 'log')).log.filter((entry) => entry.op === 'send' && entry.for === joy.uuid);
  const sent = await Promise.all(Array.from({ length: 12 }, (_, n) => send(ike, joy.id, words(`Ting ${n}`), {}, { on: n % 2 })));
  check('twelve messages at once', sent.every((answer) => answer.status === 202), sent.map((answer) => answer.status).join(' '));
  const found = await until(seen, (entries) => entries.length >= 12, 40);
  await sleep(1500); // A second hand-off of one would come now.
  const entries = await seen();
  check('each reaches Ting once', found.length >= 12 && new Set(entries.map((entry) => entry.key)).size === entries.length && entries.every((entry) => entry.status === 'accepted'), `${entries.length} hand-offs`);
  check('and carries no text', !JSON.stringify(entries).includes(PRIVATE));

  begin('webhooks of Accounts');
  const deliver = async (type, data, more = {}, { on, headers = {}, body } = {}) => {
    const event = await control('POST', 'webhook', { type, data, ...more });
    return call('POST', '/webhook/', { on, key: null, headers: { ...event.headers, ...headers }, body: body ?? event.body });
  };
  const soon = (seconds = 1) => ({ occurred_at: new Date(Date.now() + seconds * 1000).toISOString() });
  const about = (account, more) => ({ uuid: account.uuid, membership_id: `dm:${account.uuid}`, ...more });
  for (const path of ['/webhook/']) {
    good('a ping', await deliver('ping', {}), 204, (_, answer) => answer.path === path);
    good('something new is passed over', await deliver('account.dreamed', about(ada)), 204);
  }
  refused('sign-in', 'a signature that is wrong', await deliver('ping', {}, {}, { headers: { 'x-accounts-signature': `v1=${'0'.repeat(64)}` } }), 401, 'invalid_signature');
  refused('sign-in', 'none at all', await call('POST', '/webhook/', { key: null, body: '{}', headers: { 'content-type': 'application/json' } }), 401, 'invalid_signature');
  refused('sign-in', 'one of ten minutes ago', await deliver('ping', {}, { age_seconds: 600 }), 401, 'invalid_signature');
  refused('sign-in', 'one of ten minutes from now', await deliver('ping', {}, { age_seconds: -600 }), 401, 'invalid_signature');
  const kay = await fresh('kay');
  await send(kay, joy.id, words('Hello from Kay'));
  const out = about(kay, { reason: 'user_revoked' });
  refused('sign-in', 'a body that was changed after it was signed', await deliver('membership.signed_out', out, soon(), { body: JSON.stringify({ type: 'membership.signed_out', event_id: randomUUID(), data: out }) }), 401, 'invalid_signature');
  allowed('which ended no sign-in', await get('/me', kay), 200);
  const signed = await control('POST', 'webhook', { type: 'ping', data: {} });
  const broken = await call('POST', '/webhook/', { key: null, headers: signed.headers, body: '{"broken"' });
  refused('input', 'a signed body that is another', broken, 401, 'invalid_signature');

  const renamed = `c:kay-now-${short()}`;
  const eventId = randomUUID();
  const rename = about(kay, { kind: 'carbon', old_id: kay.id, new_id: renamed });
  await control('POST', 'accounts', { ...kay, token: undefined, id: renamed });
  good('an account has a new id', await deliver('account.id_changed', rename, { ...soon(), event_id: eventId }), 204);
  good('which others see', await get('/conversations', joy), 200, (data) => data.items.some((one) => one.participants.some((who) => who.id === renamed)));
  good('told twice it happens once', await deliver('account.id_changed', { ...rename, new_id: `c:wrong-${short()}` }, { ...soon(5), event_id: eventId }), 204);
  good('and the name stays', await get('/conversations', joy), 200, (data) => data.items.some((one) => one.participants.some((who) => who.id === renamed)));
  const profile = (version, display_name) => about(kay, { changed: ['display_name'], account: { ...about(kay), kind: 'carbon', id: renamed, display_name, pfp_url: '', version } });
  await deliver('account.updated', profile(50, `Kay the Second ${PRIVATE}`), soon(2));
  await deliver('account.updated', profile(49, `Kay the First ${PRIVATE}`), soon(3));
  good('a new name wins over an older one that comes later', await get('/conversations', joy), 200, (data) => data.items.flatMap((one) => one.participants).find((who) => who.uuid === kay.uuid).display_name === `Kay the Second ${PRIVATE}`);

  const live = await tokenFor(renamed);
  allowed('one machine signs out, and the others stay', await deliver('membership.signed_out', { ...out, reason: 'app_revoked' }, soon()), 204);
  good('so this sign-in works', await get('/me', live), 200);
  const waiting = get(`/sync?wait=5&cursor=${enc((await feed(live)).cursor)}`, live, { on: 0 });
  good('everything is signed out', await deliver('membership.signed_out', out, soon(), { on: 1 }), 204);
  for (const on of [0, 1]) refused('sign-in', `copy ${on + 1} refuses it at once`, await get('/me', live, { on }), 401, 'session_revoked');
  refused("sign-in", "the pending read follows the sign-out", await waiting, 401, "session_revoked");

  const lou = await fresh('lou');
  const maid = await fresh('maid', { kind: 'silicon', custodian: lou });
  await get('/me', maid);
  await send(ike, maid.id, words('To the Silicon'));
  allowed('a custodian reads along', await get(`/conversations?for=${enc(maid.id)}`, lou), 200);
  await control('POST', 'accounts', { ...maid, token: undefined, custodian: ike.uuid });
  good('a Silicon gets another custodian', await deliver('silicon.custodian_changed', about(maid, { from: { uuid: lou.uuid, id: lou.id }, to: { uuid: ike.uuid, id: ike.id } }), soon()), 204);
  for (const on of [0, 1]) refused('others', `who had it reads no more at copy ${on + 1}`, await get(`/conversations?for=${enc(maid.id)}`, lou, { on }), 403, 'not_custodian');
  allowed('who has it does', await get(`/conversations?for=${enc(maid.id)}`, ike), 200);
  good('access is taken away', await deliver('membership.access_removed', about(lou), soon()), 204);
  for (const on of [0, 1]) refused('sign-in', `then copy ${on + 1} refuses the sign-in`, await get('/me', lou, { on }), 401, 'session_revoked');
  const mo = await fresh('mo');
  const last = await send(mo, joy.id, words('Goodbye'));
  good('an account is deleted', await deliver('account.deleted', { uuid: mo.uuid }, soon()), 204);
  for (const on of [0, 1]) refused('sign-in', `and copy ${on + 1} refuses it`, await get('/me', mo, { on }), 401, 'account_deleted');
  good('what it wrote stays with the other one', await get(at(last.data.conversation_id, '/messages'), joy), 200, (data) => data.items[0].message.startsWith('Goodbye'));
  refused('others', 'nobody writes to it any more', await send(joy, mo.id, words('Hello?')), [404, 409], ['account_deleted', 'recipient_deleted']);
}
