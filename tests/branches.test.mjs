import assert from 'node:assert/strict';
import { rmSync } from 'node:fs';
import { afterEach, beforeEach, test } from 'node:test';
import { tempRepo } from './helpers.mjs';

let repo;
beforeEach(() => {
  repo = tempRepo();
});
afterEach(() => repo.cleanup());

const prBase = (...args) => repo.run('scripts/pr-base.sh', args);
const cut = (...args) => repo.run('scripts/cut-staging.sh', args);
const onOrigin = (name) => repo.git('ls-remote', '--heads', 'origin', `refs/heads/${name}`) !== '';
const branches = (...names) => {
  for (const name of names) repo.git('push', '-q', 'origin', `HEAD:refs/heads/${name}`);
};

test('the newest staging branch is chosen by version, not by alphabet', () => {
  branches('staging/0.1.9', 'staging/0.1.10', 'staging/old');
  assert.equal(prBase().stdout.trim(), 'staging/0.1.10');
});

test('offline mode answers from the last fetch', () => {
  branches('staging/0.1.9', 'staging/0.1.10');
  repo.git('fetch', '-q');
  rmSync(repo.origin, { recursive: true });
  assert.equal(prBase('--offline').stdout.trim(), 'staging/0.1.10');
});

test('with no staging branch, the message says how to make one', () => {
  const { code, stderr } = prBase();
  assert.equal(code, 1);
  assert.match(stderr, /scripts\/cut-staging\.sh/);
});

test('a dry run prints the next patch version and creates nothing', () => {
  branches('staging/0.1.9', 'staging/0.1.10');
  assert.equal(cut('--dry-run').stdout.trim(), 'staging/0.1.11');
  assert.equal(onOrigin('staging/0.1.11'), false);
});

test('the first staging branch is 0.1.0, cut from main', () => {
  assert.equal(cut().code, 0);
  assert.equal(
    repo.git('ls-remote', 'origin', 'refs/heads/staging/0.1.0').split('\t')[0],
    repo.git('rev-parse', 'origin/main'),
  );
});

test('a new staging branch starts from the newest one, with the push guard on', () => {
  branches('staging/0.1.9');
  repo.git('commit', '-q', '--allow-empty', '-m', 'feat: newer');
  branches('staging/0.1.10');
  repo.git('reset', '-q', '--hard', 'HEAD~1');
  repo.git('config', 'core.hooksPath', '.githooks');
  const result = cut('0.2.0');
  assert.equal(result.code, 0, result.stderr);
  const sha = (name) => repo.git('ls-remote', 'origin', `refs/heads/${name}`).split('\t')[0];
  assert.equal(sha('staging/0.2.0'), sha('staging/0.1.10'));
});

test('an existing version and a malformed one are refused', () => {
  branches('staging/0.1.10');
  assert.equal(cut('0.1.10').code, 1);
  assert.equal(cut('v1').code, 2);
  assert.equal(cut('0.2.0', 'extra').code, 2);
});

test('an unreachable origin is an error, not a first release', () => {
  rmSync(repo.origin, { recursive: true });
  const { code, stdout } = cut('--dry-run');
  assert.notEqual(code, 0);
  assert.equal(stdout, '');
});

test('the push guard only lets staging and release branches be created', () => {
  branches('staging/0.1.9', 'staging/0.1.10', 'release/0.1.10');
  repo.git('config', 'core.hooksPath', '.githooks');
  repo.git('commit', '-q', '--allow-empty', '-m', 'feat: x');
  const push = (spec) => repo.tryGit('push', 'origin', spec);
  assert.match(push('HEAD:refs/heads/staging/0.1.10').stderr, /blocked/);
  assert.match(push('HEAD:refs/heads/release/0.1.10').stderr, /blocked/);
  assert.match(push(':refs/heads/staging/0.1.9').stderr, /blocked/);
  assert.equal(onOrigin('staging/0.1.9'), true);
  assert.equal(push('HEAD:refs/heads/staging/0.3.0').code, 0);
  assert.equal(push('HEAD:refs/heads/feat/x').code, 0);
});
