// Writes a first version of a feature. Optional: see docs/adding-a-feature.md for the steps by hand.
import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import * as backend from './generator/backend.mjs';
import { composeFiles } from './generator/compose.mjs';
import { readFields, SQL } from './generator/fields.mjs';
import { protoFile } from './generator/proto.mjs';
import { backendLines, composeLines, sdkLines, webLines } from './generator/register.mjs';
import { neededColumns, rowsFor } from './generator/samples.mjs';
import * as sdk from './generator/sdk.mjs';
import { webFiles } from './generator/web.mjs';
import { isName, pascal, RESERVED, singular, Stop } from './names.mjs';

/** Tests point this at a copy. */
const ROOT = process.env.FEATURE_ROOT ?? join(dirname(fileURLToPath(import.meta.url)), '..');

const USAGE = `usage: feature new <name> --fields "title:text, total:money, note:text?"
  Writes the messages, table, server, offline part and tests of a feature. Everything after that is yours to change.

  Types: text  int  money  bool  date  datetime  enum(a|b)  ref(feature)
  A ? at the end makes a field optional. Money is in whole minor units, such as cents.

  --ui compose|web|all   Also write a first screen for the apps, the website or both
  --files                Let people attach files to each of them
  --only backend         Leave out everything on the device
  --one <word>           What one of them is called, when it isn't the name without its s
  --dry-run              List the files without writing them
  --write-only           Don't generate, format or lock afterwards`;

/** The code around a record uses these names for something else. */
const TAKEN = new Set(
  ('Any Answer AppError Arrangement Box ButtonKind Change ChangeList ChangesRequest Column Context CurrentWorkspace Default ' +
    'Deleted Device Driver Edit Err Event Feature Flow Icons Int LazyColumn List Long Map Message Modifier Network None ' +
    'Nothing Ok Operation Option Page Person PgConnection PgPool Preferences Records Refused RequestContext Result Role Row ' +
    'SdkError Self ServerRecord Set Shared Size Some Stored String Test TestApp Unit Uuid Values Vec WindowInsets Workspace').split(' '),
);

const at = (path) => join(ROOT, path);
const read = (path) => (existsSync(at(path)) ? readFileSync(at(path), 'utf8') : '');

function readArguments([command, ...rest]) {
  const values = { '--fields': null, '--ui': null, '--only': null, '--one': null };
  const switches = { '--files': false, '--dry-run': false, '--write-only': false };
  const names = [];
  while (rest.length) {
    const word = rest.shift();
    if (word in values && values[word] === null && rest.length) values[word] = rest.shift();
    else if (word in switches) switches[word] = true;
    else if (word.startsWith('-')) throw new Stop(USAGE, 2);
    else names.push(word);
  }
  if (command !== 'new' || names.length !== 1) throw new Stop(USAGE, 2);
  if (values['--fields'] === null) throw new Stop(`Say what it holds with --fields, such as --fields "title:text, paid:bool"`);
  const ui = values['--ui'] ?? 'none';
  if (!['none', 'compose', 'web', 'all'].includes(ui)) throw new Stop('--ui is one of: compose, web, all.');
  if (values['--only'] && values['--only'] !== 'backend') throw new Stop('--only takes backend, and nothing else.');
  if (values['--only'] && ui !== 'none') throw new Stop("--only backend can't be combined with --ui.");
  return {
    name: names[0],
    fields: values['--fields'],
    one: values['--one'],
    device: !values['--only'],
    compose: ui === 'compose' || ui === 'all',
    web: ui === 'web' || ui === 'all',
    files: switches['--files'],
    dry: switches['--dry-run'],
    finish: !switches['--write-only'],
  };
}

function describe({ name, one, fields: written, files, compose, web }) {
  if (!isName(name)) throw new Stop('Use a lowercase name, with _ between words. For example: scripts/feature new order_items');
  if (RESERVED.has(name) || SQL.has(name)) throw new Stop(`"${name}" is a reserved word in SQL, Rust or Kotlin. Choose another name.`);
  if (one !== null && !isName(one)) throw new Stop('--one takes a lowercase word, with _ between words.');

  const migrations = readdirSync(at('backend/migrations')).sort().map((file) => read(`backend/migrations/${file}`)).join('\n');
  const service = pascal(name);
  const kebab = name.replaceAll('_', '-');
  const camel = service[0].toLowerCase() + service.slice(1);
  const dependency = new RegExp(`^foundation-${kebab} =`, 'm');
  if (existsSync(at(`proto/${name}.proto`)) || neededColumns(migrations, name) || dependency.test(read('backend/Cargo.toml'))) {
    throw new Stop(`There is something called ${name} already. Nothing was changed.`);
  }
  const clash = (path, pattern) => {
    if (pattern.test(read(path))) throw new Stop(`${path.split('/').at(-1)} uses the name ${name} for something else. Choose another name.`);
  };
  clash('apps/shared/driver/src/commonMain/kotlin/app/foundation/driver/Driver.kt', new RegExp(`\\b(val|fun) ${camel}\\b`));
  if (compose) {
    const places = readdirSync(at('apps/shared/feature'), { recursive: true }).filter((file) => file.endsWith('Places.kt'));
    for (const file of places) clash(`apps/shared/feature/${file}`, new RegExp(`\\b(object|class) ${service}Place\\b`));
  }
  if (web) clash('web/src/lib/i18n/en.ts', new RegExp(`^\\t${camel}: \\{`, 'm'));

  let item = one ? pascal(one) : singular(service);
  if (item === service || TAKEN.has(item)) item += 'Item';
  const words = name[0].toUpperCase() + name.slice(1).replaceAll('_', ' ');
  const fields = readFields(written, item);
  const refs = fields.filter((field) => field.type === 'ref');
  for (const field of refs) {
    if (field.target === name && !field.optional) {
      throw new Stop(`The first of them would have nothing to refer to. Make it optional: ${field.name.replace(/_id$/, '')}:ref(${name})?`);
    }
  }
  // One that is left empty in the tests still has to exist.
  const rows = rowsFor(migrations, name, refs.map((field) => field.target));
  return { name, kebab, camel, service, item, words, fields, files, rows };
}

/** The time now, or right after the newest migration if that is later. */
function migrationTime() {
  const now = Number(new Date().toISOString().replace(/\D/g, '').slice(0, 14));
  const newest = Math.max(0, ...readdirSync(at('backend/migrations')).map((file) => Number(file.slice(0, 14)) || 0));
  return Math.max(now, newest + 1);
}

function plan(feature, { device, compose, web }) {
  const { name } = feature;
  const files = {
    [`proto/${name}.proto`]: protoFile(feature, device ? ['kotlin', 'typescript'] : []),
    [`backend/migrations/${migrationTime()}_${name}.sql`]: backend.migration(feature),
    [`backend/features/${name}/Cargo.toml`]: backend.cargo(feature),
    [`backend/features/${name}/src/lib.rs`]: backend.lib(feature),
    [`backend/features/${name}/src/repo.rs`]: backend.repo(feature),
    [`backend/features/${name}/src/service.rs`]: backend.service(feature),
    [`backend/features/${name}/tests/${name}.rs`]: backend.tests(feature),
  };
  const folders = [`backend/features/${name}`];
  const lines = backendLines(feature);
  if (device) {
    Object.assign(files, {
      [`sdk/features/${name}/Cargo.toml`]: sdk.cargo(feature),
      [`sdk/features/${name}/src/lib.rs`]: sdk.lib(feature),
      [`sdk/crates/sdk/tests/${name}.rs`]: sdk.tests(feature),
    });
    folders.push(`sdk/features/${name}`);
    lines.push(...sdkLines(feature));
  }
  if (compose) {
    Object.assign(files, composeFiles(feature));
    folders.push(`apps/shared/feature/${name}`);
    lines.push(...composeLines(feature));
  }
  if (web) {
    Object.assign(files, webFiles(feature));
    folders.push(`web/src/routes/(app)/${feature.kebab}`);
    lines.push(...webLines(feature));
  }
  const inTheWay = [...folders, ...Object.keys(files)].find((path) => existsSync(at(path)));
  if (inTheWay) throw new Stop(`${inTheWay} already exists. Nothing was changed.`);
  return { files, lines };
}

function write(path, text) {
  mkdirSync(dirname(at(path)), { recursive: true });
  writeFileSync(at(path), text);
}

/** Whether it worked. */
const works = (tool, args, cwd) => spawnSync(tool, args, { cwd: at(cwd), stdio: ['ignore', 'ignore', 'inherit'] }).status === 0;

/** Code from the messages. It comes first, so that a missing tool leaves nothing half done. */
function generate(name) {
  if (works('scripts/proto', ['gen', name], '.')) return;
  rmSync(at(`proto/${name}.proto`));
  throw new Stop(`Couldn't generate code from proto/${name}.proto, so nothing was changed. The reason is above.`);
}

function finish({ device }) {
  // Not `fmt --all`, which also rewrites the code generated from the messages.
  // The SDK is tested against the server, so its lock file lists the server's parts as well.
  const steps = [
    ['cargo', ['fmt'], 'backend'],
    ['cargo', ['update', '--workspace', '--quiet'], 'backend'],
    ['cargo', ['update', '--workspace', '--quiet'], 'sdk'],
    ...(device ? [['cargo', ['fmt'], 'sdk']] : []),
  ];
  const left = steps.filter(([tool, args, cwd]) => !works(tool, args, cwd));
  for (const [tool, args, cwd] of left) console.log(`\nThis didn't work. Try it yourself: cd ${cwd} && ${tool} ${args.join(' ')}`);
}

function main() {
  const asked = readArguments(process.argv.slice(2));
  const feature = describe(asked);
  const { files, lines } = plan(feature, asked);
  const listed = [...new Set(lines.map(({ path }) => path))];
  if (asked.dry) {
    console.log(`Would create:\n${Object.keys(files).map((path) => `  ${path}\n`).join('')}\nWould add to:\n  ${listed.join('\n  ')}`);
    return;
  }

  const [[schema, messages], ...others] = Object.entries(files);
  write(schema, messages);
  if (asked.finish) generate(feature.name);
  for (const [path, text] of others) write(path, text);
  const byHand = lines.filter(({ path, change }) => {
    const text = existsSync(at(path)) ? change(read(path)) : null;
    if (text !== null) write(path, text);
    return text === null;
  });
  if (asked.finish) finish(asked);

  console.log(`Created:\n${Object.keys(files).map((path) => `  ${path}\n`).join('')}`);
  if (byHand.length) {
    console.log("These lists look different from what was expected, so add the lines yourself:");
    for (const { path, line } of byHand) console.log(`\n  ${path}\n    ${line.replaceAll('\n', '\n    ')}`);
    console.log('');
  }
  if (asked.compose || asked.web) console.log(`The Indonesian texts say "${feature.words}" for now. Translate it where the other texts are.\n`);
  console.log(`Next: cd backend && cargo test -p foundation-${feature.kebab}`);
}

try {
  main();
} catch (error) {
  if (!(error instanceof Stop)) throw error;
  console.error(error.message);
  process.exitCode = error.code;
}
