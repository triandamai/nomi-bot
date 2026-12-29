// Guarantees DevTools is strictly debug-only and never compiled into release builds.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

const ROOT = join(import.meta.dirname, '..');
const read = (rel) => readFileSync(join(ROOT, rel), 'utf8');

test('Rust SDK keeps the devtools feature off by default', () => {
  const engineCargo = read('sdk/crates/engine/Cargo.toml');
  const sdkCargo = read('sdk/crates/sdk/Cargo.toml');
  assert.match(engineCargo, /^\[features\]\s*\ndefault = \[\]\s*\ndevtools = /m);
  assert.match(sdkCargo, /^\[features\]\s*\ndefault = \[\]\s*\ndevtools = \["foundation-engine\/devtools"\]/m);
  assert.match(read('sdk/crates/engine/src/lib.rs'), /#\[cfg\(feature = "devtools"\)\]\s*\nmod devtools;/);
});

test('Gradle passes --features devtools to Cargo only in debug builds', () => {
  const sdkGradle = read('apps/shared/sdk/build.gradle.kts');
  assert.match(sdkGradle, /val rustRelease = .*buildsRelease\(\)/);
  const guarded = sdkGradle.match(/if \(rustRelease\) add\("--release"\) else addAll\(listOf\("--features", "devtools"\)\)/g) ?? [];
  assert.equal(guarded.length, 2, 'both host/iOS and Android cargo builds must gate devtools behind !rustRelease');
  const totalDevtoolsFeature = sdkGradle.match(/"devtools"/g) ?? [];
  assert.equal(totalDevtoolsFeature.length, 4, 'devtools should only appear in the two guarded branches and two input properties');
});

test('Release builds of the app leave the DevTools library out', () => {
  const appGradle = read('apps/shared/app/build.gradle.kts');
  assert.match(appGradle, /val includeDevTools = !buildsRelease\(\) && !providers\.gradleProperty\("app\.release"\)/);
  assert.match(appGradle, /if \(includeDevTools\) implementation\(projects\.devtools\)/);
  assert.match(appGradle, /src\/debugMain\/kotlin.*src\/releaseMain\/kotlin/);

  const releaseStub = read('apps/shared/app/src/releaseMain/kotlin/app/foundation/app/DevToolsEntry.kt');
  assert.doesNotMatch(releaseStub, /app\.devtools/);
  assert.match(releaseStub, /fun WithDevTools\(app: @Composable \(\) -> Unit\) = app\(\)/);
});

const LIBRARY = join(ROOT, 'apps/devtools');
const sources = () =>
  readdirSync(join(LIBRARY, 'src'), { recursive: true })
    .filter((file) => file.endsWith('.kt'))
    .map((file) => [file, readFileSync(join(LIBRARY, 'src', file), 'utf8')]);

test('DevTools is a library that knows nothing of the app it is in', () => {
  const gradle = read('apps/devtools/build.gradle.kts');
  assert.doesNotMatch(gradle, /projects\.|project\(|plugins\.foundation/, 'no module or build plugin of the app');
  const files = sources();
  assert.ok(files.length > 10);
  for (const [file, text] of files) {
    assert.match(text, /^package app\.devtools(\.ui)?$/m, `${file} is in the library's own package`);
    assert.doesNotMatch(text, /app\.foundation/, `${file} must not use the app`);
    assert.doesNotMatch(text, /^import (androidx\.compose\.material|org\.koin)/m, `${file} must not use Material or Koin`);
  }
});

test('Only the debug entry of the app connects the library', () => {
  const users = readdirSync(join(ROOT, 'apps'), { recursive: true })
    .filter((file) => file.endsWith('.kt') && !file.startsWith('devtools') && !file.includes('build/'))
    .filter((file) => /\bapp\.devtools\b/.test(read(join('apps', file))));
  assert.deepEqual(users, ['shared/app/src/debugMain/kotlin/app/foundation/app/DevToolsEntry.kt']);
});

test('Only the theme of the library names colors, and its parts know nothing of DevTools', () => {
  for (const [file, text] of sources().filter(([file]) => file.includes('commonMain'))) {
    if (!file.endsWith('ui/Theme.kt')) assert.doesNotMatch(text, /Color\(0x/, `${file} takes colors from the theme`);
    if (file.includes('/ui/')) assert.doesNotMatch(text, /^import app\.devtools\.(?!ui\.|resources\.)/m, `${file} is only a part to draw with`);
  }
});

test('DevTools speaks English and Indonesian', () => {
  const names = (folder) =>
    [...read(`apps/devtools/src/commonMain/composeResources/${folder}/strings.xml`).matchAll(/name="([^"]+)"/g)].map((m) => m[1]).sort();
  assert.deepEqual(names('values'), names('values-id'));
});
