import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { run, tempRepo } from './helpers.mjs';

const SCRIPT = 'scripts/check-no-ai-attribution.sh';

function strip(message) {
  const dir = mkdtempSync(join(tmpdir(), 'attribution-'));
  const file = join(dir, 'message');
  writeFileSync(file, message);
  const { code, stderr } = run(SCRIPT, ['--strip', file]);
  assert.equal(code, 0, stderr);
  const stripped = readFileSync(file, 'utf8');
  rmSync(dir, { recursive: true });
  return stripped;
}

const check = (text) => run(SCRIPT, ['--check', '-'], { input: text });

test('an AI trailer is removed along with the blank line before it', () => {
  assert.equal(strip('feat: x\n\nCo-Authored-By: Claude <a@b.c>\n'), 'feat: x\n');
});

test('a commit about an AI product is kept', () => {
  assert.equal(strip('feat(models): add Claude provider\n'), 'feat(models): add Claude provider\n');
});

test('a human co-author is kept', () => {
  const message = 'fix: y\n\nCo-Authored-By: Ana <ana@example.com>\n';
  assert.equal(strip(message), message);
});

test('check fails on attribution and passes without it', () => {
  assert.equal(check('Generated with Claude Code').code, 1);
  assert.equal(check('docs: explain retries').code, 0);
});

test('attribution is found at the start of a very long description', () => {
  assert.equal(check(`Generated with Claude Code\n${'a long line\n'.repeat(50_000)}`).code, 1);
});

test('an unknown mode prints the usage', () => {
  assert.equal(run(SCRIPT, ['--other']).code, 2);
});

test('the commit hook cleans the message git records', () => {
  const repo = tempRepo();
  try {
    repo.git('config', 'core.hooksPath', '.githooks');
    repo.git('commit', '-q', '--allow-empty', '-m', 'feat: x', '-m', 'Co-Authored-By: Claude <a@b.c>');
    assert.equal(repo.git('log', '-1', '--format=%B'), 'feat: x');
  } finally {
    repo.cleanup();
  }
});
