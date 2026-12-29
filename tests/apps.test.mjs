// How the apps are built: see the compose-ui skill.
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { basename, join } from 'node:path';
import { test } from 'node:test';

const SHARED = join(import.meta.dirname, '../apps/shared');

const kotlin = (folder) =>
  readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.endsWith('.kt') && /src\/\w+Main/.test(entry.parentPath))
    .map((entry) => join(entry.parentPath, entry.name))
    .map((path) => ({ path: path.slice(SHARED.length + 1), name: basename(path, '.kt'), text: readFileSync(path, 'utf8') }));

const features = readdirSync(join(SHARED, 'feature'));
const files = [...kotlin(join(SHARED, 'feature')), ...kotlin(join(SHARED, 'files'))];

test('there is something to check', () => {
  assert.ok(files.length > 10, `${files.length} files`);
});

test('a screen never sees the SDK or Protobuf', () => {
  for (const { path, text } of files.filter((file) => /@Composable/.test(file.text))) {
    assert.doesNotMatch(text, /^import app\.foundation\.(driver|proto|sdk)\./m, `${path}: let the view model turn it into its state`);
  }
});

test('a view model is called <Name>ViewModel, in a file of its own', () => {
  for (const { path, name, text } of files) {
    for (const [, model] of text.matchAll(/^(?:internal )?class (\w+)[^{]*?:\s*ViewModel\(\)/gm)) {
      assert.match(model, /ViewModel$/, path);
      assert.equal(name, model, path);
    }
    assert.doesNotMatch(text, /class \w+(?<!View)Model\b/, path);
  }
});

test('a view model has one state', () => {
  for (const { path, text } of files.filter((file) => file.name.endsWith('ViewModel'))) {
    const states = [...text.matchAll(/^ {4}val \w+(?:: StateFlow<(\w+)>| =.*(?:asStateFlow|stateIn))/gm)];
    assert.equal(states.length, 1, `${path} has ${states.length}`);
    assert.match(states[0][1] ?? '', /UiState$/, path);
  }
});

test('features do not know each other', () => {
  for (const { path, text } of files) {
    const own = path.split('/')[1];
    for (const other of features.filter((feature) => feature !== own)) {
      assert.ok(!text.includes(`import app.foundation.feature.${other}.`), `${path} imports ${other}`);
    }
  }
});

test('every view model is in the Koin module of its feature', () => {
  for (const { path, name } of files.filter((file) => file.name.endsWith('ViewModel'))) {
    const module = files.find((file) => file.name.endsWith('Module') && file.path.slice(0, file.path.lastIndexOf('/')) === path.slice(0, path.lastIndexOf('/')));
    assert.ok(module?.text.includes(name), path);
  }
});

test('a Koin module is a function', () => {
  for (const { path, text } of files.filter((file) => file.name.endsWith('Module'))) {
    // A val keeps its singles, and gives them to the next app that is made: after the screen is recreated, or in the next test.
    assert.match(text, /^fun \w+Module\(\) = module \{/m, path);
  }
});

test('the app knows the module, the places and the entries of every feature', () => {
  const app = kotlin(join(SHARED, 'app')).map((file) => file.text).join('\n');
  for (const { path, text } of files) {
    for (const [, name] of text.matchAll(/^fun (?:\w+<NavKey>\.)?(\w+(?:Module|Places|Entries))\(/gm)) {
      assert.match(app, new RegExp(`^\\s+${name}\\(`, 'm'), `${name} of ${path}`);
    }
  }
});

test('every place can be saved', () => {
  for (const { path, text } of files) {
    for (const [, before, place] of text.matchAll(/^(.*)\ndata (?:object|class) (\w+).* : NavKey$/gm)) {
      assert.equal(before, '@Serializable', `${place} in ${path}`);
      assert.ok(text.includes(`subclass(${place}::class)`), `${place} in ${path}: the app would stop when the system saves it`);
    }
  }
});
