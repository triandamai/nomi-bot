import assert from 'node:assert/strict';
import { execFile, spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { describe, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const REPO = join(dirname(fileURLToPath(import.meta.url)), '../..');
const SCRIPT = join(REPO, 'scripts/proto');

/** A folder with its own copy of the schemas and generated code. The tools come from this repo. */
function sandbox(t) {
  const root = realpathSync(mkdtempSync(join(tmpdir(), 'proto-')));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  mkdirSync(join(root, 'proto'));
  for (const name of readdirSync(join(REPO, 'proto'))) {
    if (name.endsWith('.proto') || name === 'buf.yaml') cpSync(join(REPO, 'proto', name), join(root, 'proto', name));
  }
  if (existsSync(join(REPO, 'proto/gen'))) {
    cpSync(join(REPO, 'proto/gen'), join(root, 'proto/gen'), {
      recursive: true,
      filter: (path) => !path.endsWith('/target'),
    });
  }
  const env = { ...process.env, PROTO_ROOT: root };
  const at = (path) => join(root, 'proto', path);
  return {
    root,
    has: (path) => existsSync(at(path)),
    read: (path) => readFileSync(at(path), 'utf8'),
    write: (path, text) => writeFileSync(at(path), text),
    edit: (path, from, to) => {
      const text = readFileSync(at(path), 'utf8');
      assert.ok(text.includes(from), `${path} has no ${from}`);
      writeFileSync(at(path), text.replace(from, to));
    },
    remove: (path) => rmSync(at(path), { recursive: true }),
    git: (...args) => {
      const config = ['-c', 'user.name=Test', '-c', 'user.email=test@example.com', '-c', 'core.hooksPath=/dev/null'];
      const result = spawnSync('git', [...config, ...args], { cwd: root, encoding: 'utf8' });
      assert.equal(result.status, 0, result.stderr);
      return result.stdout.trim();
    },
    proto: (...args) =>
      new Promise((resolve) => {
        const child = execFile(SCRIPT, args, { env, cwd: root, encoding: 'buffer' }, (error, stdout, stderr) =>
          resolve({ code: error ? error.code : 0, out: `${stdout}${stderr}` }),
        );
        child.stdin.end();
      }),
    withInput: (input, ...args) => spawnSync(SCRIPT, args, { env, cwd: root, input, encoding: 'utf8' }),
    /** Runs in a real terminal and presses the keys once the picker shows. */
    inTerminal: (keys, ...args) =>
      new Promise((resolve) => {
        execFile('python3', [join(REPO, 'proto/tests/terminal.py'), keys, SCRIPT, ...args], { env, cwd: root }, (error, stdout, stderr) =>
          resolve({ code: error ? error.code : 0, out: `${stdout}${stderr}` }),
        );
      }),
  };
}

const ORDERS_KT = 'gen/kotlin/app/foundation/proto/orders';

describe('proto', { concurrency: 4 }, () => {
  test('new writes a starter file and never overwrites', async (t) => {
    const box = sandbox(t);
    assert.equal((await box.proto('new', 'orders')).code, 0);
    assert.match(box.read('orders.proto'), /service Orders \{/);
    box.write('orders.proto', 'mine');
    assert.equal((await box.proto('new', 'orders')).code, 1);
    assert.equal(box.read('orders.proto'), 'mine');
  });

  test('new refuses names that would break a language or leave the folder', async (t) => {
    const box = sandbox(t);
    for (const name of ['Orders', '../x', '1st', 'a-b', 'type', 'object', '']) {
      assert.equal((await box.proto('new', name)).code, 1, name);
    }
  });

  test('starter files generate, whatever the plural', async (t) => {
    const box = sandbox(t);
    for (const name of ['categories', 'status', 'order_items']) {
      await box.proto('new', name);
      const { code, out } = await box.proto('gen', name, '--all');
      assert.equal(code, 0, out);
    }
    assert.match(box.read('categories.proto'), /message Category \{/);
    assert.match(box.read('gen/rust/src/lib.rs'), /pub mod order_items;/);
  });

  test('gen remembers the languages and gives the same output twice', async (t) => {
    const box = sandbox(t);
    await box.proto('new', 'orders');
    const first = await box.proto('gen', 'orders', '--kotlin');
    assert.equal(first.code, 0, first.out);
    assert.equal(box.read('orders.proto').split('\n')[0], '// generate: kotlin');
    assert.ok(box.has(`${ORDERS_KT}/OrdersClient.kt`));
    assert.ok(box.has('gen/rust/src/orders.rs'));
    assert.ok(!box.has('gen/typescript/orders_pb.ts'));
    box.git('init', '-q');
    box.git('add', '-A');
    box.git('commit', '-qm', 'one');
    assert.equal((await box.proto('gen', 'orders')).code, 0);
    assert.equal(box.git('status', '--porcelain'), '');
  });

  test('turning a language off removes only its own files', async (t) => {
    const box = sandbox(t);
    await box.proto('new', 'orders');
    await box.proto('gen', 'orders', '--all');
    const { code, out } = await box.proto('gen', 'orders', '--rust-only');
    assert.equal(code, 0, out);
    assert.ok(!box.has(ORDERS_KT));
    assert.ok(!box.has('gen/typescript/orders_pb.ts'));
    assert.ok(box.has('gen/kotlin/app/foundation/proto/projects/ProjectsClient.kt'));
    assert.ok(box.has('gen/typescript/projects_pb.ts'));
    assert.equal((await box.proto('gen', 'orders')).code, 0);
    assert.ok(!box.has(ORDERS_KT));
  });

  test('without a terminal or a saved choice, gen lists the flags and writes nothing', async (t) => {
    const box = sandbox(t);
    await box.proto('new', 'orders');
    const before = box.read('orders.proto');
    const { code, out } = await box.proto('gen', 'orders');
    assert.equal(code, 1);
    assert.match(out, /--kotlin/);
    assert.match(out, /--rust-only/);
    assert.equal(box.read('orders.proto'), before);
    assert.ok(!box.has('gen/rust/src/orders.rs'));
  });

  test('the picker ticks languages, and Rust is always on', async (t) => {
    const box = sandbox(t);
    await box.proto('new', 'orders');
    const { code, out } = await box.inTerminal('down,space,enter', 'gen', 'orders');
    assert.equal(code, 0, out);
    assert.match(out, /\[x\] rust/);
    assert.equal(box.read('orders.proto').split('\n')[0], '// generate: typescript');
  });

  test('leaving the picker changes nothing', async (t) => {
    const box = sandbox(t);
    await box.proto('new', 'orders');
    const before = box.read('orders.proto');
    assert.equal((await box.inTerminal('ctrl-c', 'gen', 'orders')).code, 130);
    assert.equal(box.read('orders.proto'), before);
    assert.ok(!box.has('gen/rust/src/orders.rs'));
  });

  test('--pick asks again, starting from the saved choice', async (t) => {
    const box = sandbox(t);
    const { code, out } = await box.inTerminal('space,enter', 'gen', 'projects', '--pick');
    assert.equal(code, 0, out);
    assert.equal(box.read('projects.proto').split('\n')[0], '// generate: typescript');
  });

  test('a mistake in the file is explained and leaves earlier output alone', async (t) => {
    const box = sandbox(t);
    const before = box.read('gen/rust/src/projects.rs');
    box.edit('projects.proto', 'string workspace_id = 2;', 'string workspace_id = 1;');
    const { code, out } = await box.proto('gen');
    assert.equal(code, 1);
    assert.match(out, /projects\.proto/);
    assert.match(out, /already used/);
    assert.equal(box.read('gen/rust/src/projects.rs'), before);
  });

  test('errors name the file you wrote, and explain names that clash', async (t) => {
    const box = sandbox(t);
    box.edit('projects.proto', 'string workspace_id = 2;', 'strin workspace_id = 2;');
    const typo = await box.proto('gen');
    assert.match(typo.out, /^projects\.proto:\d+:/m);
    assert.doesNotMatch(typo.out, /schemas/);
    box.edit('projects.proto', 'strin workspace_id = 2;', 'string workspace_id = 2;');
    box.edit('projects.proto', 'rpc Delete(DeleteProject)', 'rpc DeleteProject(DeleteProject)');
    const clash = await box.proto('gen');
    assert.equal(clash.code, 1);
    assert.match(clash.out, /method and a message.*same name/i);
  });

  test('things the generator does not support are refused by name', async (t) => {
    const box = sandbox(t);
    const original = box.read('projects.proto');
    for (const [from, to, message] of [
      ['rpc Create(CreateProject)', 'rpc Create(stream CreateProject)', /streaming/i],
      ['string workspace_id = 2;', 'string string = 2;', /string.*same name as its type/],
      ['package foundation.projects.v1;', 'package other.projects.v1;', /foundation\.projects\.v1/],
    ]) {
      box.write('projects.proto', original);
      box.edit('projects.proto', from, to);
      const { code, out } = await box.proto('gen', 'projects');
      assert.equal(code, 1, to);
      assert.match(out, message);
    }
    box.write('projects.proto', original.replace(/^\/\/ generate:.*$/m, '// generate: kotlni'));
    assert.match((await box.proto('gen', 'projects')).out, /kotlni/);
  });

  test('files can use each other, but not one that lacks the language', async (t) => {
    const box = sandbox(t);
    await box.proto('new', 'orders');
    box.edit('orders.proto', 'syntax = "proto3";', 'syntax = "proto3";\nimport "projects.proto";');
    box.edit('orders.proto', 'string title = 2;', 'string title = 2;\n  foundation.projects.v1.Project project = 9;');
    const all = await box.proto('gen', 'orders', '--all');
    assert.equal(all.code, 0, all.out);
    assert.match(box.read('gen/rust/src/orders.rs'), /crate::projects::Project/);
    await box.proto('gen', 'orders', '--rust-only');
    assert.equal((await box.proto('gen', 'projects', '--rust-only')).code, 0);
    const missing = await box.proto('gen', 'orders', '--kotlin');
    assert.equal(missing.code, 1);
    assert.match(missing.out, /projects\.proto.*kotlin/i);
  });

  test('gen without a name also clears what a deleted file left behind', async (t) => {
    const box = sandbox(t);
    box.remove('projects.proto');
    assert.match((await box.proto('check')).out, /projects/);
    const { code, out } = await box.proto('gen');
    assert.equal(code, 0, out);
    assert.ok(!box.has('gen/rust/src/projects.rs'));
    assert.ok(!box.has('gen/typescript/projects_pb.ts'));
    assert.ok(!box.has('gen/kotlin/app/foundation/proto/projects'));
    assert.doesNotMatch(box.read('gen/rust/src/lib.rs'), /projects/);
  });

  test('check passes when current and names what is stale without changing it', async (t) => {
    const box = sandbox(t);
    const fresh = await box.proto('check');
    assert.equal(fresh.code, 0, fresh.out);
    const before = box.read('gen/rust/src/projects.rs');
    box.edit('projects.proto', 'message DeletedProject {', 'message Extra { string id = 1; }\n\nmessage DeletedProject {');
    const { code, out } = await box.proto('check');
    assert.equal(code, 1);
    assert.match(out, /proto gen projects/);
    assert.equal(box.read('gen/rust/src/projects.rs'), before);
  });

  test('check refuses changes that would break apps already installed', async (t) => {
    const box = sandbox(t);
    box.git('init', '-q');
    box.git('add', '-A');
    box.git('commit', '-qm', 'released');
    const original = box.read('projects.proto');
    const check = async (from, to) => {
      box.write('projects.proto', original);
      box.edit('projects.proto', from, to);
      await box.proto('gen', 'projects');
      return box.proto('check', '--against', 'HEAD');
    };
    const added = await check('message DeletedProject {', 'message Extra { string id = 1; }\n\nmessage DeletedProject {');
    assert.equal(added.code, 0, added.out);
    const renumbered = await check('string name = 4;', 'string name = 24;');
    assert.equal(renumbered.code, 1);
    assert.match(renumbered.out, /would break apps/);
    const removed = await check(original.match(/ {2}rpc Delete.*\n/)[0], '');
    assert.equal(removed.code, 1);
    assert.match(removed.out, /Delete/);
    assert.equal((await box.proto('check', '--against', 'nowhere')).code, 1);
  });

  test('decode prints a message as text, from a file or a pipe', async (t) => {
    const box = sandbox(t);
    const bytes = Buffer.from(
      '0a2430313939663061612d376331652d373030302d383030302d303030303030303030303031120477732d31220b4c61756e636820506c616e2a0753686970207631',
      'hex',
    );
    writeFileSync(join(box.root, 'message.bin'), bytes);
    const fromFile = await box.proto('decode', 'projects.CreateProject', 'message.bin');
    assert.equal(fromFile.code, 0, fromFile.out);
    assert.match(fromFile.out, /name: ?"Launch Plan"/);
    assert.match(box.withInput(bytes, 'decode', 'projects.CreateProject').stdout, /description: ?"Ship v1"/);
    assert.equal((await box.proto('decode', 'projects.Nothing', 'message.bin')).code, 1);
    assert.equal((await box.proto('decode', 'projects.CreateProject', 'missing.bin')).code, 1);
  });

  test('Kotlin asks for what is required and uses Kotlin names', (t) => {
    const client = sandbox(t).read('gen/kotlin/app/foundation/proto/projects/ProjectsClient.kt');
    assert.match(client, /id: String,/);
    assert.match(client, /workspaceId: String,/);
    assert.match(client, /name: String,/);
    assert.match(client, /contextContent: String\? = null,/);
    assert.match(client, /baseVersion: Long,/);
  });

  test('only a method marked for it can be watched', async (t) => {
    const box = sandbox(t);
    const client = () => box.read('gen/kotlin/app/foundation/proto/projects/ProjectsClient.kt');
    box.edit('projects.proto', '  // Can be watched.\n  rpc Get(', '  rpc Get(');
    const { code, out } = await box.proto('gen', 'projects');
    assert.equal(code, 0, out);
    assert.match(client(), /fun watchList\([^)]*\): Flow<Watched<ProjectList>>/);
    assert.doesNotMatch(client(), /watchGet|watchCreate/);
    assert.match(client(), /suspend fun get\(/);
  });

  test('fields named after Kotlin words still work', async (t) => {
    const box = sandbox(t);
    box.edit('projects.proto', 'message DeleteProject {', 'message DeleteProject {\n  string value = 8;\n  string object = 9;');
    const { code, out } = await box.proto('gen', 'projects');
    assert.equal(code, 0, out);
    const client = box.read('gen/kotlin/app/foundation/proto/projects/ProjectsClient.kt');
    const message = box.read('gen/kotlin/app/foundation/proto/projects/DeleteProject.kt');
    assert.match(client, /value: String,/);
    assert.match(client, /value_ = value,/);
    assert.match(client, /object_ = object_,/);
    assert.match(message, /val value_: String/);
    assert.match(message, /val object_: String/);
  });

  test('TypeScript writes the same bytes as the other languages', async () => {
    const { create, fromBinary, toBinary } = await import('@bufbuild/protobuf');
    const { CreateProjectSchema } = await import('../gen/typescript/projects_pb.ts');
    const project = {
      id: '0199f0aa-7c1e-7000-8000-000000000001',
      workspaceId: 'ws-1',
      name: 'Launch Plan',
      description: 'Ship v1',
    };
    const bytes = toBinary(CreateProjectSchema, create(CreateProjectSchema, project));
    const expected = '0a2430313939663061612d376331652d373030302d383030302d303030303030303030303031120477732d31220b4c61756e636820506c616e2a0753686970207631';
    assert.equal(Buffer.from(bytes).toString('hex'), expected);
    assert.equal(fromBinary(CreateProjectSchema, bytes).name, project.name);
  });

  test('unknown commands and flags print the usage', async (t) => {
    const box = sandbox(t);
    for (const args of [[], ['make'], ['gen', '--swift'], ['gen', 'projects', 'extra']]) {
      const { code, out } = await box.proto(...args);
      assert.equal(code, 2, args.join(' '));
      assert.match(out, /proto new/);
    }
    assert.equal((await box.proto('gen', 'nothing')).code, 1);
  });
});
