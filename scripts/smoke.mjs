#!/usr/bin/env node
// Tries a running server the way an app would, with the generated TypeScript and real emails:
//   docker compose -f infra/compose.yml up -d --wait --build
//   cd backend && cp .env.example .env && cargo run
//   node --experimental-transform-types scripts/smoke.mjs
import assert from 'node:assert/strict';
import { createHash, randomUUID } from 'node:crypto';
import { connect } from 'node:net';
import { create, fromBinary, toBinary } from '../proto/node_modules/@bufbuild/protobuf/dist/esm/index.js';
import { ErrorBodySchema } from '../proto/gen/typescript/common_pb.ts';
import { Accounts } from '../proto/gen/typescript/accounts_pb.ts';
import { Files } from '../proto/gen/typescript/files_pb.ts';
import { Projects } from '../proto/gen/typescript/projects_pb.ts';
import { Realtime, SignalSchema } from '../proto/gen/typescript/realtime_pb.ts';
import { Role, Workspaces } from '../proto/gen/typescript/workspaces_pb.ts';

const SERVER = process.env.SERVER_URL ?? 'http://localhost:8090';
const MAILBOX = process.env.MAILBOX_URL ?? 'http://localhost:8026';
const run = Date.now();

/** One function per method, for one signed-in or signed-out person. */
function client(service, token) {
  const feature = service.typeName.split('.').at(-1).toLowerCase();
  return Object.fromEntries(
    service.methods.map((method) => [
      method.localName,
      async (request = {}) => {
        const response = await fetch(`${SERVER}/api/${feature}/${method.name}`, {
          method: 'POST',
          headers: { 'x-command-id': randomUUID(), ...(token && { authorization: `Bearer ${token}` }) },
          body: toBinary(method.input, create(method.input, request)),
        });
        const bytes = new Uint8Array(await response.arrayBuffer());
        if (!response.ok) throw new Error(`${feature}/${method.name}: ${fromBinary(ErrorBodySchema, bytes).key}`);
        return fromBinary(method.output, bytes);
      },
    ]),
  );
}

/** Just enough MQTT 3.1.1 to listen to one topic. Gives a function that waits for the next signal. */
async function listen({ url, clientId, token, topics }, topic) {
  assert.ok(topics.includes(topic), `the token doesn't allow ${topic}`);
  const { hostname, port } = new URL(url);
  const socket = connect(Number(port), hostname);
  const text = (value) => {
    const bytes = Buffer.from(value);
    return Buffer.concat([Buffer.from([bytes.length >> 8, bytes.length & 255]), bytes]);
  };
  const send = (type, ...parts) => {
    const body = Buffer.concat(parts);
    const length = [];
    for (let left = body.length; left > 0 || !length.length; left >>= 7) length.push((left & 127) | (left > 127 ? 128 : 0));
    socket.write(Buffer.concat([Buffer.from([type, ...length]), body]));
  };
  let read = Buffer.alloc(0);
  const chunks = socket[Symbol.asyncIterator]();
  /** The next packet of a type. Everything the server sends here is shorter than 128 bytes. */
  const packet = async (type) => {
    for (;;) {
      while (read.length >= 2 && read.length >= 2 + read[1]) {
        const [first, body] = [read[0], read.subarray(2, 2 + read[1])];
        read = read.subarray(2 + read[1]);
        if (first >> 4 === type) return body;
      }
      const { value, done } = await chunks.next();
      assert.ok(!done, 'the broker ended the connection');
      read = Buffer.concat([read, value]);
    }
  };
  send(0x10, text('MQTT'), Buffer.from([4, 0b11000010, 0, 60]), text(clientId), text('device'), text(token));
  assert.equal((await packet(2))[1], 0, 'the broker refused the token');
  send(0x82, Buffer.from([0, 1]), text(topic), Buffer.from([0]));
  assert.notEqual((await packet(9))[2], 128, 'the broker refused the topic');
  return {
    next: async () => {
      const body = await packet(3);
      return fromBinary(SignalSchema, body.subarray(2 + body.readUInt16BE(0)));
    },
    close: () => socket.destroy(),
  };
}

async function lastEmail(address) {
  const query = encodeURIComponent(`to:"${address}"`);
  const { messages } = await (await fetch(`${MAILBOX}/api/v1/search?query=${query}&limit=1`)).json();
  assert.ok(messages.length, `no email to ${address}`);
  return messages[0].Subject;
}

async function signUp(name) {
  const email = `${name}.${run}@example.com`.toLowerCase();
  const accounts = client(Accounts);
  await accounts.sendCode({ email, language: 'en' });
  const code = (await lastEmail(email)).match(/\d{6}/)[0];
  const device = { name: 'Smoke test', platform: 'linux' };
  const session = await accounts.signUp({ email, code, name, password: `${name} password ${run}`, device });
  return { email, session, accounts: client(Accounts, session.accessToken), workspaces: client(Workspaces, session.accessToken), projects: client(Projects, session.accessToken), files: client(Files, session.accessToken), realtime: client(Realtime, session.accessToken) };
}

const ayu = await signUp('Ayu');
const budi = await signUp('Budi');
const shop = await ayu.workspaces.create({ name: 'Toko' });
await ayu.workspaces.invite({ workspaceId: shop.id, email: budi.email, role: Role.MEMBER, language: 'en' });
assert.match(await lastEmail(budi.email), /Toko/);
const { items: invitations } = await budi.workspaces.myInvitations();
await budi.workspaces.acceptInvitation({ invitationId: invitations[0].id });
assert.equal((await ayu.workspaces.members({ workspaceId: shop.id })).items.length, 2);

// Budi listens, Ayu writes, and Budi reads what changed.
const listening = await listen(await budi.realtime.token(), `workspace/${shop.id}/events`);
const id = randomUUID();
const project = await ayu.projects.create({ id, name: 'Launch Plan', description: 'Initial scope', workspaceId: shop.id });
const { seq } = await listening.next();
const { items: changed } = await budi.realtime.changes({ workspaceId: shop.id, afterSeq: seq - 1n });
assert.deepEqual(changed.map(({ feature, entityId, version }) => [feature, entityId, version]), [['projects', id, 1n]]);
assert.equal((await budi.projects.get({ workspaceId: shop.id, ids: [id] })).items[0].name, 'Launch Plan');
await budi.projects.update({ id, baseVersion: project.version, name: 'Launch Plan v2' });
await assert.rejects(ayu.projects.update({ id, baseVersion: project.version, name: 'Conflicting' }), /version_conflict/);

// Ayu attaches a file, and Budi opens it.
const withFiles = (await ayu.files.limits()).on;
if (withFiles) {
  const bytes = Buffer.from('Launch checklist');
  const md5 = createHash('md5').update(bytes).digest();
  const file = { id: randomUUID(), workspaceId: shop.id, ownerFeature: 'projects', ownerId: id, name: 'list.txt', type: 'text/plain', size: BigInt(bytes.length) };
  await ayu.files.create(file);
  const { parts } = await ayu.files.upload({ id: file.id, parts: [md5] });
  assert.equal((await fetch(parts[0].url, { method: 'PUT', headers: { 'content-md5': md5.toString('base64') }, body: bytes })).status, 200);
  assert.ok((await ayu.files.finish({ id: file.id })).ready);
  const { items: links } = await budi.files.links({ workspaceId: shop.id, ids: [file.id] });
  assert.equal(await (await fetch(links[0].url)).text(), bytes.toString());
}
await ayu.projects.delete({ id });
assert.equal((await ayu.projects.restore({ id })).name, 'Launch Plan v2');

const refreshed = await client(Accounts).refresh({ refreshToken: ayu.session.refreshToken });
assert.equal((await client(Accounts, refreshed.accessToken).me()).name, 'Ayu');
await budi.accounts.signOut();
await assert.rejects(budi.workspaces.list(), /signed_out/);
await assert.rejects(async () => {
  for (;;) await listening.next();
}, /ended the connection/);
listening.close();
console.log(`The server works: sign-up by email, shared workspace, live updates, projects, ${withFiles ? 'files' : 'no files since storage is off'}, refresh and sign-out.`);
