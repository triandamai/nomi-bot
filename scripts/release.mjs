#!/usr/bin/env node
// What the release workflows need to know about a tag.
//   release.mjs previous <tag>            the tag before it of the same kind, or nothing
//   release.mjs notes <tag>               makes its GitHub release, unless someone already did
//   release.mjs apps <tag> <server url>   writes the version and server into apps/gradle.properties
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { Stop } from './names.mjs';

const NUMBER = '(0|[1-9][0-9]*)';
const TAG = new RegExp(`^(apps-)?v${NUMBER}\\.${NUMBER}\\.${NUMBER}(?:-staging${NUMBER})?$`);

function parse(tag) {
  const [found, apps, major, minor, patch, staging] = TAG.exec(tag) ?? [];
  if (!found || (apps && staging)) return undefined;
  return { kind: apps ? 'apps' : staging ? 'staging' : 'production', numbers: [major, minor, patch, staging ?? 0].map(Number) };
}

function read(tag) {
  const release = parse(tag);
  if (!release) throw new Stop(`"${tag}" is not a release tag. Use vX.Y.Z, vX.Y.Z-stagingN or apps-vX.Y.Z.`);
  return release;
}

const compare = (a, b) => a.map((number, i) => number - b[i]).find((difference) => difference !== 0) ?? 0;

function command(name, args, options = {}) {
  const { status, stdout } = spawnSync(name, args, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], ...options });
  return { ok: status === 0, text: (stdout ?? '').trim() };
}

function previous(tag) {
  const { kind, numbers } = read(tag);
  const tags = command('git', ['tag', '--list']);
  if (!tags.ok) throw new Stop("Couldn't read the tags.");
  return tags.text
    .split('\n')
    .map((name) => ({ name, ...parse(name) }))
    .filter((other) => other.kind === kind && compare(other.numbers, numbers) < 0)
    .sort((a, b) => compare(a.numbers, b.numbers))
    .at(-1)?.name;
}

function notes(tag) {
  const { kind } = read(tag);
  if (command('gh', ['release', 'view', tag], { stdio: 'ignore' }).ok) return console.log(`${tag} already has a release.`);
  const before = previous(tag);
  const args = ['release', 'create', tag, '--verify-tag', '--title', tag, '--generate-notes', `--latest=${kind === 'production'}`];
  if (before) args.push('--notes-start-tag', before);
  if (kind === 'staging') args.push('--prerelease');
  if (!command('gh', args).ok) throw new Stop(`Couldn't make the release of ${tag}.`);
  console.log(`Made the release of ${tag}${before ? `, with what changed since ${before}` : ''}.`);
}

function apps(tag, server) {
  const { kind, numbers } = read(tag);
  if (kind !== 'apps') throw new Stop('The apps are released with apps-vX.Y.Z.');
  if (!/^https:\/\/[^\s/]+$/.test(server ?? '')) throw new Stop('The server needs an https address without a path.');
  const [major, minor, patch] = numbers;
  if (minor > 999 || patch > 999) throw new Stop('The last two numbers go up to 999, so that stores see every version as newer.');
  const values = {
    'app.versionName': `${major}.${minor}.${patch}`,
    'app.versionCode': major * 1_000_000 + minor * 1_000 + patch,
    'app.serverUrl.release': server,
  };
  const file = 'apps/gradle.properties';
  const lines = readFileSync(file, 'utf8').trimEnd().split('\n').filter((line) => !Object.keys(values).some((key) => line.startsWith(`${key}=`)));
  writeFileSync(file, `${[...lines, ...Object.entries(values).map(([key, value]) => `${key}=${value}`)].join('\n')}\n`);
}

const [task, tag = '', server] = process.argv.slice(2);
try {
  if (task === 'previous') console.log(previous(tag) ?? '');
  else if (task === 'notes') notes(tag);
  else if (task === 'apps') apps(tag, server);
  else throw new Stop('Use: release.mjs previous|notes|apps <tag>');
} catch (error) {
  if (!(error instanceof Stop)) throw error;
  console.error(error.message);
  process.exit(error.code);
}
