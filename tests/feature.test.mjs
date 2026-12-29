import assert from 'node:assert/strict';
import { cpSync, existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { ROOT, run } from './helpers.mjs';

/** What the generator reads or adds a line to. */
const KEPT = [
  'proto', 'backend/Cargo.toml', 'backend/migrations', 'backend/crates/server/Cargo.toml', 'backend/crates/server/src/lib.rs',
  'sdk/Cargo.toml', 'sdk/crates/sdk/Cargo.toml', 'sdk/crates/sdk/src/lib.rs',
  'apps/settings.gradle.kts', 'apps/shared/app/build.gradle.kts', 'apps/shared/app/src/commonMain', 'apps/shared/feature',
  'apps/shared/driver/src/commonMain/kotlin/app/foundation/driver/Driver.kt',
  'web/src/lib/api/services.ts', 'web/src/lib/i18n', 'web/src/routes/(app)',
];
const EVERY =
  'title:text, total:money, count:int, paid:bool, due:date, starts_at:datetime, status:enum(new|in_progress), source:ref(projects), ' +
  'note:text?, tip:money?, seats:int?, sent:bool?, until:date?, ended_at:datetime?, kind:enum(a|b)?, other:ref(projects)?, parent:ref(samples)?';

function box() {
  const dir = mkdtempSync(join(tmpdir(), 'feature-'));
  const skip = /node_modules|codegen|\/gen(\/|$)|\/build(\/|$)|target|sdk\/Cargo\.lock/;
  for (const path of KEPT) {
    cpSync(join(ROOT, path), join(dir, path), { recursive: true, filter: (from) => !skip.test(from.slice(ROOT.length)) });
  }
  const files = () => readdirSync(dir, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile()).map((entry) => join(entry.parentPath, entry.name).slice(dir.length + 1)).sort();
  return {
    dir,
    files,
    read: (path) => readFileSync(join(dir, path), 'utf8'),
    write: (path, text) => writeFileSync(join(dir, path), text),
    feature: (...args) => run(join(ROOT, 'scripts/feature'), args, { env: { FEATURE_ROOT: dir } }),
    all: () => files().map((path) => [path, readFileSync(join(dir, path), 'utf8')]),
    clean: () => rmSync(dir, { recursive: true, force: true }),
  };
}

function inBox(name, work) {
  test(name, () => {
    const it = box();
    try {
      work(it);
    } finally {
      it.clean();
    }
  });
}

const added = (before, after) => after.split('\n').filter((line) => !before.split('\n').includes(line)).map((line) => line.trim());

inBox('it writes every layer but no screens, and one line in each list', (it) => {
  const before = Object.fromEntries(it.all());
  const { code, stdout, stderr } = it.feature('new', 'orders', '--fields', 'title:text, total:money, paid:bool, note:text?', '--write-only');
  assert.equal(code, 0, stderr);
  const created = it.files().filter((path) => !(path in before));
  const migration = created.find((path) => path.startsWith('backend/migrations/'));
  assert.deepEqual(created, [
    'backend/features/orders/Cargo.toml',
    'backend/features/orders/src/lib.rs',
    'backend/features/orders/src/repo.rs',
    'backend/features/orders/src/service.rs',
    'backend/features/orders/tests/orders.rs',
    migration,
    'proto/orders.proto',
    'sdk/crates/sdk/tests/orders.rs',
    'sdk/features/orders/Cargo.toml',
    'sdk/features/orders/src/lib.rs',
  ].sort());
  const changes = Object.entries(before)
    .filter(([path]) => path !== 'sdk/crates/sdk/src/lib.rs')
    .flatMap(([path, text]) => added(text, it.read(path)).map((line) => `${path}: ${line}`));
  assert.deepEqual(changes.sort(), [
    'apps/shared/driver/src/commonMain/kotlin/app/foundation/driver/Driver.kt: import app.foundation.proto.orders.OrdersClient',
    'apps/shared/driver/src/commonMain/kotlin/app/foundation/driver/Driver.kt: val orders = OrdersClient(calls)',
    'backend/Cargo.toml: foundation-orders = { path = "features/orders" }',
    'backend/crates/server/Cargo.toml: foundation-orders.workspace = true',
    'backend/crates/server/src/lib.rs: Box::new(foundation_orders::Orders::new(db.clone())),',
    'sdk/Cargo.toml: foundation-client-orders = { path = "features/orders" }',
    'sdk/crates/sdk/Cargo.toml: foundation-client-orders.workspace = true',
  ]);
  assert.ok(it.read('sdk/crates/sdk/src/lib.rs').includes('Box::new(foundation_client_orders::Orders)'));
  assert.match(stdout, /proto\/orders\.proto/);
});

inBox('its migration runs after every other one', (it) => {
  it.write('backend/migrations/29991231235959_last.sql', '');
  it.feature('new', 'orders', '--fields', 'title:text', '--write-only');
  const migrations = readdirSync(join(it.dir, 'backend/migrations')).sort();
  assert.match(migrations.at(-1), /^\d{14}_orders\.sql$/);
  assert.equal(new Set(migrations.map((name) => name.slice(0, 14))).size, migrations.length);
});

inBox('what it writes is ordinary code, without a mark of where it came from', (it) => {
  const before = it.files();
  it.feature('new', 'samples', '--fields', EVERY, '--ui', 'all', '--write-only');
  for (const path of it.files().filter((path) => !before.includes(path))) {
    const text = it.read(path);
    assert.doesNotMatch(text, /generated|do not edit|template|scripts\/feature|undefined|\[object|NaN/i, path);
    assert.ok(text.endsWith('\n') && !text.endsWith('\n\n'), `${path} ends oddly`);
  }
});

inBox('--dry-run lists the files and changes nothing', (it) => {
  const before = it.all();
  const { code, stdout } = it.feature('new', 'orders', '--fields', 'title:text', '--ui', 'all', '--dry-run');
  assert.equal(code, 0);
  assert.deepEqual(it.all(), before);
  for (const path of ['proto/orders.proto', 'backend/features/orders/src/service.rs', 'web/src/routes/(app)/orders/+page.svelte', 'sdk/Cargo.toml']) {
    assert.ok(stdout.includes(path), path);
  }
});

inBox('--only backend leaves the devices alone', (it) => {
  const before = it.files();
  it.feature('new', 'orders', '--fields', 'title:text', '--only', 'backend', '--write-only');
  const created = it.files().filter((path) => !before.includes(path));
  assert.ok(created.length > 5 && created.every((path) => /^(backend|proto)\//.test(path)), created.join());
  assert.match(it.read('proto/orders.proto'), /^\/\/ generate: rust\n/);
});

inBox('--ui adds a screen, its place in the menu and its words', (it) => {
  const { code, stderr } = it.feature('new', 'order_items', '--fields', 'title:text', '--ui', 'all', '--write-only');
  assert.equal(code, 0, stderr);
  const app = 'apps/shared/app/src/commonMain/kotlin/app/foundation/app';
  assert.match(it.read(`${app}/App.kt`), /Tab\(OrderItemsPlace, .*\n.*Tab\(SettingsPlace/);
  assert.match(it.read(`${app}/App.kt`), /orderItemsEntries\(\)\n.*settingsEntries/);
  assert.match(it.read(`${app}/Places.kt`), /^import .*\.orderItemsPlaces\n[^]*\n {8}orderItemsPlaces\(\)\n/m);
  assert.match(it.read(`${app}/Modules.kt`), /^import .*\.orderItemsModule\n[^]*\n {4}orderItemsModule\(\),\n/m);
  const feature = 'apps/shared/feature/order_items/src/commonMain/kotlin/app/foundation/feature/order_items';
  assert.ok(it.read(`${feature}/OrderItemsModule.kt`).includes('viewModelOf(::OrderItemsViewModel)'));
  assert.ok(it.read(`${feature}/OrderItemsPlaces.kt`).includes('data object OrderItemsPlace : NavKey'));
  assert.doesNotMatch(it.read(`${feature}/OrderItemsScreen.kt`), /app\.foundation\.(driver|proto)/);
  assert.ok(it.read('apps/settings.gradle.kts').includes('":shared:feature:order_items",'));
  assert.ok(it.read('apps/shared/app/build.gradle.kts').includes('implementation(projects.shared.feature.orderItems)'));
  assert.ok(it.read('web/src/lib/api/services.ts').includes('orderItems: writes(OrderItems),'));
  assert.ok(it.read('web/src/routes/(app)/+layout.svelte').includes("href: '/order-items'"));
  for (const language of ['en', 'id']) assert.match(it.read(`web/src/lib/i18n/${language}.ts`), /\torderItems: \{/);
  assert.ok(existsSync(join(it.dir, 'web/src/routes/(app)/order-items/+page.svelte')));
});

inBox('--ui web leaves the apps without a screen, and the other way round', (it) => {
  it.feature('new', 'orders', '--fields', 'title:text', '--ui', 'web', '--write-only');
  assert.ok(!existsSync(join(it.dir, 'apps/shared/feature/orders')));
  it.feature('new', 'bills', '--fields', 'title:text', '--ui', 'compose', '--write-only');
  assert.ok(!existsSync(join(it.dir, 'web/src/routes/(app)/bills')));
});

inBox('it never overwrites: any file in the way stops it before it starts', (it) => {
  cpSync(join(ROOT, 'sdk/features/projects/Cargo.toml'), join(it.dir, 'sdk/features/orders/src/lib.rs'), { recursive: true });
  const before = it.all();
  const { code, stderr } = it.feature('new', 'orders', '--fields', 'title:text', '--write-only');
  assert.equal(code, 1);
  assert.match(stderr, /sdk\/features\/orders already exists/);
  assert.deepEqual(it.all(), before);
});

inBox('a list it no longer recognises is left alone, and the line is printed', (it) => {
  it.write('backend/crates/server/src/lib.rs', 'fn main() {}\n');
  const { code, stdout } = it.feature('new', 'orders', '--fields', 'title:text', '--write-only');
  assert.equal(code, 0);
  assert.equal(it.read('backend/crates/server/src/lib.rs'), 'fn main() {}\n');
  assert.match(stdout, /backend\/crates\/server\/src\/lib\.rs\n\s+Box::new\(foundation_orders::Orders::new\(db\.clone\(\)\)\),/);
});

inBox('a second feature can refer to the first', (it) => {
  assert.equal(it.feature('new', 'customers', '--fields', 'name:text', '--write-only').code, 0);
  const { code, stderr } = it.feature('new', 'orders', '--fields', 'customer:ref(customers)', '--write-only');
  assert.equal(code, 0, stderr);
  assert.match(it.read('proto/orders.proto'), /string customer_id = /);
  const sql = readdirSync(join(it.dir, 'backend/migrations')).sort().at(-1);
  assert.match(it.read(`backend/migrations/${sql}`), /customer_id uuid NOT NULL REFERENCES customers/);
});

inBox('--files lets its records have files, and a file as a field says so', (it) => {
  const { code, stderr } = it.feature('new', 'orders', '--fields', 'title:text', '--files', '--write-only');
  assert.equal(code, 0, stderr);
  assert.match(it.read('backend/crates/server/src/lib.rs'), /const WITH_FILES: &\[&str\] = &\["messages", "projects", "deliverables", "orders"\];/);
  const again = it.feature('new', 'bills', '--fields', 'photo:file?', '--write-only');
  assert.notEqual(again.code, 0);
  assert.match(again.stderr, /--files/);
});

test('names that would not work are refused with a reason', () => {
  const it = box();
  try {
    const before = it.all();
    const cases = [
      [['orders'], /--fields/],
      [['Orders', '--fields', 'a:text'], /lowercase/],
      [['type', '--fields', 'a:text'], /reserved/],
      [['user', '--fields', 'a:text'], /reserved/],
      [['projects', '--fields', 'a:text'], /already/],
      [['devices', '--fields', 'a:text'], /already/],
      [['auth', '--fields', 'a:text'], /already/],
      [['status', '--fields', 'a:text'], /Driver\.kt/],
      [['members', '--fields', 'a:text', '--ui', 'compose'], /SettingsPlaces\.kt/],
      [['home', '--fields', 'a:text', '--ui', 'web'], /en\.ts/],
      [['orders', '--fields', 'title'], /title:text/],
      [['orders', '--fields', 'title:string'], /text, int, money/],
      [['orders', '--fields', 'a:text, a:int'], /twice/],
      [['orders', '--fields', 'a:ref(projects), a_id:text'], /twice/],
      [['orders', '--fields', 'at:datetime, at_ms:int'], /twice/],
      [['orders', '--fields', 'version:int'], /version/],
      [['orders', '--fields', 'type:text'], /reserved/],
      [['orders', '--fields', 'limit:int'], /reserved/],
      [['orders', '--fields', 'a:enum()'], /enum/],
      [['orders', '--fields', 'a:enum(x|x)'], /twice/],
      [['orders', '--fields', 'a:enum(X)'], /lowercase/],
      [['orders', '--fields', 'a:ref(nothing)'], /nothing/],
      [['orders', '--fields', 'a:ref(users)'], /workspace/],
      [['orders', '--fields', 'a:ref(orders)'], /a:ref\(orders\)\?/],
      [['orders', '--fields', 'a:text', '--ui', 'ios'], /compose, web/],
      [['orders', '--fields', 'a:text', '--only', 'web'], /backend/],
      [['orders', '--fields', 'a:text', '--only', 'backend', '--ui', 'web'], /--only backend/],
      [['orders', '--fields', 'a:text', '--what'], /usage/],
      [['orders', 'bills', '--fields', 'a:text'], /usage/],
    ];
    for (const [args, reason] of cases) {
      const { code, stderr } = it.feature('new', ...args, '--write-only');
      assert.notEqual(code, 0, args.join(' '));
      assert.match(stderr, reason, args.join(' '));
      assert.doesNotMatch(stderr, /\bat \S+ \(/, 'no stack trace');
    }
    assert.deepEqual(it.all(), before);
  } finally {
    it.clean();
  }
});

inBox('a word for one of them is worked out, or given with --one', (it) => {
  const item = (...args) => {
    const { code, stderr } = it.feature('new', ...args, '--only', 'backend', '--write-only');
    assert.equal(code, 0, stderr);
    return it.read(`proto/${args[0]}.proto`).match(/^message (\w+)/m)[1];
  };
  assert.equal(item('categories', '--fields', 'a:text'), 'Category');
  assert.equal(item('addresses', '--fields', 'a:text'), 'Address');
  assert.equal(item('staff', '--fields', 'a:text'), 'StaffItem');
  // The code around it uses these names for something else.
  assert.equal(item('pages', '--fields', 'a:text'), 'PageItem');
  assert.equal(item('movies', '--one', 'movie', '--fields', 'a:text'), 'Movie');
});
