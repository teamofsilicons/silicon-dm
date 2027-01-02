// Calls every route of DM; run by ../api-test.sh inside its Docker network. Sets a scene, walks through the areas, and
// ends with the list of what was covered (lib.mjs), which must have every route.
import { at, call, check, begin, control, everybody, finish, fresh, get, idOf, send, short, words } from './lib.mjs';
import { groups, memberships, pictures } from './groups.mjs';
import { limits } from './limits.mjs';
import { neighbours, presence, speech, sync } from './live.mjs';
import { everyRoute } from './matrix.mjs';
import { open, people } from './people.mjs';
import { conversations, messages, silicons } from './talk.mjs';

const began = Date.now();

/** Ada and Ben with a conversation and a group, Ada's Silicon with a bundle, Dia with an invitation; Cyd is in nothing. */
async function scene() {
  const s = { ...(await everybody()), dia: await fresh('dia') };
  const right = async (name, promise) => {
    const answer = await promise;
    if (answer.status >= 300) throw new Error(`the scene: ${name} answered ${answer.status} ${answer.bytes}`);
    return answer.data;
  };
  for (const who of [s.ada, s.ben, s.cyd, s.lab, s.dia]) await right('me', get('/me', who));
  const first = await right('a message', send(s.ada, s.ben.id, words('The first')));
  await right('another', send(s.ada, s.ben.id, words('The second')));
  Object.assign(s, { talk: first.conversation_id, message: first['message-id'] });
  const part = await right("a message of Ada's Silicon", send(s.lab, s.ada.id, words('Part one')));
  const bundle = await right('a bundle', call('POST', at(part.conversation_id, '/bundles'), { as: s.lab, type: 'create_bundle', data: { message_ids: [part['message-id']], display_message: { message: words('In short') } } }));
  Object.assign(s, { labTalk: part.conversation_id, bundled: part['message-id'], bundle: bundle.id });
  const group = await right('a group', call('POST', '/groups', { as: s.ada, type: 'create_group', data: { name: `Scene ${short()}`, member_ids: [s.ben.id, s.dia.id] } }));
  await right('its acceptance', call('POST', `/groups/${encodeURIComponent(group.id)}/accept`, { as: s.ben }));
  const said = await send(s.ada, group.id, words('To the group'));
  Object.assign(s, { group: group.id, groupUuid: group.uuid ?? group.conversation_uuid, groupMessage: idOf(said) });
  s.pack = await right('a sticker pack', call('POST', '/sticker-packs', { as: s.ada, type: 'sticker_pack.create', data: { name: `Scene ${short()}`, stickers: [{ image_url: 'https://files.example/one.png' }] } }));
  s.invitation = (await right('an invitation to chat', call('POST', '/chat-invitations', { as: s.ada, type: 'chat_invitation.create', data: { to: s.dia.id } }))).id;
  return s;
}

/** What the scene looks like, without the times that reading changes. */
async function look(s) {
  const paths = ['/me', '/contacts', '/conversations', '/emojis', '/stickers', '/direct-settings', '/chat-invitations', at(s.talk, '/messages'), at(s.group, '/messages'), at(s.talk, '/pinned-messages'), `/groups/${encodeURIComponent(s.group)}`, `/sticker-packs/${s.pack.id}`, '/voices/si:lab', '/allow-list?for=si:lab', at(s.labTalk, '/messages?include_bundled_members=true')];
  return Object.fromEntries(await Promise.all(paths.map(async (path) => [path, (await get(path, s.ada)).bytes.toString()])));
}

const parts = {
  open, people,
  routes: async (s) => {
    const before = await look(s);
    await everyRoute(s);
    begin('after all that was refused');
    const after = await look(s);
    for (const path of Object.keys(before)) {
      const first = [...before[path]].findIndex((letter, at) => letter !== after[path][at]);
      check(`${path} is as it was`, before[path] === after[path], `was …${before[path].slice(Math.max(0, first - 150), first + 150)}\n       is  …${after[path].slice(Math.max(0, first - 150), first + 150)}`);
    }
  },
  conversations, messages, silicons, groups, memberships, pictures, sync, presence, speech, neighbours, limits,
};

const only = (process.env.ONLY ?? '').split(',').filter(Boolean);
for (const name of only) if (!parts[name]) throw new Error(`there is no area ${name}; there are ${Object.keys(parts).join(', ')}`);
const s = await scene();
let broken = 0;
for (const [name, part] of Object.entries(parts)) {
  if (only.length && !only.includes(name)) continue;
  const start = Date.now();
  try {
    await part(s);
  } catch (error) {
    // The areas do not need each other, so one that stops does not hide the others.
    broken += 1;
    console.log(`FAIL the area ${name} stopped: ${String(error.stack).split('\n').slice(0, 5).join('\n     ')}`);
  }
  await control('GET', 'accounts');
  console.log(`     ${name}: ${((Date.now() - start) / 1000).toFixed(1)} s`);
}
const complete = finish();
if (only.length) console.log('only some areas ran, so this is no proof');
console.log(`took ${Math.round((Date.now() - began) / 1000)} s`);
process.exit(complete && !broken && !only.length ? 0 : 1);
