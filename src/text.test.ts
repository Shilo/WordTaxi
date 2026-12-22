import { readdirSync, readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
import en from './locales/en.json';
import { failureText, offerText, plainText } from './text';

const folder = 'src-tauri/src';
const rust = readdirSync(folder, { recursive: true, encoding: 'utf8' })
  .filter((f) => f.endsWith('.rs'))
  .map((f) => readFileSync(`${folder}/${f}`, 'utf8').split('#[cfg(test)]')[0])
  .join('\n');

test('every failure the app can report has its own words', () => {
  const codes = [...rust.matchAll(/(?:Failure::(?:new|with)|self\.note|Err|ok_or)\(\s*"(\w+)"/g)].map((m) => m[1]);
  const mapped = [...rust.matchAll(/=> "([a-z]\w*)",/g)].map((m) => m[1]).filter((c) => !(c in en.offers.why));
  expect(codes.length).toBeGreaterThan(20);
  // "other" shows the detail, and "stopped" is the user's own choice, so nothing is shown.
  const missing = [...new Set([...codes, ...mapped])].filter(
    (code) => !['other', 'stopped'].includes(code) && plainText(code)[0] === 'Something went wrong.',
  );
  expect(missing).toEqual([]);
});

test('details are shown only where they help', () => {
  const words = (code: string, detail: string) => failureText({ code, detail }).join(' ');
  expect(words('other', 'HTTP 418')).toBe('Something went wrong. (HTTP 418)');
  expect(words('offline', 'dns error')).not.toContain('dns');
  expect(words('blocked', '403: region')).toContain('(403: region)');
});

test('the first sentence says what happened', () => {
  expect(plainText('offline')).toEqual(["Couldn't reach the service.", 'Check your connection.']);
  expect(plainText('nodraft')).toEqual(['Type your message first.', '']);
});

test('never says the text is unchanged when that is not sure', () => {
  expect(offerText('rich', false)[0]).toBe("Your text wasn't changed.");
  expect(offerText('unsure', true)[0]).toBe('Check the text box before you send.');
});
