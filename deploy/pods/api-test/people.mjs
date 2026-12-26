// Accounts, what is public, address books, requests to chat, allow-lists, voices, reports and invitations to chat.
import { randomUUID } from 'node:crypto';
import { PRIVATE, allowed, at, begin, call, check, control, documentedRoutes, enc, excuse, fresh, get, good, proofFor, refused, renders, routerRoutes, send, SCOPES, short, until, words } from './lib.mjs';
import { tooLarge } from './matrix.mjs';

export async function open() {
  begin('public');
  for (const [path, word] of [['/healthz', 'running'], ['/readyz', 'ready']]) {
    for (const on of [0, 1]) good(`${path} at copy ${on + 1}`, await call('GET', path, { on }), 200, (_, answer) => answer.json.status === word);
    const worker = await fetch(`http://worker:8080${path}`);
    check(`${path} of the worker`, worker.status === 200 && (await worker.json()).status === word);
  }
  good('/live', await call('GET', '/live'), 204, (_, answer) => answer.bytes.length === 0);
  good('/ready names its listeners', await call('GET', '/ready'), 204, (_, answer) => answer.headers.has('x-dm-listeners'));
  good('accounts says how to sign in', await call('GET', '/accounts'), 200, (data) => data.app_id === 'dm' && data.accounts_url === 'http://neighbours.localhost:9001' && data.contract_version === 4 && SCOPES.every((scope) => data.proof_scopes.includes(scope)) && data.speech.enabled === true);
  good('contracts serves version 4', await call('GET', '/contracts'), 200, (data) => data.compatibility[0].http === 4 && data.features.reach.anyone_may_start === true && data.features.chat_invitations.per_hour === 20);
  good('voices lists the catalog', await call('GET', '/voices'), 200, (data) => data.items.map((voice) => voice.key).join() === 'mark,brittney,jamal,jessa,hope' && data.items.every((voice) => voice.name && voice.description && voice.voice_id) && data.enabled && Boolean(data.default_rule));
  good('the guide for interfaces', await call('GET', '/interface-guide'), 200, (_, answer) => /markdown/.test(answer.headers.get('content-type')) && answer.bytes.toString().includes('# '));
  good('the contract, with every route', await call('GET', '/openapi.yaml'), 200, (_, answer) => /yaml/.test(answer.headers.get('content-type')) && routerRoutes().every((route) => documentedRoutes(answer.bytes.toString()).includes(route)));
  for (const path of ['/ws', '/ws/shared']) {
    const answer = await call('GET', path);
    good(`${path} says where updates went`, answer, 410, () => answer.error.code === 'delivery_moved' && /sync/.test(answer.error.message));
  }
}

export async function people(s) {
  const { ada, ben, cyd, lab } = s;
  begin('accounts');
  good('me, a Carbon', await get('/me', ada), 200, (data) => data.account.id === ada.id && data.account.uuid === ada.uuid && data.account.type === 'carbon' && data.custodian === null && data.custodian_of.some((one) => one.id === lab.id) && data.via_app === null);
  good('me, a Silicon with its custodian', await get('/me', lab), 200, (data) => data.account.id === lab.id && data.account.type === 'silicon' && data.custodian.id === ada.id && data.custodian_of.length === 0 && ['mark', 'brittney', 'jamal', 'jessa', 'hope'].includes(data.speech.voice.key));
  allowed('me shows each account itself alone', await get('/me', cyd), 200, (data) => data.account.id === cyd.id && data.custodian_of.length === 0);
  good('delivery goes through Ting', await until(() => get('/delivery', ada), (answer) => answer.data?.enrolled), 200, (data) => data.transport === 'ting' && data.enrolled === true && data.sync_path === '/api/v1/sync');
  excuse(['others'], 'says nothing of anybody else', 'GET /delivery', 'GET /gifs/trending', 'GET /gifs/search', 'POST /reports', 'POST /speech/transcriptions');

  begin('contacts');
  const [eve, fay] = [await fresh('eve'), await fresh('fay')];
  const name = words('Eve');
  good('a contact is saved', await call('POST', '/contacts', { as: ada, type: 'contact.save', data: { id: eve.id, name, trust: 120, note: words('Note') } }), 200, (data, answer) => answer.type === 'contact.save' && data.uuid === eve.uuid && data.name === name && data.trust === 120);
  good('and listed', await get('/contacts?q=eve&limit=10&offset=0', ada), 200, (data) => data.items.some((one) => one.uuid === eve.uuid && one.name === name) && data.total >= 1);
  good('and read', await get(`/contacts/${enc(eve.id)}`, ada), 200, (data) => data.name === name);
  allowed("another account's list is its own", await get('/contacts', cyd), 200, (data) => data.items.length === 0);
  refused('others', "somebody else's contact is not found", await get(`/contacts/${enc(eve.id)}`, cyd), 404, 'not_found');
  refused('others', "somebody else's contact cannot be changed", await call('PUT', `/contacts/${enc(eve.id)}`, { as: cyd, type: 'contact.update', data: { name: 'Mine' } }), 404, 'not_found');
  refused('others', "somebody else's contact cannot be removed", await call('DELETE', `/contacts/${enc(eve.id)}`, { as: cyd }), 404, 'not_found');
  allowed('somebody else saves the same one for themselves', await call('POST', '/contacts', { as: fay, type: 'contact.save', data: { id: eve.id, name: words('My Eve') } }), 200, (data) => data.name.startsWith('My Eve'));
  allowed('which changes nothing here', await get(`/contacts/${enc(eve.id)}`, ada), 200, (data) => data.name === name);
  const renamed = words('Eve again');
  good('a contact is changed', await call('PUT', `/contacts/${enc(eve.id)}`, { as: ada, type: 'contact.update', data: { id: eve.id, name: renamed } }), 200, (data, answer) => answer.type === 'contact.update' && data.name === renamed);
  refused('input', 'a contact nobody is', await call('POST', '/contacts', { as: ada, type: 'contact.save', data: { id: 'c:nobody-is-this' } }), 404, 'not_found');
  refused('input', 'a contact that is not saved', await get(`/contacts/${enc(fay.id)}`, ada), 404, 'not_found');
  refused('input', 'a limit that is no number', await get('/contacts?limit=many', ada), 422, 'validation_error');
  good('people finds a contact by its name', await get(`/people?q=${enc('eve again')}`, ada), 200, (data) => data.items.some((one) => one.uuid === eve.uuid && one.display_name === renamed));
  good('people finds who one talks to', await get('/people?q=ben&limit=5', ada), 200, (data) => data.items.some((one) => one.id === ben.id) && data.items.length <= 5);
  allowed('people shows a stranger nobody', await get('/people', cyd), 200, (data) => data.items.length === 0);
  refused('input', 'people with a limit that is no number', await get('/people?limit=x', ada), 422, 'validation_error');
  refused('input', 'people with a very long word', await get(`/people?q=${'x'.repeat(255)}`, ada), 422, 'validation_error');
  good('lookup names a contact as one saved it', await get(`/people/lookup?q=${enc(eve.id)}`, ada), 200, (data) => data.uuid === eve.uuid && data.id === eve.id && data.display_name === renamed);
  allowed('lookup names it as it is to others', await get(`/people/lookup?q=${enc(eve.id)}`, cyd), 200, (data) => data.uuid === eve.uuid && data.display_name === eve.display_name && data.trust === undefined);
  refused('input', 'lookup of nothing', await get('/people/lookup', ada), 422, 'validation_error');
  refused('input', 'lookup of a word', await get('/people/lookup?q=eve', ada), 404, 'not_found');
  refused('input', 'lookup of nobody', await get('/people/lookup?q=c:nobody-is-this', ada), 404, 'not_found');
  good('a contact is removed', await call('DELETE', `/contacts/${enc(eve.id)}`, { as: ada }), 200, (data) => data.deleted === true);
  refused('input', 'and then it is gone', await call('DELETE', `/contacts/${enc(eve.id)}`, { as: ada }), 404, 'not_found');

  const png = Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==', 'base64');
  const form = (bytes) => ({ body: Buffer.concat([Buffer.from('--edge\r\ncontent-disposition: form-data; name="file"; filename="a.png"\r\ncontent-type: image/png\r\n\r\n'), bytes, Buffer.from('\r\n--edge--\r\n')]), headers: { 'content-type': 'multipart/form-data; boundary=edge' } });
  const photo = await call('POST', '/contact-photos', { as: ada, ...form(png) });
  good('a photo is taken', photo, 200, (data) => /^[0-9a-f-]{36}$/.test(data.id) && data.url === `/api/v1/contact-photos/${data.id}`);
  good('and shown', await call('GET', photo.data.url, { as: ada }), 200, (_, answer) => answer.bytes.includes(png) && answer.headers.get('content-type') === 'image/png' && answer.headers.get('x-content-type-options') === 'nosniff' && /private/.test(answer.headers.get('cache-control')));
  refused('input', 'a photo that is no form', await call('POST', '/contact-photos', { as: ada, body: png, headers: { 'content-type': 'image/png' } }), 422, 'validation_error');
  refused('input', 'a photo of an id that is none', await get('/contact-photos/none', ada), 422, 'validation_error');
  refused('input', 'a photo that is not there', await get(`/contact-photos/${randomUUID()}`, ada), 404, 'not_found');
  const big = await call('POST', '/contact-photos', { as: ada, ...form(Buffer.alloc(6 * 1024 * 1024)) });
  refused('input', 'a photo of six megabytes', big, 413, ['payload_too_large', 'http_error']);
  excuse(['others'], 'whose photo it is, Silicon Contacts decides; the stand-in does not', 'GET /contact-photos/{photo_id}', 'POST /contact-photos');

  begin('requests to chat');
  const [gus, hal] = [await fresh('gus'), await fresh('hal')];
  const only = (as, contacts_only) => call('PUT', '/direct-settings', { as, type: 'direct_settings', data: { contacts_only } });
  good('contacts only is off at first', await get('/direct-settings', eve), 200, (data) => data.contacts_only === false);
  good('and turned on', await only(eve, true), 200, (data) => data.contacts_only === true);
  good('and read', await get('/direct-settings', eve), 200, (data) => data.contacts_only === true);
  allowed("it is each account's own", await get('/direct-settings', fay), 200, (data) => data.contacts_only === false);
  allowed("nobody sets it for somebody else", await only(fay, false), 200);
  allowed("and hers stays", await get('/direct-settings', eve), 200, (data) => data.contacts_only === true);
  refused('others', 'a stranger only asks to chat', await send(fay, eve.id, words('Knock')), 409, 'chat_request_pending');
  refused('others', 'and asks once, however often', await call('POST', '/conversations', { as: fay, type: 'create_conversation', data: { participant_ids: [eve.id] } }), 409, 'chat_request_pending');
  refused('others', 'another one asks', await send(gus, eve.id, words('Knock')), 409, 'chat_request_pending');
  const asked = await get('/chat-requests', eve);
  good('both requests are listed', asked, 200, (data) => data.items.length === 2 && data.items.every((one) => one.id && one.created_at && one.sender.type === 'carbon') && [fay.id, gus.id].every((id) => data.items.some((one) => one.sender.id === id)));
  good('and nothing was delivered', await get('/conversations', eve), 200, (data) => data.items.length === 0);
  allowed('nobody else sees them', await get('/chat-requests', fay), 200, (data) => data.items.length === 0);
  const request = (from) => asked.data.items.find((one) => one.sender.id === from.id).id;
  const answer = (as, id, accept) => call('PUT', `/chat-requests/${id}`, { as, type: 'chat_request.answer', data: { accept } });
  refused('others', 'the one who asks cannot answer', await answer(fay, request(fay), true), 404, 'not_found');
  refused('others', 'and nobody else', await answer(cyd, request(fay), true), 404, 'not_found');
  refused('input', 'a request that is not there', await answer(eve, randomUUID(), true), 404, 'not_found');
  const yes = await answer(eve, request(fay), true);
  good('one is accepted', yes, 200, (data) => data.status === 'accepted' && Boolean(data.conversation_id));
  good('accepted again it is the same', await answer(eve, request(fay), true), 200, (data) => data.conversation_id === yes.data.conversation_id);
  refused('input', 'it cannot be declined then', await answer(eve, request(fay), false), 404, 'not_found');
  good('and the messages arrive', await send(fay, eve.id, words('Hello at last')), 202);
  good('the other is declined', await answer(eve, request(gus), false), 200, (data) => data.status === 'declined' && data.conversation_id === undefined);
  refused('others', 'who still cannot write', await send(gus, eve.id, words('Again')), 409, 'chat_request_pending');
  good('no request waits any more', await get('/chat-requests', eve), 200, (data) => data.items.length === 0);
  await call('POST', '/contacts', { as: eve, type: 'contact.save', data: { id: hal.id } });
  good('a saved contact writes at once', await send(hal, eve.id, words('Hi, it is me')), 202);

  begin('allow-lists');
  const list = (method, as, account_ids, query = `?for=${lab.id}`) => call(method, `/allow-list${query}`, { as, ...(method !== 'GET' && { type: method === 'POST' ? 'allow_list_add' : 'allow_list_remove', data: { account_ids } }) });
  good('the custodian adds to it', await list('POST', ada, [ben.id, cyd.id]), 200, (data) => data.silicon.id === lab.id && data.items.length === 2);
  good('the Silicon reads it', await list('GET', lab, null, ''), 200, (data) => data.items.some((one) => one.account.id === ben.id && one.added_by.id === ada.id && one.added_at));
  good('and takes one out', await list('DELETE', lab, [cyd.id], ''), 200, (data) => data.items.length === 1);
  for (const method of ['GET', 'POST', 'DELETE']) {
    refused('others', `${method} for a Silicon of somebody else`, await list(method, ben, [ben.id]), 403, 'not_custodian');
    refused('others', `${method} of a Carbon`, await list(method, ada, [ben.id], ''), 403, 'carbon_has_no_allow_list');
  }
  refused('input', 'the Silicon itself', await list('POST', ada, [lab.id]), 422, 'validation_error');
  refused('input', 'nobody', await list('POST', ada, ['c:nobody-is-this']), 404, 'account_not_found');
  refused('input', 'a query field that is not there', await list('GET', ada, null, '?silicon=si:lab'), 422, 'validation_error');
  refused('input', 'for nobody', await list('GET', ada, null, '?for=si:nobody-is-this'), 404, 'account_not_found');
  await list('DELETE', ada, [ben.id]);

  begin('voices');
  const voice = (as, key, more = {}) => call('PUT', `/voices/${lab.id}`, { as, type: 'voice.set', data: { voice: key }, ...more });
  good('a voice nobody chose', await get(`/voices/${ben.id}`, ben), 200, (data) => data.chosen === false && data.can_change === true && data.account.id === ben.id);
  good('the custodian chooses one', await voice(ada, 'jamal'), 200, (data) => data.voice.key === 'jamal' && data.chosen && data.chosen_by.id === ada.id && data.can_change);
  allowed('others see it', await get(`/voices/${lab.id}`, ben), 200, (data) => data.voice.key === 'jamal' && data.can_change === false);
  refused('others', 'and cannot change it', await voice(ben, 'mark'), 403, 'voice_change_forbidden');
  refused('others', 'nor take it back', await call('DELETE', `/voices/${lab.id}`, { as: ben }), 403, 'voice_change_forbidden');
  refused('others', "a Silicon cannot change its custodian's", await call('PUT', `/voices/${ada.id}`, { as: lab, type: 'voice.set', data: { voice: 'mark' } }), 403, 'voice_change_forbidden');
  refused('input', 'a voice that is not there', await voice(ada, 'robot'), 422, 'voice_not_found', (error) => error.details.voices.length === 5);
  const key = randomUUID();
  good('the Silicon chooses one', await voice(lab, 'hope', { key }), 200, (data) => data.voice.key === 'hope' && data.chosen_by.id === lab.id);
  good('the same change again', await voice(lab, 'hope', { key }), 200, (data) => data.voice.key === 'hope');
  refused('input', 'another change with that key', await voice(lab, 'mark', { key }), 409, 'conflict');
  good('back to the default', await call('DELETE', `/voices/${lab.id}`, { as: ada }), 200, (data) => data.chosen === false && data.chosen_by === null);
  for (const method of ['GET', 'DELETE']) {
    refused('input', `${method} the voice of nobody`, await call(method, '/voices/c:nobody-is-this', { as: ada }), 404, 'account_not_found');
    refused('input', `${method} the voice of an id that is none`, await call(method, '/voices/c:B!', { as: ada }), 422, 'validation_error');
  }

  begin('reports');
  const report = { message: words('It hung for a minute'), client_version: 'dm 0.17.1', pr: 'https://github.com/teamofsilicons/silicon-dm/pull/17' };
  const reportKey = randomUUID();
  const file = (data, more = {}) => call('POST', '/reports', { as: fay, type: 'report', data, ...more });
  const filed = await file(report, { key: reportKey });
  good('a report is taken', filed, 202, (data) => /^[0-9a-f-]{36}$/.test(data.id) && data.submitted === true && data.notification === 'queued');
  good('the same one again is the same', await file(report, { key: reportKey }), 202, (data) => data.id === filed.data.id);
  refused('input', 'another one with that key', await file({ ...report, message: words('Else') }, { key: reportKey }), 409, 'conflict');
  const mails = await until(async () => (await control('GET', 'log')).log.filter((entry) => entry.op === 'mail' && entry.key === filed.data.id), (found) => found.length > 0, 20);
  check('the worker mails it once', mails.length === 1, `${mails.length} mails`);
  refused('input', 'a report larger than 64 KiB', await file({ ...report, message: 'x'.repeat(70_000) }), 413, 'payload_too_large');
  const large = await tooLarge('/reports', fay, 2 * 1024 * 1024);
  check('a much larger one is refused before it is all sent', large.status === 413 || large.sent < 2 * 1024 * 1024, JSON.stringify(large));

  begin('invitations to chat');
  const [ivy, jon] = [await fresh('ivy'), await fresh('jon')];
  const invite = (as, data, more = {}) => call('POST', '/chat-invitations', { as, type: 'chat_invitation.create', data, ...more });
  const reply = (as, id, how, more = {}) => call('POST', `/chat-invitations/${id}/${how}`, { as, type: `chat_invitation.${how}`, data: {}, ...more });
  const inviteKey = randomUUID();
  const byId = await invite(ada, { to: ivy.id }, { key: inviteKey });
  good('by id', byId, 201, (data) => data.inviter.id === ada.id && data.partner.id === ada.id && data.recipient.id === ivy.id && data.status === 'pending' && data.mail_status === 'none' && data.conversation_id === null && data.url === `http://dm-web.localhost/invite/${data.id}`);
  good('the same again', await invite(ada, { to: ivy.id }, { key: inviteKey }), 201, (data) => data.id === byId.data.id);
  good('one that waits is used again', await invite(ada, { to: ivy.id }), 201, (data) => data.id === byId.data.id);
  refused('input', 'another with that key', await invite(ada, { to: jon.id }, { key: inviteKey }), 409, 'conflict');
  refused('input', 'nobody', await invite(ada, { to: 'c:nobody-is-this' }), 404, 'account_not_found');
  refused('others', "to talk with somebody else's Silicon", await invite(ben, { to: ivy.id, with: lab.id }), 403, 'invitation_partner_forbidden');
  refused('others', 'to talk with somebody else', await invite(ben, { to: ivy.id, with: ada.id }), 403, 'invitation_partner_forbidden');
  good('the recipient lists it', await get('/chat-invitations', ivy), 200, (data) => data.items.length === 1 && data.items[0].id === byId.data.id);
  allowed('nobody else does', await get('/chat-invitations', jon), 200, (data) => data.items.length === 0);
  good('its sender reads it', await get(`/chat-invitations/${byId.data.id}`, ada), 200, (data) => data.id === byId.data.id);
  good('its recipient reads it', await get(`/chat-invitations/${byId.data.id}`, ivy), 200, (data) => data.inviter.id === ada.id);
  refused('others', 'a stranger with the link does not', await get(`/chat-invitations/${byId.data.id}`, jon), 403, 'invitation_recipient_required');
  for (const how of ['accept', 'decline']) {
    refused('others', `a stranger cannot ${how} it`, await reply(jon, byId.data.id, how), 403, 'invitation_recipient_required');
    refused('others', `its sender cannot ${how} it`, await reply(ada, byId.data.id, how), 403, 'invitation_recipient_required');
    refused('input', `${how} one that is not there`, await reply(ivy, randomUUID(), how), 404, 'not_found');
    refused('input', `${how} an id that is none`, await reply(ivy, 'none', how), 422, 'validation_error');
  }
  refused('input', 'read one that is not there', await get(`/chat-invitations/${randomUUID()}`, ada), 404, 'not_found');
  refused('input', 'read an id that is none', await get('/chat-invitations/none', ada), 422, 'validation_error');
  const accepted = await reply(ivy, byId.data.id, 'accept');
  good('it is accepted', accepted, 200, (data) => data.status === 'accepted' && Boolean(data.conversation_id));
  good('twice is the same', await reply(ivy, byId.data.id, 'accept'), 200, (data) => data.conversation_id === accepted.data.conversation_id);
  refused('input', 'it cannot be declined then', await reply(ivy, byId.data.id, 'decline'), 410, 'invitation_unavailable');
  good('and there is a conversation', await get(at(accepted.data.conversation_id), ada), 200, (data) => data.participants.length === 2);
  const byMail = await invite(ada, { to: `${jon.id.slice(2)}@example.test`.toUpperCase(), with: lab.id });
  good('by email, to talk with a Silicon', byMail, 201, (data) => data.recipient === null && data.email === `${jon.id.slice(2)}@example.test` && data.partner.id === lab.id && data.mail_status === 'simulated');
  good('whose email it is lists it', await get('/chat-invitations', jon), 200, (data) => data.items.some((one) => one.id === byMail.data.id));
  refused('others', 'whose it is not cannot read it', await get(`/chat-invitations/${byMail.data.id}`, ivy), 403, 'invitation_recipient_required');
  good('and it is declined', await reply(jon, byMail.data.id, 'decline'), 200, (data) => data.status === 'declined' && data.conversation_id === null);
  refused('input', 'it cannot be accepted then', await reply(jon, byMail.data.id, 'accept'), 410, 'invitation_unavailable');
  const taken = await invite(ada, { to: hal.id, with: lab.id });
  const both = await Promise.all([0, 1].map((on) => reply(hal, taken.data.id, 'accept', { on })));
  check('accepted on both copies at once there is one conversation', both.every((one) => one.status === 200) && both[0].data.conversation_id === both[1].data.conversation_id, both.map((one) => `${one.status} ${one.data?.conversation_id}`).join(', '));
}
