import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { ROOT, tempRepo } from './helpers.mjs';

const read = (path) => readFileSync(join(ROOT, path), 'utf8');
const HOOK = '.claude/hooks/session-start.sh';

function inRepo(work) {
  const repo = tempRepo();
  try {
    work(repo, () => repo.run(HOOK, [], { env: { CLAUDE_PROJECT_DIR: repo.dir } }));
  } finally {
    repo.cleanup();
  }
}

test('CLAUDE.md only points at AGENTS.md', () => {
  assert.equal(read('CLAUDE.md').trim(), '@AGENTS.md');
});

test('AGENTS.md links every rule and stays short', () => {
  const guide = read('AGENTS.md');
  for (const rule of readdirSync(join(ROOT, 'plugins/foundation/rules'))) {
    assert.ok(guide.includes(`(plugins/foundation/rules/${rule})`), `${rule} isn't linked`);
  }
  assert.ok(guide.split('\n').length < 120);
});

test('links in the guides resolve', () => {
  for (const path of ['AGENTS.md', 'DESIGN.md', 'README.md']) {
    for (const [, target] of read(path).matchAll(/\]\((?!https?:|#)([^)#]+)[^)]*\)/g)) {
      assert.ok(existsSync(join(ROOT, target)), `${path} links to ${target}`);
    }
  }
});

test('Claude Code adds no attribution and runs the session hook', () => {
  const settings = JSON.parse(read('.claude/settings.json'));
  assert.equal(settings.attribution.commit, '');
  assert.equal(settings.attribution.pr, '');
  assert.equal(settings.includeCoAuthoredBy, false);
  assert.match(settings.hooks.SessionStart[0].hooks[0].command, /session-start\.sh/);
});

test('a session turns the git hooks on and names the staging branch', () => {
  inRepo((repo, start) => {
    repo.git('push', '-q', 'origin', 'HEAD:refs/heads/staging/0.1.10');
    repo.git('fetch', '-q');
    const { code, stdout } = start();
    assert.equal(code, 0);
    assert.equal(repo.git('config', 'core.hooksPath'), '.githooks');
    assert.match(stdout, /staging\/0\.1\.10/);
  });
});

test('a session without a staging branch says how to create one', () => {
  inRepo((_, start) => {
    const { code, stdout } = start();
    assert.equal(code, 0);
    assert.match(stdout, /scripts\/cut-staging\.sh/);
  });
});
