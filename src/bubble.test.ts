// @vitest-environment happy-dom
import { beforeEach, expect, test, vi } from 'vitest';

const asked: [string, any][] = [];
const events: Record<string, (event: { payload: unknown }) => void> = {};
vi.mock('@tauri-apps/api/core', () => ({
  invoke: async (name: string, input: unknown) => {
    asked.push([name, input]);
    return name === 'languages' ? ['English', 'French', 'German', 'Spanish', 'Dutch', 'Greek', 'Hindi', 'Thai', 'Turkish', 'Urdu'] : undefined;
  },
}));
vi.mock('@tauri-apps/api/event', () => ({ listen: async (name: string, heard: (event: { payload: unknown }) => void) => { events[name] = heard; } }));

const box = () => document.getElementById('bubble')!;
const button = (label: string) => [...box().querySelectorAll('button')].find((b) => (b.getAttribute('aria-label') ?? b.textContent) === label);
const show = (bubble: object) => events.bubble({ payload: { number: 1, ...bubble } });
const reading = { kind: 'read', from: 'Spanish', to: 'English', text: 'lol no way', seen: false, canReply: true, reply: null };
const commands = () => asked.map(([name]) => name).filter((name) => name !== 'bubble_fit');

beforeEach(async () => {
  vi.resetModules();
  asked.length = 0;
  document.body.innerHTML = '<main id="bubble"></main>';
  await import('./bubble');
});

test('says at once which of the two it is working on', () => {
  show({ kind: 'working', doing: 'theirs' });
  expect(box().textContent).toBe('Translating this message…');
  show({ kind: 'working', doing: 'mine' });
  expect(box().textContent).toBe('Translating your text…');
  expect(asked.filter(([name]) => name === 'bubble_fit')).toHaveLength(2);
});

test('a reading can be copied and closed', () => {
  show(reading);
  expect(box().textContent).toContain('lol no way');
  button('Copy translation')!.click();
  expect(box().querySelector('.icon-tick')).not.toBeNull();
  button('Close')!.click();
  expect(commands()).toEqual(['bubble_copy', 'bubble_close']);
});

test('the language of a message can be corrected, also when it seems to be your own', async () => {
  for (const [bubble, label] of [
    [reading, 'From Spanish. Change the language'],
    [{ ...reading, from: null }, 'From Unknown. Change the language'],
    [{ kind: 'same', to: 'English' }, 'This is already in English. Change the language'],
  ] as const) {
    show(bubble);
    button(label)!.click();
    await vi.waitFor(() => expect(button('German')).toBeDefined());
    expect(button('English'), 'what it is translated into').toBeUndefined();
    button('German')!.click();
    expect(asked.at(-1)).toEqual(['bubble_pick', { language: 'German' }]);
  }
});

test('a reply is asked for once, and says what it means', () => {
  show(reading);
  button('Write a reply and copy it')!.click();
  button('Write a reply and copy it')!.click();
  expect(commands()).toEqual(['bubble_reply']);
  show({ ...reading, reply: { state: 'busy' } });
  expect(box().textContent).toContain('Writing a reply…');
  show({ ...reading, reply: { state: 'copied', text: 'jajaja sí', meaning: 'haha yes' } });
  for (const part of ['lol no way', 'jajaja sí', 'haha yes', 'Reply copied.']) expect(box().textContent).toContain(part);
  expect(button('Write another reply and copy it')).toBeDefined();
  show({ ...reading, reply: { state: 'failed', code: 'timeout', detail: '' } });
  expect(box().textContent).toContain('lol no way');
  expect(box().textContent).toContain('It took too long.');
});

test('the model on this PC offers no reply', () => {
  show({ ...reading, canReply: false });
  expect(button('Write a reply and copy it')).toBeUndefined();
});
