// Conversations and what is in them: messages, receipts, reactions, pins, search, files, drafts and bundles, and what a
// Silicon's custodian may do there.
import { randomUUID } from 'node:crypto';
import { PRIVATE, SCOPES, allowed, at, begin, call, check, enc, fresh, get, good, has, idOf, proofFor, refused, send, short, words } from './lib.mjs';

const LINK = 'https://files.example';

export async function conversations(s) {
  const { ada, ben, cyd, lab } = s;
  begin('conversations');
  const start = (as, participant_ids, more = {}) => call('POST', '/conversations', { as, type: 'create_conversation', data: { participant_ids }, ...more });
  const [kim, leo, mia] = [await fresh('kim'), await fresh('leo'), await fresh('mia')];
  const key = randomUUID();
  const two = await start(kim, [leo.id], { key });
  good('one of two is started', two, 201, (data) => data.participants.length === 2 && data.unread_count === 0 && data.last_message === null && data.draft_version === null && data.id.split('::').sort().join() === [kim.id, leo.id].sort().join());
  good('the same request again', await start(kim, [leo.id], { key }), 201, (data) => data.id === two.data.id);
  good('the same people again, the other way round', await start(leo, [kim.id]), 201, (data) => data.id === two.data.id);
  const several = await start(kim, [leo.id, mia.id]);
  good('one of three has a UUID', several, 201, (data) => data.participants.length === 3 && /^[0-9a-f-]{36}$/.test(data.id));
  refused('input', 'another set of people with that key', await start(kim, [leo.id, mia.id, ben.id], { key }), 409, 'conflict');
  refused('input', 'with nobody', await start(kim, ['c:nobody-is-this']), 404, 'account_not_found');
  refused('others', 'one of three is hidden from the rest', await get(at(several.data.id), cyd), 404, ['not_found', 'account_not_found']);
  allowed('each of the three reads it', await get(at(several.data.id), mia), 200, (data) => data.participants.length === 3);
  await send(kim, leo.id, words('One'));
  await send(kim, leo.id, words('Two'));
  await send(mia, several.data.id, words('To both'));
  const list = await get('/conversations', leo);
  good('the list has both, the newest first, and what is unread', list, 200, (data) => data.items.map((one) => one.id).join() === [several.data.id, two.data.id].join() && data.items[1].unread_count === 2 && data.unread.conversations === 2 && data.unread.messages === 3 && data.next_cursor === null);
  allowed('who started them has nothing unread but what others wrote', await get('/conversations', kim), 200, (data) => data.unread.conversations === 1 && data.unread.messages === 1);
  allowed('a stranger lists nothing', await get('/conversations', cyd), 200, (data) => data.items.length === 0 && data.unread.messages === 0);
  const first = await get('/conversations?limit=1', leo);
  good('a page of one', first, 200, (data) => data.items.length === 1 && Boolean(data.next_cursor));
  good('and the next page, at the other copy', await get(`/conversations?limit=1&cursor=${enc(first.data.next_cursor)}`, leo), 200, (data) => data.items.length === 1 && data.items[0].id === two.data.id && data.unread === undefined);
  for (const query of ['limit=0', 'limit=101', 'limit=x', 'cursor=nonsense', 'pinned=maybe', 'other=1']) refused('input', `the list with ${query}`, await get(`/conversations?${query}`, leo), 422, 'validation_error');
  good('read by the address', await get(at(two.data.id), leo), 200, (data) => data.id === two.data.id && data.unread_count === 2 && data.last_message.message.startsWith('Two'));
  good('read by the other account', await get(at(kim.id), leo), 200, (data) => data.id === two.data.id);
  good('read by its uuid', await get(at(kim.uuid), leo), 200, (data) => data.id === two.data.id);
  refused('input', 'an account one never wrote to', await get(at(ada.id), leo), 404, 'not_found');
  refused('input', 'an account nobody is', await get(at('c:nobody-is-this'), leo), 404, ['not_found', 'account_not_found']);
  refused('input', 'an address that is none', await get(at('a::b::c'), leo), 422, 'validation_error');
  refused('input', 'a query field that is not there', await get(at(two.data.id, '?other=1'), leo), 422, 'validation_error');

  begin('pinned conversations');
  const pin = (method, as, more = {}) => call(method, at(two.data.id, '/pin'), { as, ...more });
  const pinKey = randomUUID();
  good('is pinned', await pin('PUT', leo, { key: pinKey }), 200, (data) => data.pinned === true && data.id === two.data.id);
  good('the same again', await pin('PUT', leo, { key: pinKey }), 200, (data) => data.pinned === true);
  good('the list of pins has it alone', await get('/conversations?pinned=true', leo), 200, (data) => data.items.length === 1 && data.items[0].id === two.data.id);
  allowed("the other one's pins are its own", await get('/conversations?pinned=true', kim), 200, (data) => data.items.length === 0);
  refused('input', 'the key of a pin for an unpin', await pin('DELETE', leo, { key: 'short' }), 422, 'validation_error');
  good('is unpinned', await pin('DELETE', leo), 200, (data) => !data.pinned);
  good('and the pins are empty', await get('/conversations?pinned=true', leo), 200, (data) => data.items.length === 0);
  return { kim, leo, mia, two: two.data.id, several: several.data.id };
}

export async function messages(s) {
  const { ada, ben, cyd, lab } = s;
  begin('messages');
  const [nia, oli] = [await fresh('nia'), await fresh('oli')];
  const text = words('Hello from copy one');
  const key = randomUUID();
  const sent = await send(nia, oli.id, text, {}, { key, on: 0 });
  const talk = sent.data?.conversation_id;
  const id = idOf(sent);
  const path = (rest = '', one = id) => at(talk, `/messages/${one}${rest}`);
  good('is sent', sent, 202, (data, answer) => answer.type === 'message.create.successful' && data.message === text && data['message-id'] === '000' && data.sender.id === nia.id && data.recipient_id === oli.id && data.routed_to !== undefined && data.history.length === 0 && data.read_at === null && data.deleted_at === null);
  good('the other one reads it at the other copy', await get(path(), oli, { on: 1 }), 200, (data) => data.message === text && data.sender.id === nia.id);
  good('the same request at the other copy is the same message', await send(nia, oli.id, text, {}, { key, on: 1 }), 202, (data) => data['message-id'] === id);
  refused('input', 'another text with that key', await send(nia, oli.id, words('Else'), {}, { key }), 409, 'conflict');
  refused('input', 'to nobody', await send(nia, 'c:nobody-is-this', words('Hello')), 404, 'account_not_found');
  refused('input', 'to oneself', await send(nia, nia.id, words('Hello')), 422, 'validation_error');
  refused('input', 'of more than 2,000 values', await send(nia, oli.id, words('Pieces'), { metadata: { list: Array(1_100).fill({ a: 0 }) } }), 413, 'payload_too_large');
  refused('others', 'in the name of somebody else', await send(nia, oli.id, words('Hello'), { sender_id: ada.id }), 403, 'sender_mismatch');
  for (const [name, to] of [['the uuid', oli.uuid], ['the address', talk]]) good(`by ${name}`, await send(nia, to, words(`By ${name}`)), 202, (data) => data.conversation_id === talk);

  const full = {
    message: words('Everything'), interface: `Ops ${PRIVATE}`, interface_url: `${LINK}/ops`, metadata: { thread: PRIVATE, deep: { list: [1, null, 'x'] } }, reply: { 'message-id': id },
    attachments: [{ permanent_url: `${LINK}/${PRIVATE}.pdf`, name: 'report.pdf', content_type: 'application/pdf', size: 52100 }, `${LINK}/plain`, { permanent_url: `${LINK}/clip.mp4`, content_type: 'video/mp4', width: 1920, height: 1080, duration_milliseconds: 12500 }],
    voice: { permanent_url: `${LINK}/note.webm`, content_type: 'audio/webm', duration_milliseconds: 4200 }, voice_transcript: words('What was said'),
    gif: { provider_id: 'xT9IgG50Fb7Mi0prBC', url: 'https://media.giphy.com/media/xT9IgG50Fb7Mi0prBC/giphy.gif', title: 'Wave', width: 400, height: 200 },
  };
  const everything = await call('POST', at(talk, '/messages'), { as: nia, type: 'message.create', data: full });
  const whole = (data) => has(data, { message: full.message, interface: full.interface, interface_url: full.interface_url, metadata: full.metadata, voice_transcript: full.voice_transcript, gif: full.gif, speech: null, sticker: null, bundle: null, voice: { url: full.voice.permanent_url, ...full.voice } })
    && has(data.reply, { 'message-id': id }) && data.reply.sender.id === nia.id && has(data.reply.content, { message: text, attachments: [], voice_transcript: null })
    && data.attachments.join() === [`${LINK}/${PRIVATE}.pdf`, `${LINK}/plain`, `${LINK}/clip.mp4`, `${LINK}/note.webm`, full.gif.url].join()
    && data.attachment_details.map((one) => one.kind).join() === 'attachment,attachment,attachment,voice,gif' && data.attachment_details[0].size === 52100 && data.attachment_details[2].width === 1920;
  good('with everything a message can carry', everything, 202, whole);
  good('and read back whole', await get(path('', idOf(everything)), oli), 200, whole);
  allowed('a GIF sent is among the recent ones, of its sender alone', await get('/gifs/recent', nia), 200, (data) => data.items.some((one) => one.provider_id === full.gif.provider_id));
  allowed('and of nobody else', await get('/gifs/recent', oli), 200, (data) => data.items.length === 0);
  good('recent GIFs', await get('/gifs/recent', nia), 200, (data) => data.items[0].url === full.gif.url);
  const long = 'ünï🙂 '.repeat(20_000); // exactly the 100,000 characters a text may have
  const longOne = await send(nia, oli.id, long);
  const tooLong = (error) => error.message.startsWith('This message is too long (over 100,000 characters') && error.message.endsWith('Please send it as a file instead.');
  good('a long one is taken', longOne, 202);
  good('and read back whole', await get(path('', idOf(longOne)), oli), 200, (data) => data.message === long);
  refused('input', 'one character more', await send(nia, oli.id, `${long}x`), 422, 'validation_error', tooLong);
  refused('input', 'one far longer', await send(nia, oli.id, 'x'.repeat(4_000_000)), 413, 'payload_too_large', tooLong);

  const page = await get(at(talk, '/messages?limit=2'), oli);
  good('are listed newest first', page, 200, (data) => data.items.length === 2 && idOf({ data: data.items[0] }) === idOf(longOne) && Boolean(data.next_cursor));
  const codes = page.data.items.map((one) => one['message-id']);
  for (let cursor = page.data.next_cursor; cursor;) {
    const next = await get(at(talk, `/messages?limit=2&cursor=${enc(cursor)}`), oli);
    codes.push(...next.data.items.map((one) => one['message-id']));
    cursor = next.data.next_cursor;
  }
  check('page after page lists each once, and so with each page at another copy', codes.join() === '004,003,002,001,000', codes.join());
  for (const query of ['limit=0', 'limit=101', 'limit=x', 'cursor=nonsense', 'include_bundled_members=maybe']) refused('input', `the list with ${query}`, await get(at(talk, `/messages?${query}`), oli), 422, 'validation_error');
  refused('input', 'one that is not there', await get(path('', 'zz9'), oli), 404, 'not_found');
  refused('input', 'one of an id that is none', await get(path('', 'no%20code'), oli), 422, 'validation_error');
  refused('input', 'to an id in capitals', await send(nia, oli.id.toUpperCase(), words('Hello')), 422, 'validation_error');

  begin('edits');
  const edit = (as, message, more = {}) => call('PATCH', path(), { as, type: 'message.updated', data: { message }, ...more });
  const editKey = randomUUID();
  const second = words('Edited once');
  const edited = await edit(nia, second, { key: editKey });
  good('its sender edits it', edited, 200, (data) => data.message === second && data.history.length === 1 && data.history[0].message === text && Boolean(data.updated_at));
  good('the same edit again is one edit', await edit(nia, second, { key: editKey }), 200, (data) => data.history.length === 1);
  refused('input', 'an edit that is too long', await edit(nia, `${long}x`), 422, 'validation_error', tooLong);
  refused('input', 'another edit with that key', await edit(nia, words('Else'), { key: editKey }), 409, 'conflict');
  good('and a second time', await edit(nia, words('Edited twice')), 200, (data) => data.history.map((one) => one.message).join() === [text, second].join());
  refused('others', 'the other one cannot', await edit(oli, words('Not mine')), 403, 'not_message_sender', (error) => error.details.sender === nia.id);
  refused('input', 'one that is not there', await call('PATCH', path('', 'zz9'), { as: nia, type: 'message.updated', data: { message: 'x' } }), 404, 'not_found');
  const edits = await Promise.all(Array.from({ length: 6 }, (_, n) => edit(nia, words(`At once ${n}`))));
  const after = await get(path(), oli);
  check('six edits at once on both copies are all kept', edits.every((one) => one.status === 200) && after.data.history.length === 8, `${edits.map((one) => one.status).join(' ')}, ${after.data.history?.length} kept`);

  begin('receipts');
  const mark = (as, up_to, type = 'receipts.read', more = {}) => call('POST', at(talk, '/receipts'), { as, type, data: { up_to, ...more } });
  good('one is delivered to a device', await call('POST', path('/receipts'), { as: oli, type: 'receipt', data: { status: 'delivered', device_id: 'phone' } }), 200, (data) => Boolean(data.delivered_at) && data.read_at === null);
  good('and read on another', await call('POST', path('/receipts', '001'), { as: oli, type: 'receipt', data: { status: 'read', device_id: 'laptop' } }), 200, (data) => Boolean(data.read_at) && Boolean(data.delivered_at));
  good('read does not go back to delivered', await call('POST', path('/receipts', '001'), { as: oli, type: 'receipt', data: { status: 'delivered', device_id: 'laptop' } }), 200, (data) => Boolean(data.read_at));
  refused('others', "one's own message takes none", await call('POST', path('/receipts'), { as: nia, type: 'receipt', data: { status: 'read', device_id: 'phone' } }), 422, 'validation_error');
  refused('input', 'one that is not there', await call('POST', path('/receipts', 'zz9'), { as: oli, type: 'receipt', data: { status: 'read', device_id: 'phone' } }), 404, 'not_found');
  good('several are delivered', await mark(oli, '004', 'receipts.delivered'), 200, (data) => data.unread_count === 4 && data.last_read_message_id === '001');
  good('all up to one are read', await mark(oli, '003'), 200, (data) => data.updated === 3 && data.unread_count === 1 && data.last_read_message_id === '003');
  good('again changes nothing', await mark(oli, '003'), 200, (data) => data.updated === 0 && data.unread_count === 1);
  good('the general type names its status', await mark(oli, '004', 'receipts', { status: 'read', device_id: 'phone' }), 200, (data) => data.updated === 1 && data.unread_count === 0);
  allowed('the sender sees it was read', await get(path('', '004'), nia), 200, (data) => Boolean(data.read_at));
  allowed("one's own are passed over", await mark(nia, '004'), 200, (data) => data.updated === 0);
  refused('input', 'the general type without a status', await mark(oli, '004', 'receipts'), 422, 'validation_error');
  refused('input', 'a status that says something else', await mark(oli, '004', 'receipts.read', { status: 'delivered' }), 422, 'validation_error');
  refused('input', 'up to one that is not there', await mark(oli, 'zz9'), [404, 422], ['not_found', 'validation_error']);

  begin('reactions');
  const react = (as, emoji, more = {}, options = {}) => call('PUT', path('/reactions'), { as, type: 'reaction.add', data: { emoji, ...more }, ...options });
  const unreact = (as, emoji) => call('DELETE', path(`/reactions?emoji=${enc(emoji)}`), { as });
  const seen = (data) => (data.reactions ?? []).map((one) => `${one.emoji}${one.count}`).join();
  good('is added', await react(oli, '👍'), 200, (data) => seen(data) === '👍1' && data.reactions[0].accounts[0].id === oli.id && data.history.length === 8);
  good('the same again is one', await react(oli, '👍'), 200, (data) => seen(data) === '👍1');
  good('a second account joins', await react(nia, '👍'), 200, (data) => seen(data) === '👍2');
  good('another beside it', await react(oli, '🇮🇳'), 200, (data) => seen(data) === '👍2,🇮🇳1');
  good('one that replaces the others of the same account', await react(oli, '👋🏽', { replace: true }), 200, (data) => seen(data) === '👍1,👋🏽1');
  allowed("nobody takes off somebody else's", await unreact(oli, '👍'), 200, (data) => seen(data) === '👍1,👋🏽1');
  good('is taken off', await unreact(oli, '👋🏽'), 200, (data) => seen(data) === '👍1');
  refused('input', 'taken off without saying which', await call('DELETE', path('/reactions'), { as: oli }), 422, 'validation_error');
  refused('input', 'an emoji of one’s own that is not there', await react(oli, ':not_there:'), 404, 'not_found');
  refused('input', 'on a message that is not there', await call('PUT', path('/reactions', 'zz9'), { as: oli, type: 'reaction.add', data: { emoji: '👍' } }), 404, 'not_found');
  const many = [...'😀😁😂😃😄😅😆😇😈😉😊😋😌😍😎😏😐😑😒'];
  const lots = await Promise.all(many.map((emoji) => react(oli, emoji)));
  check('nineteen more at once', lots.every((one) => one.status === 200), lots.map((one) => one.status).join(' '));
  refused('input', 'the twenty-first kind', await react(oli, '🚀'), 409, 'reaction_limit');
  good('joining one that is there still works', await react(nia, '😀'), 200);

  begin('pinned messages');
  const pin = (method, as, one = '001', more = {}) => call(method, path('/pin', one), { as, ...more });
  const pinKey = randomUUID();
  good('is pinned', await pin('PUT', oli, '001', { key: pinKey }), 200, (data) => data.pinned === true && Boolean(data.pinned_at));
  good('the same again', await pin('PUT', oli, '001', { key: pinKey }), 200, (data) => data.pinned === true);
  refused('input', 'another message with that key', await pin('PUT', oli, '002', { key: pinKey }), 409, 'conflict');
  await pin('PUT', nia, '003');
  good('everybody lists them, the newest pin first', await get(at(talk, '/pinned-messages'), nia), 200, (data) => data.items.map((one) => one['message-id']).join() === '003,001');
  const onePin = await get(at(talk, '/pinned-messages?limit=1'), nia);
  good('page after page', await get(at(talk, `/pinned-messages?limit=1&cursor=${enc(onePin.data.next_cursor)}`), nia), 200, (data) => data.items.map((one) => one['message-id']).join() === '001');
  for (const query of ['limit=0', 'limit=x', 'cursor=nonsense']) refused('input', `the list with ${query}`, await get(at(talk, `/pinned-messages?${query}`), nia), 422, 'validation_error');
  allowed('the other one may unpin it', await pin('DELETE', nia, '001'), 200, (data) => !data.pinned);
  await pin('PUT', oli, '002');
  good('who pinned one takes it off', await pin('DELETE', oli, '002'), 200, (data) => data['message-id'] === '002' && !data.pinned);
  good('and it is gone from the list', await get(at(talk, '/pinned-messages'), oli), 200, (data) => data.items.map((one) => one['message-id']).join() === '003');
  for (const method of ['PUT', 'DELETE']) refused('input', `${method} a pin on one that is not there`, await pin(method, oli, 'zz9'), 404, 'not_found');

  begin('search and files');
  const word = `needle${short()}`;
  await send(nia, oli.id, `${word} ${PRIVATE} 100%_sure \\ back`);
  const find = (as, q, more = '') => get(`/search?q=${enc(q)}${more}`, as);
  good('finds a word', await find(oli, word), 200, (data) => data.items.length === 1 && data.items[0].message.startsWith(word));
  good('in any case, in one conversation', await find(oli, word.toUpperCase(), `&conversation=${enc(talk)}`), 200, (data) => data.items.length === 1);
  good('finds the name of a file', await find(oli, 'report.pdf'), 200, (data) => data.items.some((one) => one['message-id'] === idOf(everything)));
  for (const q of ['100%_sure', '%_sure', '\\ back', 'sure \\', '\\']) good(`takes ${q} as it is written`, await find(oli, `${q}`, `&conversation=${enc(talk)}`), 200, (data) => data.items.length === 1);
  good('a percent sign is no joker', await find(oli, `${word}%sure`), 200, (data) => data.items.length === 0);
  allowed('a stranger finds nothing', await find(cyd, word), 200, (data) => data.items.length === 0);
  refused('others', 'nor in a conversation that is not theirs', await find(cyd, word, `&conversation=${enc(talk)}`), 404, 'not_found');
  for (const [name, query] of [['no word', ''], ['an empty word', 'q='], ['201 characters', `q=${'x'.repeat(201)}`], ['a control character', 'q=a%00b'], ['an empty conversation', 'q=a&conversation='], ['a limit of 0', 'q=a&limit=0'], ['a cursor that is none', 'q=a&cursor=nonsense']]) refused('input', `search with ${name}`, await get(`/search?${query}`, oli), 422, 'validation_error');
  const files = async (kind) => (await get(at(talk, `/media?kind=${kind}`), oli)).data.items.map((one) => one['message-id']);
  good('files are listed', await get(at(talk, '/media'), oli), 200, (data) => data.items.some((one) => one['message-id'] === idOf(everything)) && data.items.every((one) => one['message-id'] !== '001'));
  check('by kind', (await files('audio')).join() === idOf(everything) && (await files('files')).includes(idOf(everything)) && Array.isArray(await files('links')));
  for (const query of ['kind=films', 'limit=0', 'cursor=nonsense']) refused('input', `files with ${query}`, await get(at(talk, `/media?${query}`), oli), 422, 'validation_error');

  begin('drafts');
  const draft = (as, data, version, more = {}) => call('PUT', at(talk, '/draft'), { as, type: 'put_draft', data, headers: version === undefined ? {} : { 'if-match': version }, key: null, ...more });
  refused('input', 'there is none at first', await get(at(talk, '/draft'), nia), 404, 'not_found');
  const thought = { message_content: words('A thought'), metadata: { from: 'phone' }, attachments: [`${LINK}/a`], reply_to_message_id: undefined };
  const saved = await draft(nia, thought);
  good('is saved', saved, 200, (data) => data.version === 1 && data.message_content === thought.message_content && data.member_id === nia.id && data.metadata.from === 'phone');
  good('and read on another device, at the other copy', await get(at(talk, '/draft'), nia, { on: 1 - saved.copy }), 200, (data) => data.version === 1 && data.message_content === thought.message_content);
  good('the conversation names its version', await get(at(talk), nia), 200, (data) => data.draft_version === 1);
  refused('others', 'the other one does not see it', await get(at(talk, '/draft'), oli), 404, 'not_found');
  allowed('nor that there is one', await get(at(talk), oli), 200, (data) => data.draft_version === null);
  good('is saved over', await draft(nia, { message_content: words('Another') }, '1'), 200, (data) => data.version === 2);
  const stale = await draft(nia, { message_content: words('Late') }, '"1"');
  good('a late save is refused with what is there', stale, 409, (data, answer) => data.error.code === 'draft_conflict' && Boolean(data.error.hint) && data.version === 2 && data.message_content.startsWith('Another') && answer.copy !== undefined);
  refused('input', 'one that is too long', await draft(nia, { message_content: `${long}x` }, '2'), 422, 'validation_error', tooLong);
  refused('input', 'a version that is none', await draft(nia, thought, 'two'), 422, 'validation_error');
  const race = await Promise.all([0, 1].map((on) => draft(nia, { message_content: words(`Copy ${on}`) }, '2', { on })));
  check('saved on both copies at once, one wins', race.map((one) => one.status).sort().join() === '200,409', race.map((one) => one.status).join());
  allowed("a draft of the other one is its own", await draft(oli, { message_content: words('Mine') }), 200, (data) => data.version === 1);
  allowed('and hers stays', await get(at(talk, '/draft'), nia), 200, (data) => data.version === 3);
  good('is discarded', await call('DELETE', at(talk, '/draft'), { as: nia }), 204);
  refused('input', 'and then it is gone', await get(at(talk, '/draft'), nia), 404, 'not_found');
  allowed("without the other one's", await get(at(talk, '/draft'), oli), 200, (data) => data.version === 1);
  refused('input', 'a save over one that is gone', await draft(nia, thought, '3'), 409, 'conflict');
  const last = { message_content: words('Sent as drafted') };
  await draft(nia, last);
  await send(nia, oli.id, last.message_content);
  refused('input', 'sending it clears it', await get(at(talk, '/draft'), nia), 404, 'not_found');
  refused('input', 'a query field that is not there', await get(at(talk, '/draft?other=1'), nia), 422, 'validation_error');
  refused('input', 'nothing to discard in a conversation that is not there', await call('DELETE', at('c:nobody-is-this', '/draft'), { as: nia }), 404, ['not_found', 'account_not_found']);

  begin('deletions');
  const remove = (as, one = id, more = {}) => call('DELETE', path(more.query ?? '', one), { as, ...more });
  refused('others', 'the other one cannot', await remove(oli), 403, 'not_message_sender', (error) => error.details.sender === nia.id);
  refused('others', 'nor in the name of somebody', await call('DELETE', path(`?for=${enc(nia.id)}`), { as: oli }), 403, 'not_custodian');
  const removeKey = randomUUID();
  const empty = (data) => Boolean(data.deleted_at) && !data.message && data.attachments.length === 0 && data.attachment_details.length === 0 && data.history.length === 0 && data.reactions === undefined && data.voice === null && data.gif === null && JSON.stringify(data.metadata) === '{}';
  good('its sender deletes it', await remove(nia, id, { key: removeKey }), 200, empty);
  good('the same request again', await remove(nia, id, { key: removeKey }), 200, empty);
  refused('input', 'a second time', await remove(nia), 409, 'conflict');
  allowed('nothing of it is left for the other one', await get(path(), oli), 200, empty);
  good('nor in the reply that quoted it', await get(path('', idOf(everything)), oli), 200, (data) => has(data.reply, { 'message-id': id, content: null }));
  good('nor in the search', await find(oli, text), 200, (data) => data.items.length === 0);
  refused('input', 'it cannot be edited', await edit(nia, words('Back')), 409, 'conflict');
  refused('input', 'nor reacted to', await react(oli, '👍'), 409, 'conflict');
  refused('input', 'nor listened to', await get(path('/speech'), oli), 410, 'message_deleted');
  refused('input', 'one that is not there', await remove(nia, 'zz9'), 404, 'not_found');
  await remove(nia, idOf(everything));
  good('a deleted file is not listed', await get(at(talk, '/media'), oli), 200, (data) => data.items.every((one) => one['message-id'] !== idOf(everything)));
  good('a deleted pin is not listed', await get(at(talk, '/pinned-messages'), oli), 200, (data) => data.items.length === 0);

  begin('fields given as lists');
  // After the rest, because a message that is taken after all would shift the codes above.
  const listed = (data) => call('POST', at(talk, '/messages'), { as: nia, type: 'message.create', data });
  refused('input', 'speech given as a list', await listed({ speech: [words('Hi')] }), 422, 'validation_error');
  refused('input', 'a GIF given as a list', await listed({ gif: [full.gif.provider_id, full.gif.url] }), 422, 'validation_error');

  begin('apps that act for somebody');
  const proof = await proofFor(nia.id, SCOPES);
  const byApp = await send(proof, oli.id, words('By an app'));
  good('an app sends, and it says so', byApp, 202, (data) => data.via_app === 'interface' && data.sender.id === nia.id);
  const appPath = (rest = '') => path(rest, idOf(byApp));
  for (const [name, method, where, type, data] of [
    ['lists conversations', 'GET', '/conversations'], ['reads one', 'GET', at(talk)], ['reads messages', 'GET', at(talk, '/messages')], ['follows the feed', 'GET', '/sync?include=conversations'],
    ['searches', 'GET', '/search?q=app'], ['edits', 'PATCH', appPath(), 'message.updated', { message: words('Edited by an app') }], ['reacts', 'PUT', appPath('/reactions'), 'reaction.add', { emoji: '👍' }],
    ['pins', 'PUT', appPath('/pin')], ['marks as read', 'POST', at(talk, '/receipts'), 'receipts.read', { up_to: '000' }], ['drafts', 'PUT', at(talk, '/draft'), 'put_draft', { message_content: words('By an app') }],
    ['reads the draft', 'GET', at(talk, '/draft')], ['deletes', 'DELETE', appPath()],
  ]) good(`an app ${name}`, await call(method, where, { as: proof, type, data }), 200);
  const other = await proofFor(cyd.id, SCOPES);
  refused('others', "an app of somebody else reads nothing here", await get(at(talk, '/messages'), other), 404, 'not_found');
  refused('app', 'an app is no custodian', await get(`/conversations?for=${lab.id}`, await proofFor(ada.id, SCOPES)), 403, 'proof_not_accepted');
  refused('app', 'conversation events need their own scope', await get('/sync?include=conversations', await proofFor(nia.id, ['dm.messages.read'])), 403, 'proof_scope_missing');
  return { nia, oli, talk };
}

export async function silicons(s) {
  const { ada, ben, cyd } = s;
  begin('bundles');
  // A Silicon of Ada's that Ben talks to: Ada reads along and may do no more.
  const bot = await fresh('bot', { kind: 'silicon', custodian: ada });
  const own = await get('/conversations', bot);
  good('a Silicon has its custodian from the start', own, 200, (data) => data.items.length === 1 && data.items[0].participants.some((one) => one.id === ada.id));
  const talk = (await send(ben, bot.id, words('Hello bot'))).data.conversation_id;
  const parts = [];
  for (const n of [1, 2, 3]) parts.push(idOf(await send(bot, ben.id, words(`Part ${n}`))));
  const key = randomUUID();
  const fold = (as, message_ids, more = {}, where = talk) => call('POST', at(where, '/bundles'), { as, type: 'create_bundle', data: { message_ids, display_message: { message: words('In short') } }, ...more });
  const data = { message_ids: parts.slice(0, 2), display_message: { message: words('In short') } };
  const folded = await call('POST', at(talk, '/bundles'), { as: bot, type: 'create_bundle', data, key });
  good('messages are folded', folded, 201, (bundle) => bundle.id === '001' && bundle.original_message_ids.join() === parts.slice(0, 2).join() && bundle.display_message.message === data.display_message.message && bundle.created_by.id === bot.id);
  good('the same again', await call('POST', at(talk, '/bundles'), { as: bot, type: 'create_bundle', data, key }), 201, (bundle) => bundle.id === folded.data.id);
  refused('input', 'another with that key', await fold(bot, [parts[2]], { key }), 409, 'conflict');
  refused('input', 'one shown as a text that is too long', await call('POST', at(talk, '/bundles'), { as: bot, type: 'create_bundle', data: { message_ids: [parts[2]], display_message: { message: 'x'.repeat(100_001) } } }), 422, 'validation_error');
  refused('input', 'one that is folded already', await fold(bot, [parts[0]]), 409, 'conflict');
  refused('input', 'one that is not there', await fold(bot, ['zz9']), [404, 422], ['not_found', 'validation_error']);
  refused('others', 'a Carbon does not fold', await fold(ben, ['000']), 403, 'silicon_only');
  good('is read whole', await get(at(talk, `/bundles/${folded.data.id}`), ben), 200, (bundle) => bundle.original_messages.length === 2 && bundle.original_messages.every((one) => one.message.startsWith('Part')));
  refused('input', 'one that is not there', await get(at(talk, '/bundles/zz9'), ben), 404, 'not_found');
  good('the list shows what they were folded into', await get(at(talk, '/messages'), ben), 200, (page) => page.items.length === 3 && page.items.some((one) => one.bundle?.role === 'display') && !page.items.some((one) => parts.slice(0, 2).includes(one['message-id'])));
  good('and all of them when asked', await get(at(talk, '/messages?include_bundled_members=true'), ben), 200, (page) => page.items.length === 5);
  good('they do not count as unread', await get(at(talk), ben), 200, (one) => one.unread_count === 2);

  begin('custodians');
  await call('PUT', at(talk, '/draft'), { as: bot, type: 'put_draft', data: { message_content: words('Bot thinks') } });
  const as = `?for=${enc(bot.id)}`;
  allowed("reads its Silicon's list", await get(`/conversations${as}`, ada), 200, (page) => page.items.some((one) => one.id === talk && one.unread_count === 1 && one.draft_version === 1));
  allowed('not among its own', await get('/conversations?limit=100', ada), 200, (page) => page.items.every((one) => one.id !== talk));
  allowed('reads a conversation', await get(at(talk, as), ada), 200, (one) => one.id === talk && one.unread_count === 1 && one.draft_version === 1);
  for (const [name, rest] of [['the conversation', ''], ['its messages', '/messages'], ['a message', `/messages/${parts[2]}`], ['its files', '/media'], ['its pins', '/pinned-messages'], ['a bundle', `/bundles/${folded.data.id}`]]) allowed(`reads ${name}`, await get(at(talk, rest), ada), 200);
  allowed('reads the draft', await get(at(talk, `/draft${as}`), ada), 200, (one) => one.message_content.startsWith('Bot thinks') && one.member_id === bot.id);
  allowed('listens', await get(at(talk, `/messages/${parts[2]}/speech`), ada), 200, (_, answer) => answer.bytes.subarray(0, 4).toString() === 'RIFF');
  const message = (rest = '') => at(talk, `/messages/${parts[2]}${rest}`);
  for (const [method, where, type, body] of [
    ['POST', at(talk, '/messages'), 'message.create', { message: words('As the bot') }], ['PATCH', message(), 'message.updated', { message: words('As the bot') }],
    ['PUT', message('/reactions'), 'reaction.add', { emoji: '👍' }], ['PUT', message('/pin')], ['PUT', at(talk, '/pin')], ['PUT', at(talk, '/draft'), 'put_draft', { message_content: 'x' }],
    ['PUT', at(talk, `/draft${as}`), 'put_draft', { message_content: 'x' }], ['DELETE', at(talk, '/draft')], ['POST', message('/receipts'), 'receipt', { status: 'read', device_id: 'phone' }],
  ]) refused('others', `may not ${method} ${where.replace(enc(talk), '{}').replace(parts[2], '{}').replace(enc(bot.id), '{}')}`, await call(method, where, { as: ada, type, data: body }), 403, 'custodian_read_only');
  refused('others', 'may not mark as read', await call('POST', at(talk, '/receipts'), { as: ada, type: 'receipts.read', data: { up_to: parts[2] } }), 403, 'read_only_view');
  refused('others', 'may not mark as read in its name', await call('POST', at(talk, `/receipts${as}`), { as: ada, type: 'receipts.read', data: { up_to: parts[2] } }), 403, 'read_only_view');
  refused('others', 'may not write by address', await call('POST', '/messages', { as: ada, type: 'message.create', data: { recipient_id: talk, message: words('As the bot') } }), 403, 'custodian_read_only');
  refused('others', 'may not write as its Silicon', await call('POST', '/messages', { as: ada, type: 'message.create', data: { recipient_id: ben.id, sender_id: bot.id, message: words('As the bot') } }), 403, 'sender_mismatch');
  refused('others', 'may not fold as its Silicon', await fold(ada, [parts[2]]), 403, ['custodian_read_only', 'silicon_only']);
  await call('PUT', message('/reactions'), { as: ben, type: 'reaction.add', data: { emoji: '👍' } });
  await call('PUT', message('/pin'), { as: ben });
  for (const [name, where] of [['reaction', message(`/reactions?emoji=${enc('👍')}`)], ['pin', message('/pin')]]) refused('others', `may not take off a ${name}`, await call('DELETE', where, { as: ada }), [403, 404], ['custodian_read_only', 'not_found', 'read_only_view']);
  await call('PUT', at(talk, '/pin'), { as: bot });
  allowed('has no pin of its own to take off here', await call('DELETE', at(talk, '/pin'), { as: ada }), 200, (one) => !one.pinned);
  allowed("and its Silicon's stays", await get('/conversations?pinned=true', bot), 200, (page) => page.items.some((one) => one.id === talk));
  allowed('and all is as it was', await get(message(), ben), 200, (one) => one.reactions[0].count === 1 && one.pinned === true);
  allowed('the draft too', await get(at(talk, '/draft'), bot), 200, (one) => one.version === 1);
  allowed('and the unread messages', await get(at(talk), bot), 200, (one) => one.unread_count === 1);
  for (const where of [`/conversations${as}`, at(talk, as), at(talk, `/draft${as}`), `/invitations${as}`]) refused('others', `nobody else reads ${where.replace(enc(talk), '{}').replace(enc(bot.id), '{}')}`, await get(where, ben), 403, 'not_custodian');
  refused('others', 'not even a Carbon one looks after nothing of', await get(`/conversations?for=${enc(ben.id)}`, ada), 403, 'not_custodian');
  refused('others', "may not delete the other's message", await call('DELETE', at(talk, `/messages/000${as}`), { as: ada }), 403, 'not_message_sender');
  refused('others', 'nor without saying for whom', await call('DELETE', at(talk, '/messages/000'), { as: ada }), 403, 'not_message_sender');
  allowed("may delete its Silicon's", await call('DELETE', at(talk, `/messages/${parts[2]}${as}`), { as: ada }), 200, (one) => Boolean(one.deleted_at) && one.sender.id === bot.id);
  refused('others', 'a stranger with the address sees nothing', await get(at(talk, '/messages'), cyd), 404, 'not_found');
  const twin = await fresh('twin', { kind: 'silicon', custodian: ada });
  await get('/me', twin);
  refused('others', 'another Silicon of the same custodian sees nothing', await get(at(talk, '/messages'), twin), 404, 'not_found');
  good('one intent of a Silicon writes to another', await send(twin, `plans@${bot.id}`, words('To your plans'), { sender_id: `notes@${twin.id}` }), 202, (one) => one.routed_to === `plans@${bot.id}` && one.recipient_id === `plans@${bot.id}`);
  return { bot, talk };
}
