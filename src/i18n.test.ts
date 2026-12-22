import { existsSync, readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
import { fileOf, languageName, tags } from './i18n';

const rust = readFileSync('src-tauri/src/languages.rs', 'utf8');
const languages = [.../LANGUAGES: \[&str; \d+\] = \[([^\]]+)\]/.exec(rust)![1].matchAll(/"([^"]+)"/g)].map((m) => m[1]);

test('every language that messages can be read in is also one for the windows', () => {
  expect(languages.length).toBeGreaterThan(30);
  expect(Object.keys(tags).sort()).toEqual([...languages].sort());
  expect(languages.filter((l) => !existsSync(`src/locales/${fileOf(l)}.json`))).toEqual([]);
});

test('every language has its own name', () => {
  const names = languages.map((l) => languageName(l, true));
  expect(new Set(names).size).toBe(languages.length);
  expect(names.filter((name) => Object.values(tags).includes(name)), 'only its code').toEqual([]);
  expect(languageName('Portuguese'), 'messages come in any').toBe('Portuguese');
  expect(languageName('Cantonese', true)).toBe('廣東話');
});
