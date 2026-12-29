#!/usr/bin/env node
// Gives a new project its own name and id:
//   node scripts/rename.mjs "Shop Notes" com.acme.shop
//
// It changes what people, stores and servers see. Names inside the code, such as Rust crates and
// Kotlin packages, stay, so that a project can still merge what this base improves later.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Stop } from './names.mjs';

const ROOT = fileURLToPath(new URL('..', import.meta.url));

function rename(name = '', id = '') {
  if (!/^[A-Za-z0-9]([A-Za-z0-9 -]{0,28}[A-Za-z0-9])?$/.test(name))
    throw new Stop('Give a name of at most 30 letters, digits, spaces and dashes, such as "Shop Notes".');
  if (!/^[a-z][a-z0-9]*(\.[a-z][a-z0-9]*)+$/.test(id))
    throw new Stop('Give an id like a web address backwards, in small letters and digits, such as com.acme.shop.');
  const slug = name.toLowerCase().replace(/[^a-z0-9]+/g, '-');

  const places = [
    ['README.md', /^# .*$/m, `# ${name}`],
    ['apps/gradle.properties', /^app\.name=.*$/m, `app.name=${name}`],
    ['apps/gradle.properties', /^app\.id=.*$/m, `app.id=${id}`],
    ['apps/iosApp/project.yml', /PRODUCT_BUNDLE_IDENTIFIER: .*$/m, `PRODUCT_BUNDLE_IDENTIFIER: ${id}`],
    ['apps/iosApp/iosApp.xcodeproj/project.pbxproj', /PRODUCT_BUNDLE_IDENTIFIER = .*;$/gm, `PRODUCT_BUNDLE_IDENTIFIER = ${id};`],
    ['backend/.env.example', /^MAIL_FROM="[^<]*</m, `MAIL_FROM="${name} <`],
    ['infra/compose.yml', /^name: .*$/m, `name: ${slug}`],
    ['web/cloudflare.config.ts', /'[a-z0-9-]+-web-staging' : '[a-z0-9-]+-web'/, `'${slug}-web-staging' : '${slug}-web'`],
    ['web/src/lib/app.ts', /APP_NAME = '.*'/, `APP_NAME = '${name}'`],
    ['web/src/lib/app.ts', /APP_SCHEME = '.*'/, `APP_SCHEME = '${id}'`],
  ];

  // Everything is worked out first, so a surprise leaves no half-renamed project.
  const changed = new Map();
  for (const [path, from, to] of places) {
    const text = changed.get(path) ?? readFileSync(join(ROOT, path), 'utf8');
    if (text.search(from) < 0) throw new Stop(`${path} has changed too much: there is no ${from} in it. Nothing was renamed.`);
    changed.set(path, text.replace(from, () => to));
  }
  for (const [path, text] of changed) writeFileSync(join(ROOT, path), text);
  console.log(`This is now ${name}, ${id}. Changed:\n${[...changed.keys()].map((path) => `  ${path}`).join('\n')}`);
  console.log(`\nLeft for you: the icons, what README.md says, and your own backend/.env if you have one.`);
}

try {
  rename(...process.argv.slice(2));
} catch (error) {
  if (!(error instanceof Stop)) throw error;
  console.error(error.message);
  process.exit(error.code);
}
