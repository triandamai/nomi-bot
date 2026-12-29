import assert from 'node:assert/strict';
import { cpSync, existsSync, lstatSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { ROOT, run } from './helpers.mjs';

let copy;
const files = run('git', ['ls-files', '-co', '--exclude-standard']).stdout.split('\n').filter((path) => path && existsSync(join(ROOT, path)));
const read = (path, from = copy) => readFileSync(join(from, path), 'utf8');
const rename = (...args) => run('node', ['scripts/rename.mjs', ...args], { cwd: copy });
const property = (key, from = copy) => read('apps/gradle.properties', from).match(new RegExp(`^app\\.${key}=(.*)$`, 'm'))[1];
const old = { id: property('id', ROOT), name: property('name', ROOT) };

before(() => {
  copy = mkdtempSync(join(tmpdir(), 'rename-'));
  for (const path of files) cpSync(join(ROOT, path), join(copy, path), { recursive: true, verbatimSymlinks: true });
});
after(() => rmSync(copy, { recursive: true, force: true }));

test('names and ids that a store would refuse change nothing', () => {
  const before = read('apps/gradle.properties');
  for (const args of [[], ['Shop'], ['Shop/Notes', 'com.acme.shop'], [' Shop', 'com.acme.shop'], ['Shop', 'shop'], ['Shop', 'com.acme.Shop'], ['Shop', 'com.acme.my-shop'], ['Shop', 'com.1acme.shop']]) {
    assert.equal(rename(...args).code, 1, args.join(' '));
  }
  assert.equal(read('apps/gradle.properties'), before);
});

test('one command changes the name and id wherever people, stores and servers see them, more than once', () => {
  for (const [name, id, slug] of [['Shop Notes', 'com.acme.shop', 'shop-notes'], ['Kiosk 24', 'id.toko.kiosk', 'kiosk-24']]) {
    const { code, stderr } = rename(name, id);
    assert.equal(code, 0, stderr);
    assert.equal(property('name'), name);
    assert.equal(property('id'), id);
    assert.match(read('web/src/lib/app.ts'), new RegExp(`APP_NAME = '${name}'`));
    assert.match(read('web/src/lib/app.ts'), new RegExp(`APP_SCHEME = '${id}'`));
    assert.match(read('web/cloudflare.config.ts'), new RegExp(`'${slug}-web-staging' : '${slug}-web'`));
    assert.match(read('infra/compose.yml'), new RegExp(`^name: ${slug}$`, 'm'));
    assert.match(read('backend/.env.example'), new RegExp(`^MAIL_FROM="${name} <`, 'm'));
    assert.match(read('README.md'), new RegExp(`^# ${name}\n`));
    for (const path of ['apps/iosApp/project.yml', 'apps/iosApp/iosApp.xcodeproj/project.pbxproj'])
      assert.match(read(path), new RegExp(`PRODUCT_BUNDLE_IDENTIFIER(:| =) ${id.replaceAll('.', '\\.')};?$`, 'm'));
  }
});

test('nothing with the old id or name is left behind, apart from the names inside the code', () => {
  const id = old.id.replaceAll('.', '\\.');
  // Code is `app.foundation.driver` and `app.foundation.android`; the id stands on its own.
  const left = new RegExp(`(?<![\\w.])${id}(?![\\w.]|;?\\s*$)|["'=> ]${id}["';]|=${id}$|["'=>]${old.name}["'< ]|=${old.name}$`, 'm');
  const found = files
    .filter((path) => !path.startsWith('docs/') && !path.startsWith('plugins/') && !path.startsWith('tests/') && !path.startsWith('desktop/') && !path.startsWith('runtime/') && path !== 'scripts/rename.mjs' && !lstatSync(join(copy, path)).isSymbolicLink())
    .filter((path) => /\.(ts|svelte|kts|kt|xml|yml|toml|properties|swift|sh|json|html|plist|pbxproj|example|mjs|rs)$/.test(path))
    .flatMap((path) =>
      read(path)
        .split('\n')
        .flatMap((line, i) => (left.test(line) && !/^\s*(package|import) /.test(line) ? [`${path}:${i + 1}: ${line.trim()}`] : [])),
    );
  assert.deepEqual(found, []);
});
