import { spawnSync } from 'node:child_process';
import { cpSync, existsSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');

const GIT_ENV = {
  GIT_CONFIG_GLOBAL: '/dev/null',
  GIT_CONFIG_NOSYSTEM: '1',
  GIT_AUTHOR_NAME: 'Test',
  GIT_AUTHOR_EMAIL: 'test@example.com',
  GIT_COMMITTER_NAME: 'Test',
  GIT_COMMITTER_EMAIL: 'test@example.com',
};

/** Without the variables git sets while a hook runs, which would point every command at this repo. */
function cleanEnv() {
  return Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith('GIT_')));
}

export function run(cmd, args = [], { cwd = ROOT, input, env = {} } = {}) {
  const result = spawnSync(cmd, args, {
    cwd,
    input,
    encoding: 'utf8',
    env: { ...cleanEnv(), ...GIT_ENV, ...env },
  });
  if (result.error) throw result.error;
  return { code: result.status, stdout: result.stdout, stderr: result.stderr };
}

/** A clone with its own bare `origin`, one commit on main, and this repo's scripts and hooks. */
export function tempRepo() {
  const base = realpathSync(mkdtempSync(join(tmpdir(), 'foundation-')));
  const origin = join(base, 'origin.git');
  const dir = join(base, 'work');
  const must = (args, cwd = dir) => {
    const result = run('git', args, { cwd });
    if (result.code !== 0) throw new Error(`git ${args.join(' ')}: ${result.stderr}`);
    return result.stdout.trim();
  };
  must(['init', '-q', '--bare', '-b', 'main', origin], base);
  must(['init', '-q', '-b', 'main', dir], base);
  must(['remote', 'add', 'origin', origin]);
  for (const folder of ['scripts', '.githooks', '.claude/hooks']) {
    const source = join(ROOT, folder);
    if (existsSync(source)) cpSync(source, join(dir, folder), { recursive: true });
  }
  writeFileSync(join(dir, 'file.txt'), 'one\n');
  must(['add', '-A']);
  must(['commit', '-q', '-m', 'chore: start']);
  must(['push', '-q', '-u', 'origin', 'main']);
  return {
    dir,
    origin,
    git: (...args) => must(args),
    tryGit: (...args) => run('git', args, { cwd: dir }),
    run: (cmd, args, options = {}) => run(cmd, args, { cwd: dir, ...options }),
    cleanup: () => rmSync(base, { recursive: true, force: true }),
  };
}
