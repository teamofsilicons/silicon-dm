// Groups with their invitations, custom emoji and sticker packs.
import { randomUUID } from 'node:crypto';
import { PRIVATE, SCOPES, allowed, askingAbout, at, begin, call, check, control, enc, fresh, get, good, idOf, proofFor, refused, send, short, words } from './lib.mjs';

export async function groups(s) {
  const { cyd } = s;
  begin('groups');
  const [pam, quin, ron, sue] = [await fresh('pam'), await fresh('quin'), await fresh('ron'), await fresh('sue')];
  const bot = await fresh('helper', { kind: 'silicon', custodian: pam });
  await get('/me', bot);
  const make = (as, data, more = {}) => call('POST', '/groups', { as, type: 'create_group', data, ...more });
  const label = `Plan ${short()}`;
  const wish = { name: label, description: words('What it is for'), member_ids: [quin.id, bot.id, sue.id] };
  const key = randomUUID();
  const made = await make(pam, wish, { key });
  const id = made.data?.id;
  const ids = (list) => list.map((one) => one.id).sort().join();
  good('is made; one’s own Silicon is in it at once', made, 201, (data) => /^g:plan-/.test(data.id) && data.group.name === label && ids(data.group.members) === ids([pam, bot]) && ids(data.group.owners) === pam.id && ids(data.group.pending_invitations) === ids([quin, sue]) && data.group.version >= 1);
  good('the same request again', await make(pam, wish, { key }), 201, (data) => data.id === id);
  refused('input', 'another with that key', await make(pam, { ...wish, name: 'Other' }, { key }), 409, 'conflict');
  good('a second one of that name has another id', await make(pam, { name: label }), 201, (data) => data.id !== id && data.id.startsWith(id));
  refused('input', 'with nobody', await make(pam, { name: 'With nobody', member_ids: ['c:nobody-is-this'] }), 404, 'account_not_found');
  refused('input', 'a name without a letter', await make(pam, { name: '???' }), 422, 'validation_error');
  refused('input', 'one of more than 1 MiB', await make(pam, { name: 'Long', description: 'x'.repeat(1024 * 1024) }), 413, 'payload_too_large');

  const path = (rest = '') => `/groups/${enc(id)}${rest}`;
  const act = (method, as, rest, type, member_ids, more = {}) => call(method, path(rest), { as, ...(type && { type, data: { member_ids } }), ...more });
  const accept = (as, more) => act('POST', as, '/accept', undefined, undefined, more);
  good('its owner reads it', await get(path(), pam), 200, (data) => data.id === id && data.group.name === label);
  good('with since when, and who invited whom', await get(path(), pam), 200, (data) => data.group.members.every((one) => Date.parse(one.joined_at) > 0) && data.group.pending_invitations.every((one) => Date.parse(one.invited_at) > 0 && one.invited_by.id === pam.id));
  refused('others', 'who is only invited does not', await get(path(), quin), 403, 'invitation_pending');
  refused('others', 'nor its messages', await get(at(id, '/messages'), quin), 403, 'invitation_pending');
  refused('others', 'nor may write', await send(quin, id, words('Too early')), 403, 'invitation_pending');
  refused('others', 'a stranger does not', await get(path(), cyd), 404, 'not_found');
  const early = `early${short()}`;
  await send(pam, id, `${early} ${PRIVATE}`);
  allowed('nor finds what was said', await get(`/search?q=${early}`, quin), 200, (data) => data.items.length === 0);
  const inside = await get(`/search?q=${early}&conversation=${enc(id)}`, quin);
  if (inside.status === 200) allowed('nor when asking in it', inside, 200, (data) => data.items.length === 0);
  else refused('others', 'nor when asking in it', inside, [403, 404], ['invitation_pending', 'not_found']);
  allowed('nor has it in the list or the feed', await get('/conversations', quin), 200, (data) => data.items.every((one) => one.id !== id));

  good('the invited see the invitation', await get('/invitations', quin), 200, (data) => data.items.length === 1 && data.items[0].name === label && data.items[0].invited_by.id === pam.id && data.items[0].invitee.id === quin.id);
  allowed('and nobody else', await get('/invitations', cyd), 200, (data) => data.items.length === 0);
  good('is joined', await accept(quin, { on: 1 }), 200, (data) => data.id === id && ids(data.group.members) === ids([pam, bot, quin]));
  good('with everything said before', await get(at(id, '/messages'), quin, { on: 0 }), 200, (data) => data.items.some((one) => one.message.startsWith(early)));
  refused('input', 'cannot be joined twice', await accept(quin), 404, 'invitation_not_found');
  refused('others', 'a stranger cannot join', await accept(cyd), 404, ['invitation_not_found', 'not_found']);
  refused('others', 'nor a member decline', await act('POST', quin, '/decline'), 404, 'invitation_not_found');
  good('is declined', await act('POST', sue, '/decline'), 204);
  refused('input', 'and not twice', await act('POST', sue, '/decline'), 404, ['invitation_not_found', 'not_found']);
  good('and the invitation is gone', await get('/invitations', sue), 200, (data) => data.items.length === 0);

  const change = (as, data, version, more = {}) => call('PATCH', path(), { as, type: 'update_group', data, headers: version === undefined ? {} : { 'if-match': String(version) }, ...more });
  const version = (await get(path(), pam)).data.group.version;
  const renamed = words('Renamed');
  const changed = await change(pam, { name: renamed, description: words('Else'), picture_url: 'https://files.example/group.png' }, version);
  good('is renamed, and its id stays', changed, 200, (data) => data.name === renamed && data.version === version + 1 && data.picture_url === 'https://files.example/group.png');
  good('everybody sees it', await get(path(), quin), 200, (data) => data.id === id && data.group.name === renamed);
  refused('input', 'not over somebody’s change', await change(pam, { name: 'Late' }, version), 409, 'conflict');
  refused('input', 'nor without the version', await change(pam, { name: 'Blind' }), 422, 'validation_error');
  refused('others', 'a stranger does not rename it', await change(cyd, { name: 'Mine' }, version + 1), [403, 404], ['not_group_owner', 'not_found']);
  good('a member may at first', await change(quin, { name: words('By a member') }, version + 1), 200, (data) => data.version === version + 2);
  const kept = { name: 'owners', description: 'owners', picture: 'owners', invite: 'owners' };
  good('its owner keeps that to the owners', await change(pam, { name: words('Kept'), permissions: kept }, version + 2), 200, (data) => data.permissions.name === 'owners' && data.version === version + 3);
  refused('others', 'then a member may not', await change(quin, { name: words('Again') }, version + 3), 403, 'not_group_owner');
  refused('others', 'nor change who may', await change(quin, { name: (await get(path(), quin)).data.group.name, permissions: { ...kept, name: 'everyone' } }, version + 3), 403, 'not_group_owner');
  refused('others', 'nor invite', await act('POST', quin, '/members', 'invite_group_members', [ron.id]), 403, 'not_group_owner');
  const race = await Promise.all([0, 1].map((on) => change(pam, { name: words(`Copy ${on}`), permissions: kept }, version + 3, { on })));
  check('changed on both copies at once, one wins', race.map((one) => one.status).sort().join() === '200,409', race.map((one) => one.status).join());

  good('an owner invites', await act('POST', pam, '/members', 'invite_group_members', [ron.id]), 200, (data) => ids(data.pending_invitations) === ron.id);
  good('and takes it back', await act('DELETE', pam, '/members', 'remove_group_members', [ron.id]), 200, (data) => data.pending_invitations.length === 0);
  refused('input', 'then it cannot be accepted', await accept(ron), 404, ['invitation_not_found', 'not_found']);
  await act('POST', pam, '/members', 'invite_group_members', [ron.id]);
  await accept(ron);
  refused('others', 'a member removes nobody', await act('DELETE', quin, '/members', 'remove_group_members', [ron.id]), 403, 'not_group_owner');
  refused('others', 'a member makes no owner', await act('POST', quin, '/owners', 'add_group_owners', [quin.id]), 403, 'not_group_owner');
  refused('others', 'nor ends one', await act('DELETE', quin, '/owners', 'remove_group_owners', [pam.id]), 403, 'not_group_owner');
  refused('input', 'who is no member becomes no owner', await act('POST', pam, '/owners', 'add_group_owners', [cyd.id]), 409, 'not_a_member');
  refused('input', 'the last owner stays one', await act('DELETE', pam, '/owners', 'remove_group_owners', [pam.id]), 409, 'last_owner');
  refused('input', 'and cannot leave', await act('POST', pam, '/leave'), 409, 'last_owner');
  good('a member becomes an owner', await act('POST', pam, '/owners', 'add_group_owners', [quin.id]), 200, (data) => ids(data.owners) === ids([pam, quin]));
  good('who may then rename it', await change(quin, { name: words('By an owner'), permissions: kept }, (await get(path(), quin)).data.group.version), 200);
  good('and stops being one', await act('DELETE', pam, '/owners', 'remove_group_owners', [quin.id]), 200, (data) => ids(data.owners) === pam.id);
  good('a member is removed', await act('DELETE', pam, '/members', 'remove_group_members', [ron.id]), 200, (data) => !ids(data.members).includes(ron.id));
  refused('others', 'and sees it no more', await get(at(id, '/messages'), ron), 404, 'not_found');
  refused('others', 'nor writes', await send(ron, id, words('Still here')), 404, ['not_found', 'account_not_found']);
  good('a member leaves', await act('POST', quin, '/leave'), 204);
  refused('others', 'and sees it no more either', await get(path(), quin), 404, 'not_found');
  refused('others', 'who is in nothing leaves nothing', await act('POST', cyd, '/leave'), 404, 'not_found');
  const alone = (await make(pam, { name: `Alone ${short()}`, member_ids: [ron.id] })).data.id;
  good('the only one in a group may leave it, its last owner too', await call('POST', `/groups/${enc(alone)}/leave`, { as: pam }), 204);
  refused('others', 'and who was invited cannot join a group of nobody', await call('POST', `/groups/${enc(alone)}/accept`, { as: ron }), 404, ['invitation_not_found', 'not_found']);
  good('nor sees the invitation any more', await get('/invitations', ron), 200, (data) => data.items.every((one) => one.conversation_id !== alone));

  // A Silicon invited by somebody else: its custodian may decline for it and take it out, never accept.
  const invited = await make(quin, { name: `Theirs ${short()}`, member_ids: [bot.id] });
  allowed("somebody else's Silicon is only invited", invited, 201, (data) => ids(data.group.members) === quin.id && ids(data.group.pending_invitations) === bot.id);
  const theirs = invited.data.id;
  for (const query of ['?for=si:nobody-is-this', '?other=1']) refused('input', `invitations with ${query}`, await get(`/invitations${query}`, pam), [404, 422], ['account_not_found', 'validation_error']);
  refused('input', 'a group that is not there', await get('/groups/g:there-is-none', pam), 404, 'not_found');
  const other = (rest) => `/groups/${enc(theirs)}${rest}`;
  allowed('a custodian sees what its Silicon is invited to', await get(`/invitations?for=${enc(bot.id)}`, pam), 200, (data) => data.items.some((one) => one.name.startsWith('Theirs')));
  refused('others', 'but does not accept', await call('POST', other('/accept'), { as: pam }), 404, ['invitation_not_found', 'not_found']);
  refused('others', 'nobody else declines for it', await call('POST', other(`/decline?for=${enc(bot.id)}`), { as: quin }), 403, 'not_custodian');
  refused('others', 'a stranger does not even see it', await call('POST', other(`/decline?for=${enc(bot.id)}`), { as: ron }), 404, 'not_found');
  allowed('the custodian declines for it', await call('POST', other(`/decline?for=${enc(bot.id)}`), { as: pam }), 204);
  await call('POST', other('/members'), { as: quin, type: 'invite_group_members', data: { member_ids: [bot.id] } });
  good('the Silicon accepts itself', await call('POST', other('/accept'), { as: bot }), 200);
  allowed('its custodian reads along', await get(at(theirs), pam), 200, (data) => data.id === theirs);
  refused('others', 'removes nobody else there', await call('DELETE', other('/members'), { as: pam, type: 'remove_group_members', data: { member_ids: [quin.id] } }), 403, 'not_group_owner');
  refused('others', 'invites nobody there', await call('POST', other('/members'), { as: pam, type: 'invite_group_members', data: { member_ids: [ron.id] } }), 403, 'not_group_owner');
  refused('others', 'and does not rename it', await call('PATCH', other(''), { as: pam, type: 'update_group', data: { name: 'Mine' }, headers: { 'if-match': '1' } }), 403, 'not_group_owner');
  allowed('but takes its Silicon out', await call('DELETE', other('/members'), { as: pam, type: 'remove_group_members', data: { member_ids: [bot.id] } }), 200);
  refused('others', 'and then reads nothing more', await get(at(theirs, '/messages'), pam), 404, 'not_found');
}

/** Another app asks who is in a conversation: it speaks for itself, so nothing of the table in matrix.mjs fits. */
export async function memberships(s) {
  const { ada, ben, cyd, dia, lab } = s;
  begin('who is in a conversation');
  const path = '/memberships/check';
  const question = (who, conversations) => ({ type: 'memberships.check', data: { account_uuid: who.uuid, conversations } });
  // A question changes nothing, so it needs no Idempotency-Key.
  const ask = (as, who, conversations, more = {}) => call('POST', path, { as, key: null, ...question(who, conversations), ...more });
  const about = async (who, conversations) => ask(await askingAbout(who.uuid), who, conversations);
  const inside = (data) => data.items.map((one) => one.member).join();

  const first = await about(ben, [s.group, 'g:there-is-none', s.talk, s.labTalk]);
  good('says it for each, in the order asked', first, 200, (data) => data.account_uuid === ben.uuid && inside(data) === 'true,false,true,false' && data.items[0].conversation_id === s.group && data.items[0].is_group && !data.items[2].is_group);
  const uuid = first.data?.items[0].conversation_uuid;
  good('by the UUID too', await about(ben, [uuid]), 200, (data) => inside(data) === 'true' && data.items[0].conversation_id === s.group);
  good('a Silicon is in its own', await about(lab, [s.labTalk]), 200, (data) => inside(data) === 'true');
  const nothing = (data) => data.items.length > 0 && data.items.every((one) => Object.keys(one).sort().join() === 'asked,member' && one.member === false);
  allowed('who is only invited is not in it', await about(dia, [s.group]), 200, nothing);
  allowed('nor a stranger, and what is there looks like what is not', await about(cyd, [s.group, uuid, s.talk, 'g:there-is-none', randomUUID()]), 200, nothing);
  const bens = (await send(lab, ben.id, words('Hello'))).data.conversation_id;
  allowed('nor a custodian who reads along', await about(ada, [bens]), 200, nothing);

  const late = await fresh('late');
  await get('/me', late);
  const group = (await call('POST', '/groups', { as: ada, type: 'create_group', data: { name: `Late ${short()}`, member_ids: [late.id] } })).data.id;
  await call('POST', `/groups/${enc(group)}/accept`, { as: late });
  const proof = await askingAbout(late.uuid);
  good('who joined late is in it', await ask(proof, late, [group]), 200, (data) => inside(data) === 'true');
  await call('POST', `/groups/${enc(group)}/leave`, { as: late });
  for (const on of [0, 1]) allowed(`and who left is not, at once, at copy ${on + 1}`, await ask(proof, late, [group], { on }), 200, nothing);

  const own = await askingAbout(ben.uuid);
  const gone = await askingAbout(ben.uuid);
  await control('POST', 'end-proof', { proof: gone });
  refused('sign-in', 'with no sign-in', await ask(undefined, ben, [s.group]), 401, 'unauthorized');
  refused('sign-in', 'with a proof that has ended', await ask(gone, ben, [s.group]), 401, 'invalid_proof');
  refused('sign-in', 'with a proof that is none', await ask('sap_none', ben, [s.group]), 401, 'invalid_proof');
  refused('sign-in', 'with the sign-in of the account itself', await ask(ben.token, ben, [s.group]), 403, 'app_proof_required');
  refused('app', 'an app that acts for the account', await ask(await proofFor(ben.id, [...SCOPES, 'dm.memberships.check', `account:${ben.uuid}`], { issuing_app: 'briefcase' }), ben, [s.group]), 403, 'app_proof_required');
  refused('app', 'an app DM does not let ask', await ask(await askingAbout(ben.uuid, { issuing_app: 'interface' }), ben, [s.group]), 403, 'proof_issuer_not_allowed');
  refused('app', 'a proof without the scope', await ask(await askingAbout(ben.uuid, { scopes: [`account:${ben.uuid}`] }), ben, [s.group]), 403, 'proof_scope_missing');
  refused('app', 'a proof that names nobody', await ask(await askingAbout(ben.uuid, { scopes: ['dm.memberships.check'] }), ben, [s.group]), 403, 'proof_scope_missing');
  refused('app', 'a proof about somebody else', await ask(own, ada, [s.group]), 403, 'proof_scope_missing');
  refused('app', 'the same proof at another route', await get('/conversations', own), 403, 'proof_not_accepted');

  const { type, data } = question(ben, [s.group]);
  const wrong = async (name, body, status, code, kind = 'application/json') => refused('input', name, await call('POST', path, { as: own, key: null, body, headers: { 'content-type': kind } }), status, code);
  await wrong('a body that is not JSON', '{"type": ', 400, 'invalid_json');
  await wrong('no content type', JSON.stringify({ type, data }), 415, 'unsupported_media_type', 'text/plain');
  await wrong('no envelope', JSON.stringify(data), 422, 'validation_error');
  await wrong('another type', JSON.stringify({ type: 'something.else', data }), 422, 'validation_error');
  await wrong('data that is a list', JSON.stringify({ type, data: ['x', 'y'] }), 422, 'validation_error');
  for (const [name, change] of [['an unknown field', { surprise: true }], ['no conversation', { conversations: [] }], ['more than 100', { conversations: Array(101).fill(s.group) }], ['one that is not in a list', { conversations: s.group }], ['a name that is no address', { conversations: ['nowhere'] }], ['an id in place of the uuid', { account_uuid: ben.id }]]) {
    await wrong(name, JSON.stringify({ type, data: { ...data, ...change } }), 422, 'validation_error');
  }
}

export async function pictures(s) {
  const { cyd } = s;
  begin('custom emoji');
  const [tess, uma] = [await fresh('tess'), await fresh('uma')];
  const url = (name) => `https://files.example/${name}-${short()}.png`;
  const picture = url('parrot');
  const add = (as, name, image_url) => call('POST', '/emojis', { as, type: 'emoji.add', data: { name, image_url } });
  good('is added', await add(tess, 'Parrot', picture), 201, (data) => data.name === 'parrot' && data.image_url === picture);
  good('the same picture again is the same one', await add(tess, 'parrot', picture), 200, (data) => data.name === 'parrot');
  good('another picture gets a number', await add(tess, 'parrot', url('other')), 201, (data) => /^parrot\d+$/.test(data.name));
  good('are listed', await get('/emojis', tess), 200, (data) => data.items.length === 2);
  allowed('nobody else has them', await get('/emojis', uma), 200, (data) => data.items.length === 0);
  allowed('and a name is free for each', await add(uma, 'parrot', url('mine')), 201, (data) => data.name === 'parrot');
  const sent = await send(tess, uma.id, words('Look'));
  const react = (as, emoji) => call('PUT', at(sent.data.conversation_id, `/messages/${idOf(sent)}/reactions`), { as, type: 'reaction.add', data: { emoji } });
  good('is a reaction, with its picture', await react(tess, ':parrot:'), 200, (data) => data.reactions[0].emoji === ':parrot:' && data.reactions[0].image_url === picture);
  good('which stays when it is removed', (await call('DELETE', '/emojis/parrot', { as: tess }), await get(at(sent.data.conversation_id, `/messages/${idOf(sent)}`), uma)), 200, (data) => data.reactions[0].image_url === picture);
  good('one is removed', await call('DELETE', `/emojis/${(await get('/emojis', tess)).data.items[0].name}`, { as: tess }), 204);
  refused('others', "somebody else's is not found", await call('DELETE', '/emojis/parrot', { as: tess }), 404, 'not_found');
  refused('input', 'one that never was', await call('DELETE', '/emojis/never_was', { as: uma }), 404, 'not_found');
  allowed('and stays', await get('/emojis', uma), 200, (data) => data.items.length === 1);

  begin('stickers');
  const starters = await get('/stickers', tess);
  good('everybody starts with some packs', starters, 200, (data) => data.items.length === 5 && data.items.every((pack) => pack.published && pack.installed && !pack.editable && pack.stickers.length > 0 && pack.link.startsWith('http://dm-web.localhost/stickers/')));
  const starter = starters.data.items[0];
  const title = `Cats ${short()}`;
  const wish = { name: title, description: words('Of the third floor'), stickers: [{ image_url: url('cat'), emoji: '🐱' }] };
  const key = randomUUID();
  const make = (as, data, more = {}) => call('POST', '/sticker-packs', { as, type: 'sticker_pack.create', data, ...more });
  const made = await make(tess, wish, { key });
  const pack = made.data;
  const path = (rest = '') => `/sticker-packs/${pack.id}${rest}`;
  good('a pack is made, and one has it', made, 201, (data) => data.name === title && data.owner.id === tess.id && data.installed && data.editable && !data.published && data.stickers.length === 1);
  good('the same request again', await make(tess, wish, { key }), 201, (data) => data.id === pack.id);
  refused('input', 'another with that key', await make(tess, { ...wish, name: 'Dogs' }, { key }), 409, 'conflict');
  allowed('the same key of somebody else makes a pack of their own', await make(uma, wish, { key }), 201, (data) => data.id !== pack.id && data.owner.id === uma.id);
  good('is read', await get(path(), tess), 200, (data) => data.id === pack.id);
  allowed('and by who has its link', await get(path(), uma), 200, (data) => data.name === title && !data.editable && !data.installed);
  const find = (as, more = '') => get(`/sticker-packs?q=${enc(title)}${more}`, as);
  allowed('is not in the store before it is published', await find(uma), 200, (data) => data.items.length === 0 && data.total === 0);
  good('but among one’s own', await find(tess, '&mine=true'), 200, (data) => data.items.length === 1 && data.items[0].id === pack.id);
  const patch = (as, data) => call('PATCH', path(), { as, type: 'sticker_pack.update', data });
  const draw = (as) => call('POST', path('/stickers'), { as, type: 'sticker.add', data: { image_url: url('nap'), emoji: '😴' } });
  const drop = (as, one) => call('DELETE', path(`/stickers/${one}`), { as });
  const refusal = [403, 'forbidden'];
  refused('others', 'nobody else changes it', await patch(uma, { name: 'Mine' }), ...refusal);
  refused('others', 'nor adds to it', await draw(uma), ...refusal);
  refused('others', 'nor takes from it', await drop(uma, pack.stickers[0].id), ...refusal);
  refused('others', 'nor deletes it', await call('DELETE', path(), { as: uma }), ...refusal);
  refused('others', 'nor a pack of DM itself', await call('PATCH', `/sticker-packs/${starter.id}`, { as: tess, type: 'sticker_pack.update', data: { name: 'Mine' } }), ...refusal);
  good('is published', await patch(tess, { published: true }), 200, (data) => data.published === true && data.name === title);
  good('and then found in the store', await find(uma), 200, (data) => data.items.length === 1 && data.total === 1 && data.limit === 20 && data.offset === 0);
  good('the store in pages', await get('/sticker-packs?limit=2&offset=1', uma), 200, (data) => data.items.length === 2 && data.limit === 2 && data.offset === 1 && data.total >= 6);
  for (const query of ['limit=0', 'limit=101', 'offset=-1', 'mine=maybe', 'other=1']) refused('input', `the store with ${query}`, await get(`/sticker-packs?${query}`, uma), 422, 'validation_error');
  good('gets another sticker', await draw(tess), 200, (data) => data.stickers.length === 2);
  const install = (method, as, one = pack.id) => call(method, `/stickers/${one}`, { as });
  allowed('is added by somebody', await install('PUT', uma), 200, (data) => data.installed === true && data.installs === 2);
  good('once, however often', await install('PUT', uma), 200, (data) => data.installs === 2);
  good('and is then among theirs', await get('/stickers', uma), 200, (data) => data.items.some((one) => one.id === pack.id));
  const sticker = pack.stickers[0];
  const worn = await call('POST', '/messages', { as: uma, type: 'message.create', data: { recipient_id: tess.id, sticker: { id: sticker.id } } });
  good('a sticker is sent', worn, 202, (data) => data.sticker.image_url === sticker.image_url && data.sticker.pack_id === pack.id);
  if (worn.status === 202) refused('input', 'and never edited', await call('PATCH', at(worn.data.conversation_id, `/messages/${idOf(worn)}`), { as: uma, type: 'message.updated', data: { message: 'x' } }), 409, 'conflict');
  good('one sticker is taken out', await drop(tess, sticker.id), 200, (data) => data.stickers.length === 1);
  refused('input', 'one that is not there', await drop(tess, sticker.id), 404, 'not_found');
  refused('input', 'the last one stays', await drop(tess, (await get(path(), tess)).data.stickers[0].id), 409, 'conflict');
  if (worn.status === 202) good('what was sent stays as it was', await get(at(worn.data.conversation_id, `/messages/${idOf(worn)}`), tess), 200, (data) => data.sticker.image_url === sticker.image_url);
  allowed('is taken off', await install('DELETE', uma), 204);
  allowed('without touching the owner’s', await get('/stickers', tess), 200, (data) => data.items.some((one) => one.id === pack.id));
  good('a starter pack can go too', await install('DELETE', uma, starter.id), 204);
  good('and does not come back', await get('/stickers', uma), 200, (data) => data.items.every((one) => one.id !== starter.id) && data.items.filter((one) => !one.editable).length === 4);
  good('is deleted', await call('DELETE', path(), { as: tess }), 204);
  for (const [method, where] of [['GET', path()], ['DELETE', path()], ['PUT', `/stickers/${pack.id}`]]) refused('input', `${method} one that is gone`, await call(method, where, { as: tess }), 404, 'not_found');
  refused('input', 'a pack of an id that is none', await get('/sticker-packs/none', cyd), 422, 'validation_error');
  for (const method of ['PUT', 'DELETE']) refused('input', `${method} one of an id that is none`, await call(method, '/stickers/none', { as: tess }), 422, 'validation_error');
}
