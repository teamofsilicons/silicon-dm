// The cases every route has in common. One table names each route with a request that is right but for the one thing
// under test, so nothing here changes anything: no sign-in or a bad one, an app's proof, somebody who may not even
// learn that the thing exists, and bodies that are no good.
import http from 'node:http';
import { randomUUID } from 'node:crypto';
import { COPIES, SCOPES, at, begin, call, check, control, enc, excuse, get, good, proofFor, refused, routerRoutes, tokenFor, words } from './lib.mjs';

const READ = 'dm.conversations.read';
const MESSAGES = 'dm.messages.read';
const WRITE = 'dm.messages.write';
const RECEIPTS = 'dm.receipts.write';
const DRAFTS = 'dm.drafts.write';
const PICTURE = 'https://files.example/picture.png';

/**
 * Every route with a sign-in. `s` is the scene main.mjs sets: a talk of Ada and Ben with a message, a group of theirs
 * with an invitation that waits, a talk of Ada and her Silicon with a bundle.
 *   path; type and data: the body, `bad`: data that must be refused with 422, `strict`: an unknown field is refused;
 *   scope: what an app needs; key: the change must have an Idempotency-Key; hidden: a stranger gets 404 and no more.
 */
export function table(s) {
  const talk = (rest) => at(s.talk, rest);
  const message = (rest = '') => talk(`/messages/${s.message}${rest}`);
  const group = (rest = '') => `/groups/${enc(s.group)}${rest}`;
  const pack = (rest = '') => `/sticker-packs/${s.pack.id}${rest}`;
  const members = { member_ids: [s.ben.id] };
  const badMembers = [{}, { member_ids: [] }, { member_ids: 'c:ben' }, { member_ids: [7] }, { member_ids: ['c:B!'] }];
  return {
    'GET /contacts': { path: '/contacts' },
    'POST /contacts': { path: '/contacts', type: 'contact.save', data: { id: s.ben.id, name: words('Ben') } },
    'GET /contacts/{}': { path: '/contacts/c:ben' },
    'PUT /contacts/{}': { path: '/contacts/c:ben', type: 'contact.update', data: { id: s.ben.id, name: words('Ben') } },
    'DELETE /contacts/{}': { path: '/contacts/c:ben' },
    'POST /contact-photos': { path: '/contact-photos', raw: true },
    'GET /contact-photos/{}': { path: `/contact-photos/${randomUUID()}` },
    'GET /people': { path: '/people?q=ben' },
    'GET /people/lookup': { path: '/people/lookup?q=c:ben' },
    'GET /direct-settings': { path: '/direct-settings' },
    'PUT /direct-settings': { path: '/direct-settings', type: 'direct_settings', data: { contacts_only: false }, bad: [{}, { contacts_only: 'yes' }, { contacts_only: null }], strict: true },
    'GET /chat-requests': { path: '/chat-requests' },
    'PUT /chat-requests/{}': { path: `/chat-requests/${randomUUID()}`, type: 'chat_request.answer', data: { accept: true }, bad: [{}, { accept: 'yes' }], strict: true },
    'GET /me': { path: '/me' },
    'GET /delivery': { path: '/delivery' },
    'GET /allow-list': { path: '/allow-list?for=si:lab' },
    'POST /allow-list': { path: '/allow-list?for=si:lab', type: 'allow_list_add', data: { account_ids: [s.ben.id] }, bad: [{}, { account_ids: [] }, { account_ids: 'c:ben' }, { account_ids: Array(101).fill('c:ben') }], strict: true },
    'DELETE /allow-list': { path: '/allow-list?for=si:lab', type: 'allow_list_remove', data: { account_ids: [s.ben.id] }, bad: [{}, { account_ids: [] }], strict: true },
    'GET /voices/{}': { path: '/voices/si:lab' },
    'PUT /voices/{}': { path: '/voices/si:lab', type: 'voice.set', data: { voice: 'mark' }, bad: [{}, { voice: 7 }], strict: true },
    'DELETE /voices/{}': { path: '/voices/si:lab' },
    'GET /emojis': { path: '/emojis' },
    'POST /emojis': { path: '/emojis', type: 'emoji.add', data: { name: 'party', image_url: PICTURE }, bad: [{}, { name: 'x', image_url: PICTURE }, { name: 'a b', image_url: PICTURE }, { name: 'n'.repeat(33), image_url: PICTURE }, { name: 'party' }, { name: 'party', image_url: 'http://files.example/p.png' }, { name: 'party', image_url: `https://files.example/${'p'.repeat(2048)}` }], strict: true },
    'DELETE /emojis/{}': { path: '/emojis/nothing_here' },
    'GET /stickers': { path: '/stickers' },
    'PUT /stickers/{}': { path: `/stickers/${s.pack.id}` },
    'DELETE /stickers/{}': { path: `/stickers/${s.pack.id}` },
    'GET /sticker-packs': { path: '/sticker-packs?mine=true' },
    'POST /sticker-packs': { path: '/sticker-packs', type: 'sticker_pack.create', data: { name: words('Cats'), stickers: [{ image_url: PICTURE }] }, key: true, strict: true, bad: [{}, { name: 'Cats' }, { name: 'Cats', stickers: [] }, { name: '', stickers: [{ image_url: PICTURE }] }, { name: 'n'.repeat(65), stickers: [{ image_url: PICTURE }] }, { name: 'Cats', description: 'd'.repeat(281), stickers: [{ image_url: PICTURE }] }, { name: 'Cats', stickers: [{ image_url: 'ftp://files.example/p' }] }, { name: 'Cats', stickers: [{ image_url: PICTURE, emoji: 'cat' }] }] },
    'GET /sticker-packs/{}': { path: pack() },
    'PATCH /sticker-packs/{}': { path: pack(), type: 'sticker_pack.update', data: { name: 'Other' }, bad: [{ name: '' }, { name: 7 }, { published: 'yes' }], strict: true },
    'DELETE /sticker-packs/{}': { path: pack() },
    'POST /sticker-packs/{}/stickers': { path: pack('/stickers'), type: 'sticker.add', data: { image_url: PICTURE }, bad: [{}, { image_url: 'none' }, { image_url: PICTURE, emoji: 'xx' }], strict: true },
    'DELETE /sticker-packs/{}/stickers/{}': { path: pack(`/stickers/${s.pack.stickers[0].id}`) },
    'GET /sync': { path: '/sync', scope: MESSAGES },
    'GET /search': { path: '/search?q=hello', scope: MESSAGES },
    'GET /conversations': { path: '/conversations', scope: READ },
    'POST /conversations': { path: '/conversations', scope: WRITE, type: 'create_conversation', data: { participant_ids: [s.ben.id] }, key: true, strict: true, bad: [{}, { participant_ids: [] }, { participant_ids: 'c:ben' }, { participant_ids: [s.ada.id] }, { participant_ids: ['c:B!'] }, { participant_ids: Array.from({ length: 100 }, (_, n) => `c:nobody${n}`) }] },
    'GET /conversations/{}': { path: talk(), scope: READ, hidden: true },
    'PUT /conversations/{}/pin': { path: talk('/pin'), scope: WRITE, key: true, hidden: true },
    'DELETE /conversations/{}/pin': { path: talk('/pin'), scope: WRITE, key: true, hidden: true },
    'POST /conversations/{}/receipts': { path: talk('/receipts'), scope: RECEIPTS, type: 'receipts.read', data: { up_to: s.message }, hidden: true, strict: true, bad: [{}, { up_to: 7 }, { up_to: 'not a code' }, { up_to: s.message, device_id: 'd'.repeat(256) }] },
    'POST /messages': { path: '/messages', scope: WRITE, type: 'message.create', data: { recipient_id: s.ben.id, message: words('Hello') }, key: true, bad: [{ message: 'To nobody' }, { recipient_id: s.ben.id }, { recipient_id: s.ben.id, message: 7 }, { recipient_id: 'c:B!', message: 'No id' }] },
    'GET /conversations/{}/messages': { path: talk('/messages'), scope: MESSAGES, hidden: true },
    'POST /conversations/{}/messages': {
      path: talk('/messages'), scope: WRITE, type: 'message.create', data: { message: words('Hello') }, key: true, hidden: true,
      bad: [
        {}, { message: '' }, { message: 7 }, { message: ['a'] }, { message: 'x', metadata: 'text' }, { message: 'x', attachments: 'https://files.example/a' },
        { attachments: ['http://files.example/a'] }, { attachments: ['https://a:b@files.example/a'] }, { attachments: ['not a link'] },
        { attachments: Array(101).fill('https://files.example/a') }, { attachments: [{ permanent_url: `https://files.example/${'a'.repeat(8192)}` }] },
        { attachments: [{ permanent_url: 'https://files.example/a', size: -1 }] }, { attachments: [{ permanent_url: 'https://files.example/a', name: '' }] },
        { attachments: [{ permanent_url: 'https://files.example/a', size: 5497558138881 }] },
        { voice: { permanent_url: 'https://files.example/a.webm' } }, { voice: { permanent_url: 'https://files.example/a.webm', duration_milliseconds: 0 } },
        { voice: { permanent_url: 'https://files.example/a.webm', duration_milliseconds: 172800001 } }, { message: 'x', voice_transcript: 'no voice' },
        { gif: { url: 'https://media.giphy.com/media/a/giphy.gif' } }, { gif: { provider_id: 'a', url: 'http://media.giphy.com/a.gif' } },
        { message: 'x', interface: 'i'.repeat(201) }, { message: 'x', interface_url: 'http://ops.example' }, { message: 'x', interface_url: 'https://a:b@ops.example' },
        { message: 'x', reply: { 'message-id': 'zzz9' } }, { message: 'x', sticker: { id: s.pack.stickers[0].id } }, { sticker: { id: 'none' } },
        { message: 'x', reply: ['000'] }, { speech: { script: 'Hi' }, voice: { permanent_url: 'https://files.example/a.webm', duration_milliseconds: 5 } },
      ],
    },
    'GET /conversations/{}/media': { path: talk('/media'), scope: MESSAGES, hidden: true },
    'GET /conversations/{}/pinned-messages': { path: talk('/pinned-messages'), scope: MESSAGES, hidden: true },
    'GET /conversations/{}/messages/{}': { path: message(), scope: MESSAGES, hidden: true },
    'PATCH /conversations/{}/messages/{}': { path: message(), scope: WRITE, type: 'message.updated', data: { message: words('Edited') }, key: true, hidden: true, bad: [{}, { message: '' }, { message: 7 }, { attachments: ['http://files.example/a'] }, { message: 'x', recipient_id: 'c:cyd' }] },
    'DELETE /conversations/{}/messages/{}': { path: message(), scope: WRITE, key: true, hidden: true },
    'PUT /conversations/{}/messages/{}/pin': { path: message('/pin'), scope: WRITE, key: true, hidden: true },
    'DELETE /conversations/{}/messages/{}/pin': { path: message('/pin'), scope: WRITE, key: true, hidden: true },
    'POST /conversations/{}/messages/{}/receipts': { path: message('/receipts'), scope: RECEIPTS, type: 'receipt', data: { status: 'read', device_id: 'phone' }, hidden: true, strict: true, bad: [{}, { status: 'read' }, { status: 'seen', device_id: 'phone' }, { status: 'read', device_id: '' }, { status: 'read', device_id: 'd'.repeat(256) }] },
    'PUT /conversations/{}/messages/{}/reactions': { path: message('/reactions'), scope: WRITE, type: 'reaction.add', data: { emoji: '👍' }, hidden: true, strict: true, bad: [{}, { emoji: '' }, { emoji: 'thumbs' }, { emoji: '👍👍' }, { emoji: 7 }, { emoji: '👍', replace: 'yes' }] },
    'DELETE /conversations/{}/messages/{}/reactions': { path: message(`/reactions?emoji=${enc('👍')}`), scope: WRITE, hidden: true },
    'GET /conversations/{}/messages/{}/speech': { path: message('/speech'), scope: MESSAGES, hidden: true },
    'POST /conversations/{}/bundles': { path: at(s.labTalk, '/bundles'), type: 'create_bundle', data: { message_ids: [s.bundled], display_message: { message: words('Folded') } }, key: true, hidden: true, bad: [{}, { message_ids: [], display_message: { message: 'x' } }, { message_ids: [s.bundled] }, { message_ids: [s.bundled, s.bundled], display_message: { message: 'x' } }, { message_ids: [s.bundled], display_message: {} }], as: s.lab },
    'GET /conversations/{}/bundles/{}': { path: at(s.labTalk, `/bundles/${s.bundle}`), scope: MESSAGES, hidden: true },
    'GET /conversations/{}/draft': { path: talk('/draft'), scope: DRAFTS, hidden: true },
    'PUT /conversations/{}/draft': { path: talk('/draft'), scope: DRAFTS, type: 'put_draft', data: { message_content: words('Not yet') }, hidden: true, bad: [{ message_content: 7 }, { attachments: ['http://files.example/a'] }, { voice_transcript: 'no voice' }, { metadata: [] }, { gif: {} }] },
    'DELETE /conversations/{}/draft': { path: talk('/draft'), scope: DRAFTS, hidden: true },
    'POST /groups': { path: '/groups', type: 'create_group', data: { name: words('Group') }, key: true, strict: true, bad: [{}, { name: '' }, { name: 7 }, { name: '🎉' }, { name: 'n'.repeat(121) }, { name: 'x', description: 'd'.repeat(4001) }, { name: 'x', picture_url: 'ftp://files.example/a' }, { name: 'x', permissions: { name: 'nobody' } }, { name: 'x', member_ids: 'c:ben' }, { name: 'x', member_ids: ['c:B!'] }] },
    'GET /groups/{}': { path: group(), scope: READ, hidden: true },
    'PATCH /groups/{}': { path: group(), type: 'update_group', data: { name: 'Other' }, key: true, hidden: true, strict: true, headers: { 'if-match': '1' }, bad: [{}, { name: '' }, { name: 'n'.repeat(121) }, { name: 'x', description: 'd'.repeat(4001) }, { name: 'x', picture_url: 'none' }] },
    'POST /groups/{}/members': { path: group('/members'), type: 'invite_group_members', data: members, key: true, hidden: true, strict: true, bad: badMembers },
    'DELETE /groups/{}/members': { path: group('/members'), type: 'remove_group_members', data: members, key: true, hidden: true, strict: true, bad: badMembers },
    'POST /groups/{}/owners': { path: group('/owners'), type: 'add_group_owners', data: members, key: true, hidden: true, strict: true, bad: badMembers },
    'DELETE /groups/{}/owners': { path: group('/owners'), type: 'remove_group_owners', data: members, key: true, hidden: true, strict: true, bad: badMembers },
    'POST /groups/{}/accept': { path: group('/accept'), hidden: true },
    'POST /groups/{}/decline': { path: group('/decline'), hidden: true },
    'POST /groups/{}/leave': { path: group('/leave'), hidden: true },
    'GET /invitations': { path: '/invitations' },
    'GET /chat-invitations': { path: '/chat-invitations' },
    'POST /chat-invitations': { path: '/chat-invitations', type: 'chat_invitation.create', data: { to: 'dia@example.test' }, key: true, strict: true, bad: [{}, { to: '' }, { to: 7 }, { to: 'nobody' }, { to: 'a@b.com,c@d.com' }, { to: 'Ada <ada@example.test>' }, { to: s.ada.id }] },
    'GET /chat-invitations/{}': { path: `/chat-invitations/${s.invitation}` },
    'POST /chat-invitations/{}/accept': { path: `/chat-invitations/${s.invitation}/accept`, type: 'chat_invitation.accept', data: {}, key: true, strict: true },
    'POST /chat-invitations/{}/decline': { path: `/chat-invitations/${s.invitation}/decline`, type: 'chat_invitation.decline', data: {}, key: true, strict: true },
    'PUT /presence/devices/{}': { path: '/presence/devices/laptop', type: 'renew_presence', data: {}, strict: true, bad: [{ activity: 'sleeping' }, { conversation_id: 7 }, { conversation_id: '' }] },
    'DELETE /presence/devices/{}': { path: '/presence/devices/laptop' },
    'GET /presence/{}': { path: '/presence/c:ben' },
    'GET /conversations/{}/presence': { path: talk('/presence'), hidden: true },
    'GET /gifs/trending': { path: '/gifs/trending' },
    'GET /gifs/search': { path: '/gifs/search?q=hello' },
    'GET /gifs/recent': { path: '/gifs/recent' },
    'POST /speech': { path: '/speech', type: 'speech.render', data: { script: words('Hello') }, strict: true, bad: [{}, { script: 7 }] },
    'POST /speech/transcriptions': { path: '/speech/transcriptions', raw: true },
    'POST /reports': { path: '/reports', type: 'report', data: { message: words('It broke'), client_version: 'dm 0.17.1' }, key: true, bad: [{}, { message: '', client_version: 'x' }, { message: '  ', client_version: 'x' }, { message: 'x'.repeat(60001), client_version: 'x' }, { message: 'x', client_version: 'v'.repeat(101) }, { message: 'x', client_version: 'x', pr: 'https://github.com/other/repo/pull/1' }] },
  };
}

const PUBLIC = ['/accounts', '/contracts', '/voices', '/interface-guide', '/openapi.yaml'].map((path) => `GET ${path}`);
// No account calls these: another app asks for itself. groups.mjs has all their cases.
const FOR_APPS = ['POST /api/v1/memberships/check'];
const PROBES = ['/live', '/ready', '/health', '/healthz', '/readyz'].map((path) => `GET ${path}`);

/** The request of one line of the table, with changes. */
function ask(route, line, more = {}) {
  const [method] = route.split(' ');
  return call(method, more.path ?? line.path, { as: line.as, type: line.type, data: line.data, headers: line.headers, ...(line.raw && { body: 'nothing' }), ...more });
}

export async function everyRoute(s) {
  const routes = table(s);
  begin('the table');
  const named = Object.keys(routes).map((route) => route.replace(' ', ' /api/v1'));
  const rest = routerRoutes().filter((route) => !named.includes(route) && ![...PUBLIC].map((one) => one.replace(' ', ' /api/v1')).includes(route) && !PROBES.includes(route) && !FOR_APPS.includes(route) && route !== 'POST /webhook/');
  check('names every route that needs a sign-in', rest.length === 0, rest.join(', '));
  excuse(['sign-in', 'app'], 'needs no sign-in', ...PUBLIC, ...PROBES);
  excuse(['others'], 'the same for everybody', ...PUBLIC, ...PROBES);
  excuse(['app'], 'only Silicon Accounts signs it', 'POST /webhook/');

  begin('sign-in');
  const signedOut = await tokenFor(s.ada.id);
  await control('POST', 'sign-out', { token: signedOut });
  const goneProof = await proofFor(s.ada.id, SCOPES);
  await control('POST', 'end-proof', { proof: goneProof });
  const past = Math.floor(Date.now() / 1000) - 600;
  const bad = {
    'no sign-in': [undefined, 'unauthorized'],
    'an expired token': [await tokenFor(s.ada.id, { claims: { exp: past, iat: past - 1800, nbf: past - 1800 } }), 'token_expired'],
    'a token for another app': [await tokenFor(s.ada.id, { claims: { aud: 'briefcase' } }), 'invalid_token'],
    'a token of another issuer': [await tokenFor(s.ada.id, { claims: { iss: 'https://accounts.example' } }), 'invalid_token'],
    'a token signed with a foreign key': [await tokenFor(s.ada.id, { key: 'other' }), 'invalid_token'],
    'a sign-in that was ended': [signedOut, 'session_revoked'],
    'a proof that has ended': [goneProof, 'invalid_proof'],
  };
  for (const [route, line] of Object.entries(routes)) {
    // Two of the bad ones wait for an answer of Silicon Accounts; side by side they take no longer than one.
    await Promise.all(Object.entries(bad).map(async ([name, [token, code]]) => {
      // A route that takes no proof at all does not look whether this one is still good.
      const never = name === 'a proof that has ended' && !line.scope;
      refused('sign-in', `${route} with ${name}`, await ask(route, line, { as: token }), never ? 403 : 401, never ? 'proof_not_accepted' : code);
    }));
  }
  const odd = [['no scheme', s.ada.token], ['a wrong scheme', `Basic ${s.ada.token}`], ['an empty token', 'Bearer '], ['a token that is none', 'Bearer x.y.z'], ['a very long token', `Bearer ${'a'.repeat(9000)}`], ['a proof as a token', `Bearer ${goneProof}`], ['a token as a proof', `Proof ${s.ada.token}`]];
  for (const [name, authorization] of odd) refused('sign-in', `GET /conversations with ${name}`, await call('GET', '/conversations', { headers: { authorization } }), 401, ['unauthorized', 'invalid_token', 'invalid_proof']);
  const cookie = { cookie: `dm_access=${s.ada.token}` };
  good("the website's cookie works from the website", await call('GET', '/me', { headers: { ...cookie, origin: 'http://dm-web.localhost' } }), 200, (data) => data.account.id === s.ada.id);
  refused('sign-in', "the website's cookie from another site", await call('GET', '/me', { headers: { ...cookie, origin: 'http://evil.example' } }), 401, 'unauthorized');
  refused('sign-in', "a change with the website's cookie and no origin", await call('PUT', '/direct-settings', { type: 'direct_settings', data: { contacts_only: true }, headers: cookie }), 401, 'unauthorized');

  begin('apps');
  const everything = await proofFor(s.ada.id, SCOPES);
  const nothing = await proofFor(s.ada.id, []);
  const without = Object.fromEntries(await Promise.all(SCOPES.map(async (scope) => [scope, await proofFor(s.ada.id, SCOPES.filter((one) => one !== scope))])));
  const stranger = await proofFor(s.ada.id, SCOPES, { issuing_app: 'elsewhere' });
  for (const [route, line] of Object.entries(routes)) {
    if (line.scope) {
      refused('app', `${route} with a proof that lacks ${line.scope}`, await ask(route, line, { as: without[line.scope] }), 403, 'proof_scope_missing');
      refused('app', `${route} with a proof of an app DM does not know`, await ask(route, line, { as: stranger }), 403, 'proof_issuer_not_allowed');
    } else {
      refused('app', `${route} with a proof of every scope`, await ask(route, line, { as: everything }), 403, 'proof_not_accepted');
      refused('app', `${route} with a proof of no scope`, await ask(route, line, { as: nothing }), 403, ['proof_not_accepted', 'proof_scope_missing']);
    }
  }

  begin('strangers');
  // The same words for what is there and what is not: a stranger must not learn that it exists.
  const plain = (answer, id) => JSON.stringify(answer.error).replaceAll(id, 'ID').replaceAll(enc(id), 'ID');
  for (const [route, line] of Object.entries(routes)) {
    if (!line.hidden) continue;
    const isGroup = route.includes('/groups/');
    const real = isGroup ? s.group : line.path.includes(enc(s.labTalk)) ? s.labTalk : s.talk;
    const absent = isGroup ? 'g:there-is-none' : real === s.labTalk ? `c:ada::${s.dia.id}` : `c:ben::${s.dia.id}`;
    const there = await ask(route, line, { as: s.cyd });
    const nowhere = await ask(route, line, { as: s.cyd, path: line.path.replace(enc(real), enc(absent)) });
    refused('others', `${route} by a stranger`, there, 404, 'not_found');
    check(`${route}: a stranger cannot tell what is there from what is not`, there.status === nowhere.status && plain(there, real) === plain(nowhere, absent), `${plain(there, real)} / ${plain(nowhere, absent)}`);
    const internal = isGroup ? s.groupUuid : null;
    if (internal) refused('others', `${route} by a stranger who knows the UUID`, await ask(route, line, { as: s.cyd, path: line.path.replace(enc(real), internal) }), 404, ['not_found', 'account_not_found']);
    // Somebody invited who has not answered sees the invitation, not the group.
    if (isGroup && route === 'GET /groups/{}') refused('others', `${route} by an invited account`, await ask(route, line, { as: s.dia }), 403, 'invitation_pending');
  }
  for (const rest of ['', '/messages', '/media', '/pinned-messages', '/presence', '/draft', `/messages/${s.groupMessage}`, `/messages/${s.groupMessage}/speech`]) {
    refused('others', `GET a group's conversation${rest.replace(s.groupMessage, '{}')} by an invited account`, await get(at(s.group, rest), s.dia), 403, 'invitation_pending');
  }
  refused('others', "a message into a group by an invited account", await call('POST', at(s.group, '/messages'), { as: s.dia, type: 'message.create', data: { message: words('Not yet in') } }), 403, 'invitation_pending');
  refused('others', "a message by recipient into a group by an invited account", await call('POST', '/messages', { as: s.dia, type: 'message.create', data: { recipient_id: s.group, message: words('Not yet in') } }), 403, 'invitation_pending');
  refused('others', "a message by recipient into a stranger's group", await call('POST', '/messages', { as: s.cyd, type: 'message.create', data: { recipient_id: s.group, message: words('Not in') } }), 404, 'not_found');
  refused('others', "a message by recipient into somebody else's talk", await call('POST', '/messages', { as: s.cyd, type: 'message.create', data: { recipient_id: s.talk, message: words('Not in') } }), 404, 'not_found');

  begin('bad input');
  for (const [route, line] of Object.entries(routes)) {
    if (line.type) {
      const [method] = route.split(' ');
      const as = line.as ?? s.ada;
      const json = { ...line.headers, 'content-type': 'application/json' };
      const wrong = (name, body, status, code, headers = json) => call(method, line.path, { as, body, headers }).then((answer) => refused('input', `${route}: ${name}`, answer, status, code));
      const body = { type: line.type, data: line.data };
      await wrong('a body that is not JSON', '{"type": ', 400, 'invalid_json');
      await wrong('no content type', JSON.stringify(body), 415, 'unsupported_media_type', { ...line.headers, 'content-type': 'text/plain' });
      await wrong('no envelope', JSON.stringify(line.data), 422, 'validation_error');
      await wrong('a field beside type and data', JSON.stringify({ ...body, extra: 1 }), 422, 'validation_error');
      await wrong('another type', JSON.stringify({ ...body, type: 'something.else' }), 422, 'validation_error');
      await wrong('data that is a list', JSON.stringify({ ...body, data: ['x', 'y'] }), 422, 'validation_error');
      await wrong('a body that is a list', JSON.stringify([line.type, line.data]), 422, 'validation_error');
      if (line.strict) await wrong('an unknown field', JSON.stringify({ ...body, data: { ...line.data, surprise: true } }), 422, 'validation_error');
      for (const data of line.bad ?? []) await wrong(`data ${JSON.stringify(data).slice(0, 90)}`, JSON.stringify({ ...body, data }), 422, 'validation_error');
    }
    if (line.key) {
      const as = line.as ?? s.ada;
      refused('input', `${route}: no Idempotency-Key`, await ask(route, line, { as, key: null }), 422, 'validation_error');
      refused('input', `${route}: an Idempotency-Key that is too short`, await ask(route, line, { as, key: 'short' }), 422, 'validation_error');
      refused('input', `${route}: an Idempotency-Key that is too long`, await ask(route, line, { as, key: 'k'.repeat(256) }), 422, 'validation_error');
    }
  }
  for (const [method, path] of [['DELETE', '/me'], ['PATCH', '/conversations'], ['PUT', '/sync'], ['POST', '/people'], ['DELETE', '/reports']]) {
    const answer = await call(method, path, { as: s.ada });
    refused('input', `${method} ${path}: a method the route does not take`, answer, 405, 'http_error', () => Boolean(answer.headers.get('allow')));
  }
  refused('input', 'a route that is not there', await get('/nothing-here', s.ada), 404, 'not_found');
  refused('input', 'another contract version', await get('/me', s.ada, { headers: { 'x-dm-contract-version': '3' } }), 406, 'unsupported_contract');
  good('contract version 4 named', await get('/me', s.ada, { headers: { 'x-dm-contract-version': '4' } }));
  const takesNothing = ['/delivery', '/direct-settings', '/chat-requests', '/emojis', '/stickers', '/chat-invitations', '/gifs/trending', '/gifs/recent'];
  excuse(['input'], 'takes no input', ...takesNothing.map((path) => `GET ${path}`), ...PUBLIC, ...PROBES);
}

/** A body that says it is larger than the limit: DM must refuse without taking it all. */
export function tooLarge(path, as, bytes, headers = {}) {
  return new Promise((done) => {
    let sent = 0;
    const chunk = Buffer.alloc(64 * 1024, 32);
    const request = http.request(`${COPIES[0]}/api/v1${path}`, { method: 'POST', headers: { authorization: `Bearer ${as.token}`, 'content-type': 'application/json', 'idempotency-key': randomUUID(), ...headers } }, (response) => {
      const chunks = [];
      response.on('data', (part) => chunks.push(part));
      response.on('end', () => {
        request.destroy();
        const json = JSON.parse(Buffer.concat(chunks).toString() || 'null');
        done({ status: response.statusCode, error: json?.data?.error, sent });
      });
    });
    request.on('error', (error) => done({ status: 0, error: { code: error.code }, sent }));
    const more = () => {
      while (sent < bytes && !request.destroyed) {
        sent += chunk.length;
        if (!request.write(chunk)) return request.once('drain', more);
      }
      return request.end();
    };
    more();
  });
}
