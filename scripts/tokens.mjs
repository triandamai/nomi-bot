#!/usr/bin/env node
// Turns the website's tokens into Kotlin for the apps.
//
//   node scripts/tokens.mjs           writes Tokens.kt
//   node scripts/tokens.mjs --check   fails if it isn't up to date

import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const source = resolve(root, 'web/src/lib/ui/tokens.css');
const target = resolve(
  root,
  'apps/shared/designsystem/src/commonMain/kotlin/app/foundation/designsystem/Tokens.kt',
);
const rustTarget = resolve(root, 'desktop/src/ds/generated_tokens.rs');

const camel = (name) => name.replace(/-(\w)/g, (_, letter) => letter.toUpperCase());
const snake = (name) => name.replace(/-/g, '_');
const float = (number) => `${number}f`;

/** `oklch(L C H / A)` to `{r, g, b, a}`, each from 0 to 1. */
export function parseColor(text) {
  const match = text.match(/^oklch\(([\d.]+) ([\d.]+) ([\d.]+)(?: \/ ([\d.]+))?\)$/);
  if (!match) throw new Error(`Not a color this script understands: ${text}`);
  const [lightness, chroma, hue, alpha = 1] = match.slice(1).map((part) => part && Number(part));
  const a = chroma * Math.cos((hue * Math.PI) / 180);
  const b = chroma * Math.sin((hue * Math.PI) / 180);
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const [red, green, blue] = [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ].map((linear) => {
    const value = linear <= 0.0031308 ? 12.92 * linear : 1.055 * linear ** (1 / 2.4) - 0.055;
    return Math.min(1, Math.max(0, value));
  });
  return { r: red, g: green, b: blue, a: alpha };
}

export function readTokens(css) {
  const colors = {};
  const others = {};
  for (const [, name, value] of css.matchAll(/^\s*--ui-([\w-]+):\s*(.+);$/gm)) {
    const pair = value.match(/^light-dark\((oklch\([^)]+\)), (oklch\([^)]+\))\)$/);
    if (pair) colors[name] = { light: parseColor(pair[1]), dark: parseColor(pair[2]) };
    else others[name] = value;
  }
  return { colors, others };
}

function argb({ r, g, b, a }) {
  const hex = [a, r, g, b].map((part) => Math.round(part * 255).toString(16).padStart(2, '0'));
  return `Color(0x${hex.join('').toUpperCase()})`;
}

export function toKotlin(css) {
  const { colors, others } = readTokens(css);
  const names = Object.keys(colors);
  const scheme = (theme) =>
    names.map((name) => `    ${camel(name)} = ${argb(colors[name][theme])},`).join('\n');
  const sizes = [];
  const motion = [];
  for (const [name, value] of Object.entries(others)) {
    const [px, ms, curve] = [/^(\d+)px$/, /^(\d+)ms$/, /^cubic-bezier\((.+)\)$/].map((shape) => value.match(shape)?.[1]);
    if (px) sizes.push(`    const val ${camel(name)} = ${px}`);
    else if (ms) motion.push(`    const val ${camel(name)} = ${ms}`);
    else if (curve) motion.push(`    val ${camel(name)} = CubicBezierEasing(${curve.split(', ').map(float).join(', ')})`);
    else if (/^\d+$/.test(value)) sizes.push(`    const val ${camel(name)} = ${value}`);
    else throw new Error(`Not a value this script understands: --ui-${name}: ${value}`);
  }
  return `// Written by scripts/tokens.mjs from web/src/lib/ui/tokens.css. Change it there.
package app.foundation.designsystem

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

@Immutable
class Colors(
${names.map((name) => `    val ${camel(name)}: Color,`).join('\n')}
)

internal val LightColors = Colors(
${scheme('light')}
)

internal val DarkColors = Colors(
${scheme('dark')}
)

/** Sizes in \`dp\`, or \`sp\` for text. */
object Sizes {
${sizes.join('\n')}
}

object Motion {
${motion.join('\n')}
}
`;
}

export function toRust(css) {
  const { colors, others } = readTokens(css);
  const rgbaHex = ({ r, g, b, a }) => {
    const hex = [r, g, b, a].map((part) => Math.round(part * 255).toString(16).padStart(2, '0'));
    return `0x${hex.join('').toUpperCase()}`;
  };
  const scheme = (theme) =>
    Object.keys(colors)
      .map((name) => `    ${snake(name)}: ${rgbaHex(colors[name][theme])},`)
      .join('\n');
  const fields = Object.keys(colors)
    .map((name) => `    pub ${snake(name)}: u32,`)
    .join('\n');
  const sizes = [];
  for (const [name, value] of Object.entries(others)) {
    const px = value.match(/^(\d+)px$/)?.[1];
    const ms = value.match(/^(\d+)ms$/)?.[1];
    if (px) sizes.push(`pub const ${snake(name).toUpperCase()}: f32 = ${px}.0;`);
    else if (ms) sizes.push(`pub const ${snake(name).toUpperCase()}_MS: u64 = ${ms};`);
  }
  return `// Written by scripts/tokens.mjs from web/src/lib/ui/tokens.css. Change it there.
#![allow(dead_code)]

use gpui::{rgba, Hsla};

#[derive(Debug, Clone, Copy)]
pub struct GeneratedPalette {
${fields}
}

impl GeneratedPalette {
    pub fn hsla(hex: u32) -> Hsla {
        rgba(hex).into()
    }
}

pub const LIGHT_PALETTE: GeneratedPalette = GeneratedPalette {
${scheme('light')}
};

pub const DARK_PALETTE: GeneratedPalette = GeneratedPalette {
${scheme('dark')}
};

${sizes.join('\n')}
`;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const css = readFileSync(source, 'utf8');
  const kotlin = toKotlin(css);
  const rust = toRust(css);
  if (process.argv.includes('--check')) {
    if (readFileSync(target, 'utf8') !== kotlin) {
      console.error('The apps have old tokens. Run: node scripts/tokens.mjs');
      process.exit(1);
    }
    if (readFileSync(rustTarget, 'utf8') !== rust) {
      console.error('The GPUI desktop has old tokens. Run: node scripts/tokens.mjs');
      process.exit(1);
    }
  } else {
    writeFileSync(target, kotlin);
    writeFileSync(rustTarget, rust);
  }
}
