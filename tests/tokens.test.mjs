import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

import { parseColor, readTokens, toKotlin, toRust } from '../scripts/tokens.mjs';

const css = readFileSync(new URL('../web/src/lib/ui/tokens.css', import.meta.url), 'utf8');
const { colors } = readTokens(css);

const over = (top, under) =>
  Object.fromEntries(['r', 'g', 'b'].map((part) => [part, top[part] * top.a + under[part] * (1 - top.a)]));
function luminance(color) {
  const [r, g, b] = [color.r, color.g, color.b].map((part) =>
    part <= 0.04045 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4,
  );
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(front, back) {
  const [light, dark] = [luminance(over(front, back)), luminance(back)].sort((a, b) => b - a);
  return (light + 0.05) / (dark + 0.05);
}

test('colors are converted like a browser does', () => {
  const near = ({ r, g, b }, expected) =>
    [r, g, b].forEach((part, index) => assert.ok(Math.abs(part * 255 - expected[index]) < 1, `${part * 255}`));
  near(parseColor('oklch(1 0 0)'), [255, 255, 255]);
  near(parseColor('oklch(0.627955 0.257683 29.2339)'), [255, 0, 0]);
  near(parseColor('oklch(0.452014 0.313214 264.052)'), [0, 0, 255]);
  assert.equal(parseColor('oklch(0 0 0 / 0.5)').a, 0.5);
  assert.throws(() => parseColor('#fff'));
});

test('text can be read on every surface, in both themes', () => {
  const failures = [];
  const check = (theme, front, back, least) => {
    const under = colors[back][theme].a < 1 ? { ...over(colors[back][theme], colors.surface[theme]), a: 1 } : colors[back][theme];
    const ratio = contrast(colors[front][theme], under);
    if (ratio < least) failures.push(`${theme}: ${front} on ${back} is ${ratio.toFixed(2)}, needs ${least}`);
  };
  for (const theme of ['light', 'dark']) {
    for (const back of ['bg', 'surface', 'surface-2', 'surface-hover', 'elevated']) {
      for (const front of ['text', 'text-2', 'text-3']) check(theme, front, back, 4.5);
    }
    for (const back of ['bg', 'surface', 'elevated']) {
      for (const front of ['accent-text', 'danger', 'warn']) check(theme, front, back, 4.5);
      for (const front of ['accent', 'input-border']) check(theme, front, back, 3);
    }
    check(theme, 'accent-ink', 'accent', 4.5);
    for (const tone of ['accent', 'warn', 'danger']) {
      check(theme, tone === 'accent' ? 'accent-text' : tone, `${tone}-soft`, 4.5);
    }
  }
  assert.deepEqual(failures, []);
});

test('the apps have the same tokens as the website', () => {
  const kotlin = new URL(
    '../apps/shared/designsystem/src/commonMain/kotlin/app/foundation/designsystem/Tokens.kt',
    import.meta.url,
  );
  const rust = new URL('../desktop/src/ds/generated_tokens.rs', import.meta.url);
  assert.equal(readFileSync(kotlin, 'utf8'), toKotlin(css), 'Run: node scripts/tokens.mjs');
  assert.equal(readFileSync(rust, 'utf8'), toRust(css), 'Run: node scripts/tokens.mjs');
});

test('a value it does not know is refused, not dropped', () => {
  assert.throws(() => toKotlin(':root {\n\t--ui-new: 2rem;\n}'), /--ui-new/);
});
