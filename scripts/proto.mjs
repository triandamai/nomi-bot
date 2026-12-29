// Creates .proto files and generates typed code from them. See proto/README.md.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync,
} from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { delimiter, dirname, join, resolve } from 'node:path';
import { emitKeypressEvents } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { isName, pascal, RESERVED, singular, Stop } from './names.mjs';

const REPO = join(dirname(fileURLToPath(import.meta.url)), '..');
const TOOLS = join(REPO, 'proto');
/** The schemas and generated code. Tests point this at a copy. */
const PROTO = join(process.env.PROTO_ROOT ?? REPO, 'proto');
const GEN = join(PROTO, 'gen');

const LANGUAGES = ['kotlin', 'typescript'];
const CHOICE = /^\/\/ generate:(.*)\n/m;
const KOTLIN_ROOT = 'kotlin/app/foundation/proto';

const WIRE = {
  version: '7.2.2',
  sha256: '2f6cf7837d79a068024f9e2526b3f6060fd9c97cecf7edf240da0eb43a7870dc',
};

const USAGE = `usage:
  proto new <name>                      Create proto/<name>.proto to start from
  proto gen [name]                      Generate code for one file, or for all of them
      --kotlin --typescript --all       Choose the languages and remember them. Rust is always included
      --rust-only                       Remember Rust alone
      --pick                            Choose from a list again
  proto check [--against <git ref>]     Fail if generated code is out of date or a change breaks old apps
  proto decode <name.Message> [file]    Print a binary message as text, from a file or a pipe`;

const usage = () => new Stop(USAGE, 2);
const file = (name) => join(PROTO, `${name}.proto`);
const features = () =>
  readdirSync(PROTO).filter((name) => name.endsWith('.proto')).map((name) => name.slice(0, -'.proto'.length)).sort();

function run(tool, args, { missing, ...options } = {}) {
  const result = spawnSync(tool, args, { encoding: 'utf8', maxBuffer: 64 * 1024 * 1024, ...options });
  if (result.error?.code === 'ENOENT' && missing) throw new Stop(missing);
  if (result.error) throw result.error;
  return { ok: result.status === 0, stdout: result.stdout, message: `${result.stderr}${result.stdout}`.trim() };
}

function must(tool, args, options) {
  const result = run(tool, args, options);
  if (!result.ok) throw new Stop(result.message || `${tool} failed`);
  return result.stdout;
}

function withFolder(work) {
  const folder = mkdtempSync(join(tmpdir(), 'proto-'));
  const clean = () => rmSync(folder, { recursive: true, force: true });
  // People know their own files, not the copies in the temporary folder.
  const explain = (error) => {
    if (error instanceof Stop) error.message = error.message.replace(/\S*\/proto-\w+\/schemas\//g, 'proto/');
    throw error;
  };
  return Promise.resolve().then(() => work(folder)).catch(explain).finally(clean);
}

// Tools. Each is only needed by the languages that use it.

let codegenBuilt = false;
function codegen(args) {
  if (!codegenBuilt) {
    const target = join(TOOLS, 'codegen/target/release/proto-codegen');
    if (!existsSync(target)) console.error('Building the Rust generator. This happens once.');
    must('cargo', ['build', '--release', '--locked', '--quiet'], {
      cwd: join(TOOLS, 'codegen'),
      missing: 'Rust is needed to generate code. Install it from https://rustup.rs',
    });
    codegenBuilt = true;
  }
  return must(join(TOOLS, 'codegen/target/release/proto-codegen'), args);
}

function buf(args, options = {}) {
  const bin = join(TOOLS, 'node_modules/.bin');
  if (!existsSync(join(bin, 'buf'))) {
    console.error('Installing the schema tools. This happens once.');
    must('npm', ['ci', '--ignore-scripts', '--no-fund', '--no-audit'], { cwd: TOOLS });
  }
  const env = { ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}` };
  return run(join(bin, 'buf'), args, { env, ...options });
}

async function wireJar() {
  const folder = join(process.env.XDG_CACHE_HOME ?? join(homedir(), '.cache'), 'foundation');
  const jar = join(folder, `wire-compiler-${WIRE.version}.jar`);
  const matches = (bytes) => createHash('sha256').update(bytes).digest('hex') === WIRE.sha256;
  if (existsSync(jar) && matches(readFileSync(jar))) return jar;

  const base = 'https://repo1.maven.org/maven2/com/squareup/wire/wire-compiler';
  const url = `${base}/${WIRE.version}/wire-compiler-${WIRE.version}-jar-with-dependencies.jar`;
  console.error(`Downloading the Kotlin generator (Wire ${WIRE.version}, 15 MB). This happens once.`);
  const response = await fetch(url).catch(() => null);
  if (!response?.ok) throw new Stop(`Couldn't download ${url}. Check your connection and try again.`);
  const bytes = Buffer.from(await response.arrayBuffer());
  if (!matches(bytes)) throw new Stop(`${url} isn't the file this script expects, so it wasn't used.`);
  mkdirSync(folder, { recursive: true });
  const partial = `${jar}.${process.pid}`;
  writeFileSync(partial, bytes);
  renameSync(partial, jar);
  return jar;
}

// The choice of languages, kept in the first line of each file.

function savedChoice(name) {
  const line = readFileSync(file(name), 'utf8').match(CHOICE);
  if (!line) return null;
  const chosen = line[1].split(',').map((word) => word.trim()).filter((word) => word && word !== 'rust');
  const unknown = chosen.filter((language) => !LANGUAGES.includes(language));
  if (unknown.length) {
    throw new Stop(`${name}.proto: "${unknown.join(', ')}" in the generate line isn't one of ${LANGUAGES.join(', ')}.`);
  }
  return LANGUAGES.filter((language) => chosen.includes(language));
}

function withChoice(source, languages) {
  return `// generate: ${languages.join(', ') || 'rust'}\n${source.replace(CHOICE, '')}`;
}

function pick(name, start) {
  const { stdin, stdout } = process;
  return new Promise((done, fail) => {
    const chosen = new Set(start);
    let at = 0;
    const draw = (again) => {
      if (again) stdout.write(`\x1b[${LANGUAGES.length + 1}A`);
      stdout.write('  [x] rust (always)\x1b[K\n');
      LANGUAGES.forEach((language, i) => {
        stdout.write(`${i === at ? '>' : ' '} [${chosen.has(language) ? 'x' : ' '}] ${language}\x1b[K\n`);
      });
    };
    const finish = () => {
      stdin.off('keypress', press);
      stdin.setRawMode(false);
      stdin.pause();
    };
    const press = (_, key) => {
      if ((key.ctrl && key.name === 'c') || key.name === 'escape') {
        finish();
        fail(new Stop('Nothing was changed.', 130));
        return;
      }
      if (key.name === 'return') {
        finish();
        done(LANGUAGES.filter((language) => chosen.has(language)));
        return;
      }
      if (key.name === 'up') at = (at + LANGUAGES.length - 1) % LANGUAGES.length;
      if (key.name === 'down') at = (at + 1) % LANGUAGES.length;
      if (key.name === 'space' && !chosen.delete(LANGUAGES[at])) chosen.add(LANGUAGES[at]);
      draw(true);
    };
    emitKeypressEvents(stdin);
    stdin.setRawMode(true);
    stdin.on('keypress', press);
    stdin.resume();
    stdout.write(`${name}.proto: space to tick, enter to generate\n`);
    draw(false);
  });
}

// Generating. Everything is written to a temporary folder first, so a mistake leaves the old code alone.

function checkImports(name, languages, choices) {
  for (const [, used] of readFileSync(file(name), 'utf8').matchAll(/^import (?:public )?"([\w/]+)\.proto";/gm)) {
    if (used.startsWith('google/')) continue;
    if (!existsSync(file(used))) throw new Stop(`${name}.proto uses ${used}.proto, which doesn't exist.`);
    const has = choices[used] ?? savedChoice(used) ?? [];
    const lacking = languages.filter((language) => !has.includes(language));
    if (lacking.length) {
      const flags = [...new Set([...has, ...lacking])].map((language) => `--${language}`).join(' ');
      const fix = `Run: scripts/proto gen ${used} ${flags}`;
      throw new Stop(`${name}.proto uses ${used}.proto, which isn't generated for ${lacking.join(' or ')}. ${fix}`);
    }
  }
}

/** Generated code would have two things of the same name, and the error for that is hard to read. */
function checkNames(name) {
  const source = readFileSync(file(name), 'utf8');
  const messages = new Set([...source.matchAll(/^\s*message (\w+)/gm)].map(([, message]) => message));
  for (const [, method] of source.matchAll(/^\s*rpc (\w+)/gm)) {
    if (!messages.has(method)) continue;
    throw new Stop(`${name}.proto: a method and a message have the same name, ${method}. Call the message ${method}Request.`);
  }
}

/** Writes the code for these features under `out`, laid out like proto/gen. */
async function generate(choices, folder, out) {
  const schemas = join(folder, 'schemas');
  mkdirSync(schemas, { recursive: true });
  cpSync(join(PROTO, 'buf.yaml'), join(schemas, 'buf.yaml'));
  for (const name of features()) {
    const source = readFileSync(file(name), 'utf8');
    writeFileSync(join(schemas, `${name}.proto`), choices[name] ? withChoice(source, choices[name]) : source);
  }

  const chose = (language) => Object.keys(choices).filter((name) => choices[name].includes(language));
  mkdirSync(join(out, 'rust/src'), { recursive: true });
  for (const [name, languages] of Object.entries(choices)) {
    checkImports(name, languages, choices);
    checkNames(name);
    const raw = join(folder, 'raw', name);
    codegen([schemas, name, raw, ...(languages.includes('kotlin') ? ['--kotlin'] : [])]);
    cpSync(join(raw, 'rust', `${name}.rs`), join(out, 'rust/src', `${name}.rs`));
    if (languages.includes('kotlin')) cpSync(join(raw, 'kotlin'), join(out, 'kotlin'), { recursive: true });
  }

  const kotlin = chose('kotlin');
  if (kotlin.length) {
    must(
      'java',
      ['-jar', await wireJar(), `--proto_path=${schemas}`, `--kotlin_out=${join(out, 'kotlin')}`,
        '--kotlin_rpc_role=none', ...kotlin.map((name) => `${name}.proto`)],
      { missing: 'Java 17 or newer is needed to generate Kotlin. Install it, or use --typescript or --rust-only.' },
    );
    writeFileSync(join(out, KOTLIN_ROOT, 'ProtoCalls.kt'), PROTO_CALLS);
  }

  const typescript = chose('typescript');
  if (typescript.length) {
    const plugin = { local: 'protoc-gen-es', out: join(out, 'typescript'), opt: ['target=ts', 'import_extension=js'] };
    const paths = typescript.flatMap((name) => ['--path', join(schemas, `${name}.proto`)]);
    const template = JSON.stringify({ version: 'v2', plugins: [plugin] });
    const result = buf(['generate', schemas, '--template', template, ...paths]);
    if (!result.ok) throw new Stop(result.message);
  }
}

const PROTO_CALLS = `// @generated by scripts/proto. Do not edit.
package app.foundation.proto

import com.squareup.wire.ProtoAdapter
import kotlinx.coroutines.flow.Flow

/** What the generated clients use. The app provides it. */
interface ProtoCalls {
    /** Sends a request and returns its answer. */
    suspend fun <Q : Any, R : Any> call(
        feature: String,
        method: String,
        request: Q,
        encode: ProtoAdapter<Q>,
        decode: ProtoAdapter<R>,
    ): R

    /** The answer now, and again whenever it changes. */
    fun <Q : Any, R : Any> watch(
        feature: String,
        method: String,
        request: Q,
        encode: ProtoAdapter<Q>,
        decode: ProtoAdapter<R>,
    ): Flow<Watched<R>>
}

/** An answer, or while there is none yet, why, such as \`offline\`. */
data class Watched<out R : Any>(val answer: R? = null, val problem: String? = null)
`;

/** Every path under proto/gen that belongs to one feature. */
const outputs = (name) => [`rust/src/${name}.rs`, `${KOTLIN_ROOT}/${name}`, `typescript/${name}_pb.ts`];

function rustModules(names) {
  return `//! @generated by scripts/proto. Do not edit.\n\n${names.map((name) => `pub mod ${name};\n`).join('')}`;
}

const generatedFeatures = () => {
  const list = (path) => (existsSync(join(GEN, path)) ? readdirSync(join(GEN, path)) : []);
  const names = [
    ...list('rust/src').filter((name) => name.endsWith('.rs') && name !== 'lib.rs').map((name) => name.slice(0, -3)),
    ...list(KOTLIN_ROOT).filter((name) => !name.endsWith('.kt')),
    ...list('typescript').filter((name) => name.endsWith('_pb.ts')).map((name) => name.slice(0, -'_pb.ts'.length)),
  ];
  return [...new Set(names)].sort();
};

function replace(from, to) {
  rmSync(to, { recursive: true, force: true });
  if (!existsSync(from)) return;
  mkdirSync(dirname(to), { recursive: true });
  cpSync(from, to, { recursive: true });
}

// Commands

function newFile([name, ...extra]) {
  if (extra.length) throw usage();
  if (!isName(name)) {
    throw new Stop('Use a lowercase name, with _ between words. For example: scripts/proto new order_items');
  }
  if (RESERVED.has(name)) throw new Stop(`"${name}" is a reserved word in Rust or Kotlin. Choose another name.`);
  if (existsSync(file(name))) throw new Stop(`proto/${name}.proto already exists. Nothing was changed.`);

  const service = pascal(name);
  const item = singular(service);
  writeFileSync(
    file(name),
    `syntax = "proto3";

package foundation.${name}.v1;

option java_package = "app.foundation.proto.${name}";

message ${item} {
  string id = 1;
  string title = 2;
  int64 version = 3;
}

message Create${item} {
  string id = 1;
  string title = 2;
}

service ${service} {
  rpc Create(Create${item}) returns (${item});
}
`,
  );
  console.log(`Created proto/${name}.proto. Edit it, then run: scripts/proto gen ${name}`);
}

async function gen(args) {
  const flags = args.filter((arg) => arg.startsWith('--')).map((arg) => arg.slice(2));
  const names = args.filter((arg) => !arg.startsWith('--'));
  const known = [...LANGUAGES, 'all', 'rust-only', 'pick'];
  if (names.length > 1 || flags.some((flag) => !known.includes(flag))) throw usage();
  const chosen = LANGUAGES.filter((language) => flags.includes(language) || flags.includes('all'));
  if (flags.includes('rust-only') && chosen.length) throw new Stop('--rust-only can\'t be combined with a language.');
  if (names.length && !existsSync(file(names[0]))) {
    throw new Stop(`proto/${names[0]}.proto doesn't exist. Create it with: scripts/proto new ${names[0]}`);
  }

  const choices = {};
  for (const name of names.length ? names : features()) {
    const saved = savedChoice(name);
    if (chosen.length || flags.includes('rust-only')) {
      choices[name] = chosen;
    } else if (saved && !flags.includes('pick')) {
      choices[name] = saved;
    } else if (process.stdin.isTTY && process.stdout.isTTY) {
      choices[name] = await pick(name, saved ?? []);
    } else {
      throw new Stop(`Choose languages for ${name}.proto with --kotlin, --typescript, --all or --rust-only.`);
    }
  }

  await withFolder(async (folder) => {
    const out = join(folder, 'gen');
    await generate(choices, folder, out);
    for (const [name, languages] of Object.entries(choices)) {
      const source = readFileSync(file(name), 'utf8');
      const updated = withChoice(source, languages);
      if (updated !== source) writeFileSync(file(name), updated);
      for (const path of outputs(name)) replace(join(out, path), join(GEN, path));
    }
    const calls = `${KOTLIN_ROOT}/ProtoCalls.kt`;
    if (existsSync(join(out, calls))) replace(join(out, calls), join(GEN, calls));
  });

  const current = features();
  if (!names.length) {
    for (const name of generatedFeatures().filter((name) => !current.includes(name))) {
      for (const path of outputs(name)) rmSync(join(GEN, path), { recursive: true, force: true });
      console.log(`${name}: removed, because proto/${name}.proto is gone`);
    }
  }
  const modules = generatedFeatures().filter((name) => existsSync(join(GEN, `rust/src/${name}.rs`)));
  writeFileSync(join(GEN, 'rust/src/lib.rs'), rustModules(modules));
  for (const [name, languages] of Object.entries(choices)) console.log(`${name}: ${['rust', ...languages].join(', ')}`);
}

function same(a, b) {
  if (!existsSync(a) || !existsSync(b)) return existsSync(a) === existsSync(b);
  return run('diff', ['-rq', a, b]).ok;
}

async function check(args) {
  if (args.length && (args.length !== 2 || args[0] !== '--against')) throw usage();
  const problems = [];
  const names = features();

  const choices = {};
  for (const name of names) {
    choices[name] = savedChoice(name);
    if (!choices[name]) throw new Stop(`${name}.proto has never been generated. Run: scripts/proto gen ${name}`);
  }
  await withFolder(async (folder) => {
    const out = join(folder, 'gen');
    await generate(choices, folder, out);
    for (const name of names) {
      if (!outputs(name).every((path) => same(join(out, path), join(GEN, path)))) {
        problems.push(`The code for ${name}.proto is out of date. Run: scripts/proto gen ${name}`);
      }
    }
    for (const name of generatedFeatures().filter((name) => !names.includes(name))) {
      problems.push(`proto/${name}.proto is gone but its code is still there. Run: scripts/proto gen`);
    }
    writeFileSync(join(out, 'rust/src/lib.rs'), rustModules(names));
    const shared = ['rust/src/lib.rs', `${KOTLIN_ROOT}/ProtoCalls.kt`];
    if (!problems.length && !shared.every((path) => same(join(out, path), join(GEN, path)))) {
      problems.push('The shared generated files are out of date. Run: scripts/proto gen');
    }
  });

  const lint = buf(['lint', PROTO]);
  if (!lint.ok) problems.push(lint.message);

  const ref = args[1] ?? stagingRef();
  if (ref) {
    await withFolder((folder) => {
      const listed = git(['ls-tree', '--name-only', ref, 'proto/']);
      if (!listed.ok) throw new Stop(`Couldn't read ${ref} from git. Fetch it first, or name another with --against.`);
      const earlier = listed.stdout.split('\n').filter((path) => path.endsWith('.proto') || path.endsWith('buf.yaml'));
      if (!earlier.some((path) => path.endsWith('.proto'))) {
        console.log(`No schemas on ${ref} yet, so there is nothing to break.`);
        return;
      }
      for (const path of earlier) {
        writeFileSync(join(folder, path.slice('proto/'.length)), must('git', ['show', `${ref}:${path}`], { cwd: dirname(PROTO) }));
      }
      const breaking = buf(['breaking', PROTO, '--against', folder]);
      if (!breaking.ok) problems.push(`These changes would break apps that are already installed:\n${breaking.message}`);
    });
  } else {
    console.log('No staging branch has been fetched, so changes weren\'t compared with it.');
  }

  if (problems.length) throw new Stop(problems.join('\n\n'));
  console.log('Generated code is current, and nothing breaks older apps.');
}

const git = (args) => run('git', args, { cwd: dirname(PROTO) });

function stagingRef() {
  const { ok, stdout } = run(join(REPO, 'scripts/pr-base.sh'), ['--offline'], { cwd: dirname(PROTO) });
  return ok ? `origin/${stdout.trim()}` : null;
}

function decode([type, path, ...extra]) {
  const [, name, message] = type?.match(/^([a-z0-9_]+)\.([\w.]+)$/) ?? [];
  if (!message || extra.length) throw usage();
  if (!existsSync(file(name))) throw new Stop(`proto/${name}.proto doesn't exist.`);
  if (path && !existsSync(resolve(path))) throw new Stop(`${path} doesn't exist.`);
  if (!path && process.stdin.isTTY) throw new Stop('Name a file, or pipe the message in.');
  const input = readFileSync(path ? resolve(path) : 0);
  const result = buf(
    ['convert', PROTO, '--type', `foundation.${name}.v1.${message}`, '--from', '-#format=binpb', '--to', '-#format=txtpb'],
    { input },
  );
  if (!result.ok) throw new Stop(result.message);
  console.log(result.stdout.trimEnd());
}

const [command, ...args] = process.argv.slice(2);
try {
  const work = { new: newFile, gen, check, decode }[command];
  if (!work) throw usage();
  await work(args);
} catch (error) {
  if (!(error instanceof Stop)) throw error;
  console.error(error.message);
  process.exitCode = error.code;
}
