import assert from 'node:assert/strict';
import { after, before, test } from 'node:test';
import { tempRepo } from './helpers.mjs';

const SCRIPT = 'scripts/check-pr-policy.sh';
let repo;
before(() => {
  repo = tempRepo();
  for (const name of ['staging/0.1.9', 'staging/0.1.10']) repo.git('push', '-q', 'origin', `HEAD:refs/heads/${name}`);
});
after(() => repo.cleanup());

const base = (env) => repo.run(SCRIPT, ['base'], { env: { LABELS: '', ...env } });
const boundary = (input, env = {}) =>
  repo.run(SCRIPT, ['boundary'], { input, env: { HEAD_REF: 'feat/x', LABELS: '', ...env } });

test('a branch may only target the newest staging branch', () => {
  assert.equal(base({ BASE_REF: 'staging/0.1.10', HEAD_REF: 'feat/x' }).code, 0);
  assert.equal(base({ BASE_REF: 'staging/0.1.9', HEAD_REF: 'feat/x' }).code, 1);
  const main = base({ BASE_REF: 'main', HEAD_REF: 'feat/x' });
  assert.equal(main.code, 1);
  assert.match(main.stdout, /^::error::.*staging\/0\.1\.10/m);
});

test('release and staging branches may be promoted, look-alikes may not', () => {
  assert.equal(base({ BASE_REF: 'main', HEAD_REF: 'release/0.1.10' }).code, 0);
  assert.equal(base({ BASE_REF: 'main', HEAD_REF: 'staging/0.1.10' }).code, 0);
  assert.equal(base({ BASE_REF: 'main', HEAD_REF: 'staging/my-idea' }).code, 1);
});

test('an exact override label allows another target', () => {
  assert.equal(base({ BASE_REF: 'main', HEAD_REF: 'feat/x', LABELS: 'docs,main-target' }).code, 0);
  assert.equal(base({ BASE_REF: 'main', HEAD_REF: 'feat/x', LABELS: 'not-main-target' }).code, 1);
});

test('client work and backend work go in separate pull requests', () => {
  assert.equal(boundary('web/a.ts\n').code, 0);
  assert.equal(boundary('backend/a.rs\nsdk/b.rs\n').code, 0);
  for (const client of ['web/a.ts', 'apps/a.kt']) {
    const mixed = boundary(`${client}\nbackend/b.rs\n`);
    assert.equal(mixed.code, 1);
    assert.match(mixed.stdout, /::error::/);
    assert.match(mixed.stdout, /^backend\/b\.rs$/m);
  }
});

test('the boundary matches whole folders and accepts the label', () => {
  assert.equal(boundary('webhooks/a.ts\nbackend/b.rs\n').code, 0);
  assert.equal(boundary('web/a.ts\nbackend-notes/b.md\n').code, 0);
  assert.equal(boundary('web/a.ts\nbackend/b.rs\n', { LABELS: 'backend-from-client' }).code, 0);
  assert.equal(boundary('web/a.ts\nbackend/b.rs\n', { HEAD_REF: 'release/0.1.10' }).code, 0);
  assert.equal(boundary('').code, 0);
});

test('an unknown check prints the usage', () => {
  assert.equal(repo.run(SCRIPT, ['other']).code, 2);
});
