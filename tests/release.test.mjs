import assert from 'node:assert/strict';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { ROOT, run, tempRepo } from './helpers.mjs';

let repo;
const release = (...args) => repo.run('node', ['scripts/release.mjs', ...args]);

before(() => {
  repo = tempRepo();
  for (const tag of ['v0.9.0', 'v0.10.0-staging1', 'v0.10.0-staging2', 'v0.10.0-staging10', 'v0.10.0', 'apps-v0.10.0', 'v0.10.1'])
    repo.git('tag', tag);
});
after(() => repo.cleanup());

test('a release is compared with the one before it of the same kind', () => {
  for (const [tag, before] of [
    ['v0.10.1', 'v0.10.0'],
    ['v0.10.0', 'v0.9.0'],
    ['v0.10.0-staging10', 'v0.10.0-staging2'],
    ['v0.10.0-staging1', ''],
    ['apps-v0.10.0', ''],
  ]) {
    assert.equal(release('previous', tag).stdout.trim(), before, tag);
  }
});

test('other tags are refused', () => {
  for (const tag of ['v1.2', 'v1.2.3-beta', 'v1.2.3-staging', '1.2.3', 'v01.2.3', 'v1.2.3;ls', '']) {
    const { code, stderr } = release('previous', tag);
    assert.equal(code, 1, tag);
    assert.match(stderr, /is not a release tag/);
  }
});

test('the tag of the apps sets their version and server', () => {
  mkdirSync(join(repo.dir, 'apps'), { recursive: true });
  const file = join(repo.dir, 'apps/gradle.properties');
  writeFileSync(file, readFileSync(join(ROOT, 'apps/gradle.properties')));
  assert.equal(release('apps', 'apps-v1.12.3', 'https://api.shop.example').code, 0);
  const text = readFileSync(file, 'utf8');
  assert.match(text, /^app\.versionName=1\.12\.3$/m);
  assert.match(text, /^app\.versionCode=1012003$/m);
  assert.match(text, /^app\.serverUrl\.release=https:\/\/api\.shop\.example$/m);
  assert.match(text, /^app\.name=.+$/m);

  assert.match(release('apps', 'v1.12.3', 'https://api.shop.example').stderr, /apps-vX\.Y\.Z/);
  assert.match(release('apps', 'apps-v1.12.3', 'http://api.shop.example').stderr, /https/);
  assert.match(release('apps', 'apps-v1.1000.3', 'https://api.shop.example').stderr, /999/);
});

test('each kind of tag starts exactly one workflow', () => {
  // What GitHub's filters mean, as a regular expression.
  const filter = (name) => {
    const text = readFileSync(join(ROOT, `.github/workflows/${name}.yml`), 'utf8');
    const [, pattern] = text.match(/tags: \['(.+)'\]/);
    return new RegExp(`^${pattern.replaceAll('.', '\\.')}$`);
  };
  const started = (tag) => ['staging', 'release', 'apps-release'].filter((name) => filter(name).test(tag));
  assert.deepEqual(started('v1.20.3-staging12'), ['staging']);
  assert.deepEqual(started('v1.20.3'), ['release']);
  assert.deepEqual(started('apps-v1.20.3'), ['apps-release']);
  assert.deepEqual(started('v1.20.3-beta1'), []);
});
