// @vitest-environment happy-dom
import { beforeEach, expect, test, vi } from 'vitest';
import es from './locales/es.json';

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
const plain = (text: string) => text.split('\n').map((line) => ({ kind: 'text', runs: line ? [{ text: line }] : [] }));
/** Text without marks can be given as it is. */
const show = (bubble: Record<string, unknown>) => {
  const now: Record<string, unknown> = { number: 1, ...bubble };
  if (typeof now.original === 'string') now.original = plain(now.original);
  if (typeof now.text === 'string' && now.kind === 'read') now.text = plain(now.text);
  events.bubble({ payload: now });
};
const reading = { kind: 'read', original: 'jaja ni de broma', from: 'Spanish', to: 'English', text: 'lol no way', source: 'message', canSelect: true, canReply: true, reply: null };
const reply = { state: 'written', text: 'jajaja sí', meaning: 'haha yes', copied: true };
/** The app says how copying went. */
const copied = (part: string, failure: object | null = null) => events.copied({ payload: { part, failure } });
const ticks = () => [...box().querySelectorAll('.icon-tick')].map((tick) => tick.closest('button')!.getAttribute('aria-label'));
const commands = () => asked.map(([name]) => name).filter((name) => name !== 'bubble_fit');

beforeEach(async () => {
  vi.resetModules();
  asked.length = 0;
  document.body.innerHTML = '<main id="bubble"></main>';
  document.documentElement.lang = '';
  await import('./bubble');
  asked.length = 0;
});

test('says at once which of the two it is working on', () => {
  show({ kind: 'working', doing: 'theirs', original: null });
  expect(box().textContent).toBe('Translating this message…');
  show({ kind: 'working', doing: 'mine', original: null });
  expect(box().textContent).toBe('Translating your text…');
  expect(asked.filter(([name]) => name === 'bubble_fit')).toHaveLength(2);
});

test('a reading can be copied and closed', () => {
  show(reading);
  expect(box().textContent).toContain('lol no way');
  button('Copy translation')!.click();
  expect(box().querySelector('.icon-tick'), 'not before the app has done it').toBeNull();
  copied('text');
  expect(ticks()).toEqual(['Copy translation']);
  button('Close')!.click();
  expect(asked.filter(([name]) => name !== 'bubble_fit')).toEqual([['bubble_copy', { part: 'text' }], ['bubble_close', undefined]]);
});

test('the tick is on what is on the clipboard now', () => {
  vi.useFakeTimers();
  show(reading);
  box().querySelector<HTMLButtonElement>('.words')!.click();
  button('Copy translation')!.click();
  button('Copy original')!.click(); // before the app has answered
  copied('text');
  expect(ticks()).toEqual(['Copy translation']);
  vi.advanceTimersByTime(1000);
  copied('original');
  expect(ticks(), 'only one').toEqual(['Copy original']);
  vi.advanceTimersByTime(1000);
  expect(ticks(), 'for as long as the first').toEqual(['Copy original']);
  copied('original', { code: 'copy', detail: '' });
  expect(ticks(), 'the old one does not count for this').toEqual([]);
  vi.useRealTimers();
});

test('a reply that is not on the clipboard is still there, with a button to copy it', () => {
  show({ ...reading, reply });
  expect(box().textContent).toContain('Paste it with');
  show({ ...reading, reply: { ...reply, copied: false } }); // it failed, or they copied something else
  expect(box().textContent).toContain('jajaja sí');
  expect(box().textContent).not.toContain('Paste it with');
  asked.length = 0;
  button('Copy reply')!.click();
  expect(asked[0]).toEqual(['bubble_copy', { part: 'reply' }]);
  show({ ...reading, reply });
  copied('reply');
  expect(ticks()).toEqual(['Copy reply']);
});

test('a copy that fails says so, and the text stays to try again', () => {
  show({ kind: 'offer', why: 'changed', mine: true, text: 'my own words' });
  const copy = () => button('Copy your text')!.click();
  copy();
  copied('text', { code: 'copy', detail: 'busy' });
  expect(box().querySelector('[role=alert]')!.textContent).toBe("Couldn't copy. (busy)");
  expect(box().textContent).toContain('my own words');
  copy();
  expect(commands()).toEqual(['bubble_copy', 'bubble_copy']);
  copied('text', { code: 'copy', detail: 'busy' });
  expect(box().querySelectorAll('[role=alert]'), 'once').toHaveLength(1);
});

test('the language of a message can be corrected, also when it seems to be your own', async () => {
  for (const [bubble, label] of [
    [reading, 'From Spanish. Change the language'],
    [{ ...reading, from: null }, 'From Unknown. Change the language'],
    [{ kind: 'same', original: 'ok', to: 'English' }, 'This is already in English. Change the language'],
  ] as const) {
    show(bubble);
    button(label)!.click();
    await vi.waitFor(() => expect(button('German')).toBeDefined());
    expect(button('English'), 'what it is translated into').toBeUndefined();
    button('German')!.click();
    expect(asked.at(-1)).toEqual(['bubble_pick', { language: 'German' }]);
  }
});

test('it says where the text comes from, and why a letter may be wrong', () => {
  for (const [source, words] of [['message', 'Message: '], ['selection', 'Selected: '], ['screen', 'On screen: ']]) {
    for (const bubble of [{ kind: 'same', original: reading.original, to: 'English', source, canSelect: true }, { ...reading, source }]) {
      show(bubble);
      expect(box().querySelector('.original')!.textContent).toBe(`${words}jaja ni de broma`);
      const about = button('About text from your screen');
      expect(Boolean(about)).toBe(source === 'screen');
    }
  }
  const info = button('About text from your screen')!;
  expect(info.title).toContain('A letter may be wrong.');
  expect(info.nextElementSibling, 'left of it').toBe(button('Copy translation'));
  const why = () => box().querySelector('.why')?.textContent;
  for (const open of [true, false, true]) {
    asked.length = 0;
    info.click();
    expect(why()).toBe(open ? info.title : undefined);
    expect(info.getAttribute('aria-expanded')).toBe(String(open));
    expect(asked.map(([name]) => name), 'the window fits it').toEqual(['bubble_fit']);
  }
});

test('the language to read in can be changed too', async () => {
  show(reading);
  const lists = () => box().querySelectorAll('.languages');
  button('From Spanish. Change the language')!.click();
  await vi.waitFor(() => expect(lists()).toHaveLength(1));
  button('To English. Change the language')!.click();
  await vi.waitFor(() => expect(button('From Spanish. Change the language')!.getAttribute('aria-expanded')).toBe('false'));
  await vi.waitFor(() => expect(lists(), 'only one of the two is open').toHaveLength(1));
  expect(button('Spanish'), 'the message is in it').toBeUndefined();
  expect(button('German'), 'they have their own names here, to be found by who reads them').toBeUndefined();
  button('Deutsch')!.click();
  expect(asked.at(-1)).toEqual(['bubble_pick_to', { language: 'German' }]);
});

test('every language is there after the question about a chat', async () => {
  show({ kind: 'ask', chat: 'Mateo', wholeApp: false, first: ['Spanish', 'German', 'French', 'Italian', 'Polish', 'Dutch', 'Greek', 'Czech', 'Danish', 'Thai', 'Malay'] });
  show({ ...reading, to: 'Spanish', from: 'German' });
  button('To Spanish. Change the language')!.click();
  await vi.waitFor(() => expect(button('English')).toBeDefined());
});

test('it says when it can be used, which is once it hears what to show', async () => {
  vi.resetModules();
  await import('./bubble');
  expect(asked.map(([name]) => name)).toEqual(['my_language', 'bubble_ready']);
});

test('nothing stays in it after it was closed', async () => {
  show({ kind: 'working', doing: 'theirs', original: 'jaja ni de broma', source: 'message' });
  expect(box().querySelector('.road'), 'it moves').not.toBeNull();
  asked.length = 0;
  events.bubble({ payload: null });
  expect(box().innerHTML).toBe('');
  expect(box().style.getPropertyValue('--least'), 'the next one gets its own size').toBe('');
  events.language({ payload: 'French' });
  await vi.waitFor(() => expect(document.documentElement.lang).toBe('fr'));
  expect(box().innerHTML, 'not even in another language').toBe('');
  expect(asked, 'and the window stays closed').toEqual([]);
  show(reading);
  expect(box().textContent).toContain('lol no way');
});

test('it speaks the language of the user', async () => {
  show(reading);
  events.language({ payload: 'Spanish' });
  await vi.waitFor(() => expect(document.documentElement.lang).toBe('es'));
  expect(button(es.bubble.copyTranslation)).toBeDefined();
  expect(box().querySelector('.pick')!.textContent).toBe('Español');
  events.language({ payload: 'Hebrew' });
  await vi.waitFor(() => expect(document.documentElement.dir).toBe('rtl'));
});

test('a second click on the language closes the list again', async () => {
  show(reading);
  const pick = button('From Spanish. Change the language')!;
  const click = async (times: number, open: boolean) => {
    asked.length = 0;
    for (let i = 0; i < times; i++) pick.click();
    await vi.waitFor(() => expect(asked.filter(([name]) => name === 'bubble_fit')).toHaveLength(times));
    expect(box().querySelectorAll('.languages')).toHaveLength(Number(open));
    expect(pick.getAttribute('aria-expanded')).toBe(String(open));
  };
  await click(3, true); // faster than the list comes
  await click(1, false);
  await click(1, true);
});

test('a reply is asked for once, and says what it means', () => {
  show(reading);
  button('Write a reply and copy it')!.click();
  button('Write a reply and copy it')!.click();
  expect(commands()).toEqual(['bubble_reply']);
  show({ ...reading, reply: { state: 'busy' } });
  expect(box().textContent).toContain('Writing a reply…');
  show({ ...reading, reply });
  for (const part of ['lol no way', 'jajaja sí', 'haha yes', 'Reply copied.']) expect(box().textContent).toContain(part);
  expect(button('Write another reply and copy it')).toBeDefined();
  show({ ...reading, reply: { state: 'failed', code: 'timeout', detail: '' } });
  expect(box().textContent).toContain('lol no way');
  expect(box().textContent).toContain('It took too long.');
});

test('it shows what it translates, and after a click all of it with a copy button', () => {
  const line = () => box().querySelector<HTMLButtonElement>('.original .words')!;
  const words = () => line().querySelector('span')!.textContent;
  const written = { kind: 'written', from: 'English', to: 'Portuguese', original: reading.original, undo: { way: 'twice', keys: 'Ctrl' } };
  for (const bubble of [
    reading, { kind: 'same', original: reading.original, to: 'English' }, written,
    { kind: 'working', doing: 'theirs', original: reading.original }, { kind: 'working', doing: 'mine', original: reading.original },
  ]) {
    show(bubble);
    expect(words()).toBe('jaja ni de broma');
    expect(line().getAttribute('aria-expanded')).toBe('false');
    expect(button('Copy original')).toBeUndefined();
  }
  asked.length = 0;
  line().click();
  expect(line().getAttribute('aria-expanded')).toBe('true');
  expect(asked.map(([name]) => name), 'the window grows with it').toEqual(['bubble_fit']);
  show(written);
  expect(line().getAttribute('aria-expanded'), 'the bubble only changed').toBe('true');
  button('Copy original')!.click();
  expect(asked.at(-1)).toEqual(['bubble_copy', { part: 'original' }]);
  copied('original');
  expect(ticks()).toEqual(['Copy original']);
  line().click();
  expect(button('Copy original')).toBeUndefined();
  line().click();
  show({ ...reading, original: 'something else' });
  expect(line().getAttribute('aria-expanded'), 'another message').toBe('false');
});

test('what they are reading stays in place when the rest arrives', () => {
  show({ kind: 'working', doing: 'theirs', original: reading.original, source: 'message' });
  const words = box().querySelector<HTMLButtonElement>('.words')!;
  words.click();
  words.focus();
  const place = words.querySelector('span')!;
  place.scrollTop = 40;
  show(reading);
  const still = () => {
    expect(box().querySelector('.words')).toBe(words);
    expect(words.isConnected && place.scrollTop === 40 && document.activeElement === words).toBe(true);
    expect(words.getAttribute('aria-expanded')).toBe('true');
  };
  still();
  expect(box().querySelector('.expected')).toBeNull();
  const translation = box().querySelector('.text')!;
  translation.scrollTop = 60;
  show({ ...reading, reply: { state: 'busy' } });
  show({ ...reading, reply });
  still();
  expect(box().querySelector('.text')).toBe(translation);
  expect(translation.scrollTop).toBe(60);
  expect(box().querySelectorAll('.words, .text, .corner')).toHaveLength(4); // the reply is a text too
});

test('text looks the way its author wrote it', () => {
  const marked = [
    { kind: 'h1', runs: [{ text: 'Reglas ' }, { text: 'nuevas', marks: ['b', 'i'] }] },
    { kind: 'text', runs: [] },
    { kind: 'text', runs: [{ text: '  • ver ' }, { text: 'aquí', marks: ['u'], link: 'https://example.com/<b>' }] },
    { kind: 'code', runs: [{ text: '  <b>x</b>  y' }] },
    { kind: 'quote', runs: [{ text: 'no', marks: ['s'] }, { text: '/ayuda', marks: ['code'] }] },
  ];
  show({ ...reading, original: marked, text: marked });
  const closed = box().querySelector('.words > span')!;
  expect(closed.innerHTML, 'one line, without marks').toBe('Reglas nuevas\n\n  • ver aquí\n  &lt;b&gt;x&lt;/b&gt;  y\nno/ayuda');
  box().querySelector<HTMLButtonElement>('.words')!.click();
  for (const text of [closed, box().querySelector('.main-text')!]) {
    expect([...text.children].map((line) => line.className)).toEqual(['line h1', 'line', 'line', 'line code', 'line quote']);
    expect([...text.children].map((line) => line.innerHTML)).toEqual([
      'Reglas <b><i>nuevas</i></b>',
      '<br>',
      '  • ver <span class="link" title="https://example.com/<b>"><u>aquí</u></span>',
      '  &lt;b&gt;x&lt;/b&gt;  y',
      '<s>no</s><code>/ayuda</code>',
    ]);
    expect(text.querySelector('a')).toBeNull();
  }
});

test('it keeps room for the translation of a message, but not for that of your own text', () => {
  show({ kind: 'working', doing: 'theirs', original: 'jaja ni\n\nde broma', source: 'message' });
  const lines = box().querySelector('.expected')!;
  expect([...lines.children].map((line) => line.textContent)).toEqual(['jaja ni', '', 'de broma']);
  expect(lines.getAttribute('aria-hidden')).toBe('true');
  for (const doing of ['mine', 'undo']) {
    show({ kind: 'working', doing, original: 'no way', source: null });
    expect(box().querySelector('.expected')).toBeNull();
  }
  show({ kind: 'working', doing: 'theirs', original: null, source: null });
  expect(box().querySelector('.expected')).toBeNull();
});

test('a long text makes it wider, and it does not get narrower before another message', () => {
  let height = 7 * 24;
  const measured = vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockImplementation(() => height);
  show(reading);
  expect(box().className).toBe('wide');
  expect(asked.at(-1)![1].least).toBe(20 - 2 * 24); // all but five lines can scroll away
  height = 24;
  show({ ...reading, text: 'nope' });
  expect(box().className).toBe('wide');
  show({ ...reading, original: 'hola' });
  expect(box().className).toBe('');
  // Its lines would break in other places while they read them.
  box().querySelector<HTMLButtonElement>('.words')!.click();
  height = 7 * 24;
  show({ ...reading, original: 'hola', text: 'something long' });
  expect(box().className).toBe('');
  measured.mockRestore();
});

test('the languages for your own text are above the button, because that bubble grows upwards', async () => {
  const order = () => [...box().querySelectorAll('.original, .main-text, .languages, .status, .corner')].map((e) => e.classList[0]);
  const written = { kind: 'written', from: 'English', to: 'Portuguese', original: 'hello', undo: { way: 'twice', keys: 'Ctrl' } };
  for (const [bubble, room, all] of [
    [written, 0, ['original', 'languages', 'status', 'corner']],
    [{ ...written, to: 'Dutch', original: 'under its text box' }, 900, ['original', 'status', 'languages', 'corner']],
    [reading, 200, ['original', 'text', 'status', 'languages', 'corner']],
  ] as const) {
    show(bubble);
    events.room({ payload: room }); // once it is placed
    box().querySelector<HTMLButtonElement>('.pick')!.click();
    await vi.waitFor(() => expect(order()).toEqual(all));
  }
});

test('without room under it, a list of languages opens above the button too', async () => {
  vi.spyOn(HTMLElement.prototype, 'offsetHeight', 'get').mockReturnValue(188);
  const isAbove = async (bubble: object, room: number) => {
    show(bubble as Record<string, unknown>);
    events.room({ payload: room });
    box().querySelector<HTMLButtonElement>('.pick')!.click();
    await vi.waitFor(() => expect(box().querySelector('.languages')).not.toBeNull());
    const above = box().querySelector('.languages')!.nextElementSibling === box().querySelector('.status');
    const over = () => asked.at(-1)![1].over;
    await vi.waitFor(() => expect(over(), 'the button stays where it is').toBe(above));
    box().querySelector<HTMLButtonElement>('.pick')!.click();
    await vi.waitFor(() => expect(box().querySelector('.languages')).toBeNull());
    expect([asked.at(-1)![0], over()], 'also when it closes').toEqual(['bubble_fit', above]);
    return above;
  };
  expect(await isAbove(reading, 100)).toBe(true);
  expect(await isAbove({ ...reading, original: 'other', from: 'Dutch' }, 188), 'and 8 between them').toBe(true);
  expect(await isAbove({ ...reading, original: 'more', from: 'Thai' }, 196)).toBe(false);
  vi.restoreAllMocks();
});

test('a list they opened stays open when the reply comes', async () => {
  show(reading);
  button('From Spanish. Change the language')!.click();
  await vi.waitFor(() => expect(box().querySelector('.languages')).not.toBeNull());
  const list = box().querySelector('.languages')!;
  for (const now of [{ state: 'busy' }, reply]) {
    show({ ...reading, reply: now });
    expect(box().querySelector('.languages')).toBe(list);
    expect(box().querySelector<HTMLButtonElement>('.icon-reply')!.closest('button')!.disabled).toBe(now.state === 'busy');
  }
});

test('every bubble starts with its own width', () => {
  const width = () => box().style.getPropertyValue('--least');
  const measured = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect');
  for (const bubble of [{ kind: 'offer', why: 'changed', mine: false, text: 'a long one' }, { kind: 'offer', why: 'changed', mine: false, text: 'short' }]) {
    let before = '?';
    measured.mockImplementation(() => { before = width(); return new DOMRect(0, 0, 300, 100); });
    show(bubble);
    expect(before).toBe('');
    expect(width()).toBe('300px');
  }
  measured.mockRestore();
});

test('a reply does not make the bubble wider', () => {
  show(reading);
  expect(box().className).toBe('');
  show({ ...reading, reply });
  expect(box().className).toBe('settled');
  show({ ...reading, original: 'hola' });
  expect(box().className).toBe('');
});

test('what they scrolled to stays there in another language', async () => {
  show(reading);
  box().querySelector<HTMLButtonElement>('.words')!.click();
  const place = () => box().querySelector('.words > span')!;
  const old = place();
  old.scrollTop = 40;
  events.language({ payload: 'Spanish' });
  await vi.waitFor(() => expect(place()).not.toBe(old));
  expect(place().scrollTop).toBe(40);
});

test('a translated draft says how to undo it, and can be closed', () => {
  show({ kind: 'written', from: 'English', to: 'Portuguese', original: 'hello', undo: { way: 'twice', keys: 'Ctrl' } });
  expect(box().textContent).toContain('Double-tapCtrlto undo');
  button('Close')!.click();
  expect(commands()).toEqual(['bubble_close']);
});

test('a translated draft has a button to undo it if there is no shortcut', () => {
  show({ kind: 'written', from: 'English', to: 'Portuguese', original: 'hello', undo: { way: 'off', keys: 'Ctrl' } });
  const undo = [...box().querySelectorAll('button')].find((b) => b.textContent === 'Undo')!;
  undo.click();
  expect(asked.at(-1)![0]).toBe('bubble_undo');
  expect(box().textContent).not.toContain('Ctrl');
});

test('every bubble has the settings and close in the same corner', () => {
  const undo = { way: 'twice', keys: 'Ctrl' };
  for (const bubble of [
    { kind: 'working', doing: 'theirs', original: null }, { kind: 'working', doing: 'undo', original: 'hello' },
    reading, { ...reading, reply },
    { kind: 'same', original: 'ok', to: 'English' }, { kind: 'ask', chat: 'Ana', wholeApp: false, first: ['German'] },
    { kind: 'written', from: 'English', to: 'German', original: 'hello', undo },
    { kind: 'offer', why: 'changed', mine: false, text: 'hola' },
    { kind: 'note', code: 'key', detail: '', fix: true }, { kind: 'note', code: 'nothing', detail: '', fix: false },
  ]) {
    show(bubble);
    asked.length = 0;
    const corner = box().querySelectorAll<HTMLButtonElement>('#bubble > div > .corner > button');
    expect([...corner].map((b) => b.title), bubble.kind).toEqual(['Settings', 'Close']);
    expect(box().querySelectorAll('.icon-close')).toHaveLength(1);
    corner.forEach((b) => b.click());
    expect(commands()).toEqual(['show_settings', 'bubble_close']);
  }
});

test('the taxi opens the settings too, wherever it is', () => {
  for (const bubble of [
    { kind: 'working', doing: 'theirs', original: null }, reading, { ...reading, reply: { state: 'busy' } },
    { kind: 'same', original: 'ok', to: 'English' }, { kind: 'ask', chat: 'Ana', wholeApp: false, first: ['German'] },
    { kind: 'written', from: 'English', to: 'German', original: 'hello', undo: { way: 'twice', keys: 'Ctrl' } },
    { kind: 'note', code: 'nothing', detail: '', fix: false },
  ]) {
    show(bubble);
    const taxis = [...box().querySelectorAll('img')];
    expect(taxis.length, bubble.kind).toBeGreaterThan(0);
    for (const taxi of taxis) {
      asked.length = 0;
      taxi.click();
      expect(commands(), bubble.kind).toEqual(['show_settings']);
      expect(taxi.closest('button')!.title).toBe('Settings');
    }
  }
});

test('the model on this PC offers no reply', () => {
  show({ ...reading, canReply: false });
  expect(button('Write a reply and copy it')).toBeUndefined();
});
