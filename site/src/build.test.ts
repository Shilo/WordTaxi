import { fileURLToPath } from 'node:url';
import { build, type Rolldown } from 'vite';
import { expect, it } from 'vitest';

/** The page as visitors get it. The build once joined two good lines of CSS into one that no browser takes,
 * and two of the five people wrote in tiny letters, only there and not while developing. */
const config = fileURLToPath(new URL('../vite.config.ts', import.meta.url));
const { output } = (await build({ configFile: config, logLevel: 'silent', build: { write: false } })) as Rolldown.RolldownOutput;
const css = output.map((file) => (file.type === 'asset' && file.fileName.endsWith('.css') ? String(file.source) : '')).join('');
const size = String.raw`(?:min\([^)]*\)|[\d.]+cqw)`;

it('has no font with a percentage before its size, which browsers drop', () => {
  expect(css.match(/[{;]font:[^;}/]*?\d%\s[^;}]*/g)).toBeNull();
});

it.each(['es', 'ja', 'tr', 'ko', 'de', 'zh-Hans'])('writes big in the voice of %s', (voice) => {
  const rules = [...css.matchAll(new RegExp(String.raw`\[data-voice=${voice}\] \.big\{([^}]*)\}`, 'g'))].map((rule) => rule[1]);
  // Whole on a PC, and smaller on a phone.
  expect(rules[0]).toMatch(new RegExp(String.raw`(?:^|;)font:\d+ ${size}/[\d.]+ [A-Z]|font-size:${size}`));
  expect(rules[0]).toMatch(/Fredoka|Dela|Bagel|Huangyou/);
  expect(rules.length).toBeGreaterThan(1);
});
