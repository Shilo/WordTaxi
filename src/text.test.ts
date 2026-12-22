import { readdirSync, readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
import { failureText, offers } from './text';

const folder = 'src-tauri/src';
const rust = readdirSync(folder, { recursive: true, encoding: 'utf8' })
  .filter((f) => f.endsWith('.rs'))
  .map((f) => readFileSync(`${folder}/${f}`, 'utf8').split('#[cfg(test)]')[0])
  .join('\n');

test('every failure the app can report has its own words', () => {
  const codes = [...rust.matchAll(/(?:Failure::(?:new|with)|self\.note)\(\s*"(\w+)"/g)].map((m) => m[1]);
  const mapped = [...rust.matchAll(/=> "(\w+)",/g)].map((m) => m[1]).filter((c) => !(c in offers));
  expect(codes.length).toBeGreaterThan(20);
  // "other" shows the detail, and "stopped" is the user's own choice, so nothing is shown.
  const missing = [...new Set([...codes, ...mapped])].filter(
    (code) => !['other', 'stopped'].includes(code) && failureText({ code, detail: '' }) === 'Something went wrong.',
  );
  expect(missing).toEqual([]);
});

test('details are shown only where they help', () => {
  expect(failureText({ code: 'other', detail: 'HTTP 418' })).toBe('Something went wrong. (HTTP 418)');
  expect(failureText({ code: 'offline', detail: 'dns error' })).not.toContain('dns');
  expect(failureText({ code: 'blocked', detail: '403: region' })).toContain('(403: region)');
});
