// @vitest-environment happy-dom
import { beforeEach, expect, test, vi } from 'vitest';
import es from './locales/es.json';

type Commands = Record<string, (input: any) => unknown>;
let commands: Commands;
const events: Record<string, (event?: unknown) => void> = {};
const changed = () => events.changed();
const asked: [string, any][] = [];
/** What the page asked to save. In `asked`, the rest of the settings is there too. */
const changes: object[] = [];

vi.mock('@tauri-apps/api/core', () => ({
  invoke: async (name: string, input: unknown) => {
    asked.push([name, input]);
    return structuredClone(await commands[name]?.(input));
  },
}));
vi.mock('@tauri-apps/api/event', () => ({ listen: async (name: string, heard: () => void) => { events[name] = heard; } }));

const ctrl = { way: 'twice', keys: 'Ctrl' };
const models = { deepseek: [{ id: 'flash', name: 'Flash' }, { id: 'pro', name: 'V4 Pro' }], claude: [{ id: 'opus', name: 'Opus' }], opencode: [] };
const view = (more: object = {}, settings: object = {}) => ({
  settings: { myLanguage: 'English', read: ctrl, write: ctrl, taxi: true, keepBoth: false, engine: null, models: {}, apps: ['discord'], ...settings },
  automatic: 'English', languages: ['English', 'Hebrew'], models, keys: [], account: null, saved: [], plans: [], installed: false,
  downloading: null, installFailure: null, taken: [], gap: 500, problem: null, startup: false, ...more,
});
const problem = (code: string) => ({ code, detail: '' });

/** Opens the page with these answers from the app. */
async function open(now: object, more: Commands = {}) {
  let current = now;
  commands = { view: () => current, chatgpt_models: () => [{ id: 'luna', name: 'Luna' }], local_progress: () => null, ...more };
  // The page sends what changed, and the app adds it to what it has.
  const { save } = more;
  let kept = (now as ReturnType<typeof view>).settings;
  changes.length = 0;
  if (save) commands.save = (input) => {
    changes.push(input.new);
    input.new = { ...kept, ...input.new };
    const answer = save(input);
    kept = input.new;
    return answer;
  };
  vi.resetModules();
  asked.length = 0;
  document.body.innerHTML = '<main id="settings"></main><p id="spoken" role="status"></p>';
  await import('./settings');
  if (at('edit')?.getAttribute('aria-expanded') === 'false') at('edit').click(); // most tests need the shortcuts
  return (next: object) => { current = next; };
}
const settle = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
const text = () => document.getElementById('settings')!.textContent!;
const at = (id: string) => document.getElementById(id) as HTMLButtonElement & HTMLInputElement;
const button = (name: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === name);
const part = (id: string) => document.querySelector(`[aria-labelledby="${id}-name"]`)!;
const key = (type: string, init: object) => dispatchEvent(Object.assign(new KeyboardEvent(type, { cancelable: true }), init));
const keyDown = (init: object) => key('keydown', init);
const press = (name: string) => keyDown({ key: name, code: name, keyCode: 0 });
const tapCtrl = () => { keyDown({ key: 'Control', ctrlKey: true }); key('keyup', { key: 'Control' }); };
const spoken = () => document.getElementById('spoken')!.textContent!;
const focused = () => document.activeElement!.id;
const pick = (id: string) => { at(id).checked = true; at(id).dispatchEvent(new Event('change')); };
const saved = () => asked.filter(([name]) => name === 'save').map(([, input]) => input.new);
/** A promise to finish by hand. */
function later<T>() {
  let done!: (value: T) => void, fail!: (error: unknown) => void;
  const promise = new Promise<T>((a, b) => { done = a; fail = b; });
  return { promise, done, fail };
}

beforeEach(() => localStorage.clear());

test('looking at another translator changes nothing', async () => {
  await open(view({ account: 'a@b.c' }, { engine: 'chatgpt' }));
  at('change').click();
  at('open-key').click();
  at('service-claude').click();
  expect(text()).toContain('ChatGPT stays in use until another one works.');
  expect(asked.map(([name]) => name)).toEqual(['view', 'try_shortcuts', 'chatgpt_models']);
});

test('only the button to press next is yellow', async () => {
  const yellow = () => [...document.querySelectorAll('.main')].map((b) => b.id);
  const all = { installed: true, account: 'a@b.c', keys: ['claude'] };
  for (const [now, wanted] of [
    [view(), ['download']],
    [view({ account: 'a@b.c' }), ['chatgpt-use']],
    [view({ installed: true, account: 'a@b.c' }), []],
    [view(all, { engine: 'local' }), ['chatgpt-use']],
    [view(all, { engine: 'chatgpt' }), ['local-use']],
    [view(all, { engine: 'claude' }), []],
  ] as const) {
    await open(now);
    at('change')?.click();
    expect(yellow()).toEqual(wanted);
    if (at('open-key')) {
      at('open-key').click();
      at('service-deepseek').click();
      expect(yellow(), 'the key they are entering').toEqual(['save-key']);
    }
  }
});

test('the terms open from the setup and from the settings', async () => {
  for (const now of [view(), view({ account: 'a@b.c' }, { engine: 'chatgpt' })]) {
    await open(now);
    at('open-terms').click();
    expect(asked.at(-1)).toEqual(['open_page', { page: 'terms' }]);
  }
});

test('a new key is tried, and only then in use', async () => {
  const works = view({ keys: ['deepseek'] }, { engine: 'deepseek' });
  await open(view(), { use_engine: () => ({ view: works, text: 'sí', milliseconds: 900 }) });
  at('open-key').click();
  at('key').value = 'sk-1';
  at('key').dispatchEvent(new Event('input'));
  at('save-key').form!.dispatchEvent(new Event('submit', { cancelable: true }));
  await settle();
  expect(asked.at(-1)).toEqual(['use_engine', { engine: 'deepseek', key: 'sk-1' }]);
  expect(text()).toContain('Ready in Discord');
  expect(text()).toContain('It works');
});

test('"Get a key" does not send the key', async () => {
  await open(view());
  at('open-key').click();
  expect(at('open-deepseek').type).toBe('button');
});

test('a key that is turned down keeps what was typed', async () => {
  await open(view(), { use_engine: () => { throw problem('key'); } });
  at('open-key').click();
  at('key').value = 'sk-1';
  at('key').dispatchEvent(new Event('input'));
  at('save-key').form!.dispatchEvent(new Event('submit', { cancelable: true }));
  await settle();
  expect(at('key').value).toBe('sk-1');
  expect(part('key').textContent).toContain("The API key wasn't accepted.");
});

test('a problem shows with its fix, and not under another service', async () => {
  await open(view({ keys: ['deepseek'], problem: problem('key') }, { engine: 'deepseek' }));
  expect(text()).toContain("Can't translate right now");
  button('Enter a new key')!.click();
  expect(document.activeElement!.id).toBe('key');
  expect(part('key').textContent).toContain("wasn't accepted");
  at('service-claude').click();
  expect(part('key').textContent).not.toContain("wasn't accepted");
});

test('after a sign-in that OpenAI refused, the button to sign in again is there', async () => {
  await open(view({ account: 'a@b.c', problem: problem('rejected') }, { engine: 'chatgpt' }));
  at('change').click();
  expect(part('chatgpt').textContent).toContain('Continue with ChatGPT');
});

test('an account without a plan offers another one', async () => {
  const next = await open(view(), { sign_in: () => { next(view({ saved: [{ id: 'free', email: 'free@b.c' }] })); throw problem('plan'); } });
  at('sign-in').click();
  await settle();
  expect(part('chatgpt').textContent).toContain("This ChatGPT account can't be used here.");
  expect(at('account').value).toBe('');
});

test('the plan notice waits for the first sign-in that works, and shows once', async () => {
  const signed = view({ account: 'a@b.c', saved: [{ id: 'x', email: 'a@b.c' }] }, { engine: 'chatgpt' });
  await open(view({ saved: [{ id: 'free', email: 'free@b.c' }] }), { sign_in: () => signed });
  at('sign-in').click();
  await settle();
  expect(document.querySelector('dialog')!.textContent).toContain("You're using your ChatGPT plan");
  await open(view(), { sign_in: () => signed });
  at('sign-in').click();
  await settle();
  expect(document.querySelector('dialog')).toBeNull();
});

test('a download that ends during a sign-in does not lock the window', async () => {
  const download = later<object>(), signIn = later<object>();
  const next = await open(view(), { install_local: () => download.promise, sign_in: () => signIn.promise });
  at('download').click();
  at('sign-in').click();
  const done = view({ installed: true }, { engine: 'local' });
  next(done);
  download.done(done);
  await settle();
  expect(button('Cancel')).toBeDefined();
  signIn.fail(problem('stopped'));
  await settle();
  expect(at('sign-in').disabled).toBe(false);
  expect(text()).toContain('WordTaxi now uses This PC.');
});

test('says when a download changed the translator', async () => {
  const next = await open(view({}, { engine: 'chatgpt' }));
  next(view({ installed: true }, { engine: 'local' }));
  changed();
  await settle();
  expect(text()).toContain('Ready. WordTaxi now uses This PC.');
});

/** Why the app refuses these shortcuts, for the ones used here. */
function refusal({ read, write }: any) {
  const both = [read, write];
  if (both.some((g) => g.way === 'once' && ['Ctrl', 'Shift'].includes(g.keys))) return 'onlyalone';
  if (both.some((g) => g.keys.includes('?'))) return 'shortcut';
  return read.keys === write.keys && read.way !== write.way && both.some((g) => g.way === 'once') ? 'clash' : '';
}

/** A window that is set up, and saves like the app does. */
const openHome = (settings: object = {}, more: Commands = {}) => {
  let now: any = view({}, { engine: 'local', ...settings });
  const save = ({ new: s }: any) => {
    const code = refusal(s);
    if (code) throw problem(code);
    return (now = view({}, s));
  };
  return open(now, { view: () => now, save, ...more });
};

test('records the letter on the key, wherever it is', async () => {
  await openHome();
  at('read-keys').click();
  expect(document.getElementById('spoken')!.textContent).toBe('Double-tap Ctrl or Shift, or press other keys. Esc cancels.');
  keyDown({ key: 'z', code: 'KeyW', keyCode: 90, altKey: true }); // Z on a French keyboard
  await settle();
  expect(saved()).toMatchObject([{ read: { way: 'twice', keys: 'Alt+Z' }, write: ctrl }]);
  expect(at('read-keys').textContent).toBe('Alt+Z');
});

test('records Ctrl or Shift alone, but not on the way to another key', async () => {
  await openHome();
  at('write-keys').click();
  for (let i = 0; i < 2; i++) {
    await settle();
    expect(saved()).toEqual([]); // one tap of Ctrl silences many screen readers
    keyDown({ key: 'Shift', shiftKey: true });
    key('keyup', { key: 'Shift' });
  }
  await settle();
  expect(saved().at(-1).write.keys).toBe('Shift');
  at('write-keys').click();
  keyDown({ key: 'Control', ctrlKey: true });
  keyDown({ key: 'e', code: 'KeyE', keyCode: 69, ctrlKey: true });
  key('keyup', { key: 'Control' });
  await settle();
  expect(saved().map((s) => s.write.keys)).toEqual(['Shift', 'Ctrl+E']);
});

test('records a held Ctrl only once it has been held', async () => {
  await openHome({ read: { way: 'hold', keys: 'Ctrl+E' } });
  at('read-keys').click();
  tapCtrl();
  tapCtrl();
  keyDown({ key: 'Control', ctrlKey: true });
  await settle(550);
  expect(saved()).toEqual([]); // they may still be looking for the E
  key('keyup', { key: 'Control' });
  await settle();
  expect(saved()[0].read).toEqual({ way: 'hold', keys: 'Ctrl' });
  at('read-keys').click();
  keyDown({ key: 'Control', ctrlKey: true });
  await settle(550);
  keyDown({ key: 'e', code: 'KeyE', keyCode: 69, ctrlKey: true });
  await settle();
  expect(saved()[1].read).toEqual({ way: 'hold', keys: 'Ctrl+E' });
});

test('a double-tap may take as long as in Windows', async () => {
  for (const [gap, times] of [[500, 0], [900, 1]]) {
    const now = view({ gap }, { engine: 'local', read: { way: 'twice', keys: 'Ctrl+E' } });
    await open(now, { save: () => now });
    at('read-keys').click();
    tapCtrl();
    await settle(600);
    tapCtrl();
    await settle();
    expect(saved().length).toBe(times);
    press('Escape');
  }
});

test('keys that do not fit change nothing, and it goes on asking', async () => {
  await openHome();
  pick('read-once');
  await settle();
  expect(text()).toContain('This key alone is a part of other shortcuts.');
  expect(text()).toContain('Press the keys, or Esc to cancel.');
  expect(at('read-once').checked).toBe(true);
  expect(focused()).toBe('read-keys');
  press('Escape');
  await settle();
  expect(at('read-twice').checked).toBe(true);
  expect(focused()).toBe('read-twice');
  expect(text()).not.toContain('This key alone');
});

test('the arrow keys and leaving end the recording', async () => {
  await openHome();
  pick('read-once');
  await settle();
  press('ArrowLeft');
  expect(focused()).toBe('read-twice');
  expect(text()).not.toContain('This key alone');
  pick('read-once');
  await settle();
  dispatchEvent(new Event('blur'));
  await settle(250);
  expect(at('read-twice').checked).toBe(true);
  expect(text()).not.toContain('This key alone');
  expect(saved().every((s) => s.read.way === 'once')).toBe(true);
});

test('a quick second pick wins over a late refusal', async () => {
  await openHome({}, { save: async ({ new: s }) => { await settle(5); if (refusal(s)) throw problem(refusal(s)); return view({}, s); } });
  pick('read-once');
  await settle(1);
  pick('read-hold');
  await settle(40);
  expect(at('read-hold').checked).toBe(true);
  expect(text()).not.toContain('Esc');
});

test('a late refusal does not record where they cannot see it', async () => {
  for (const leave of ['edit', 'change']) {
    await openHome({}, { save: async () => { await settle(5); throw problem('onlyalone'); } });
    pick('read-once');
    await settle(1);
    at(leave).click();
    await settle(40);
    press('F9');
    await settle();
    expect(saved(), leave).toHaveLength(1);
    expect(spoken(), leave).not.toContain('Esc');
  }
});

test('two shortcuts that clash get a way out', async () => {
  const ctrlE = { way: 'twice', keys: 'Ctrl+E' };
  await openHome({ read: ctrlE, write: ctrlE });
  pick('read-once');
  await settle();
  expect(text()).toContain('One press would act before you can double-tap the keys for “Translate what you typed”.');
  expect(spoken()).toContain('Pick other keys');
  button('Pick other keys')!.click();
  expect(text()).toContain('Press the keys, or Esc to cancel.');
  keyDown({ key: 'F8', code: 'F8', keyCode: 119 });
  await settle();
  const once = { way: 'once', keys: 'F8' };
  expect(saved().at(-1)).toMatchObject({ read: once, write: ctrlE });
  at('write-keys').click();
  keyDown({ key: 'F8', code: 'F8', keyCode: 119 });
  await settle();
  expect(text()).toContain('“Read a message” already acts on one press of these keys.');
  at('fix-it').focus();
  button('Hold them for “Read a message”')!.click();
  await settle();
  expect(saved().at(-1)).toMatchObject({ read: { way: 'hold', keys: 'F8' }, write: { way: 'twice', keys: 'F8' } });
  expect(focused()).toBe('write-keys');
});

test('each key button says what it is for', async () => {
  await openHome();
  expect(at('read-keys').getAttribute('aria-label')).toBe('Change Ctrl for “Read a message”');
  expect(at('write-keys').getAttribute('aria-label')).toBe('Change Ctrl for “Translate what you typed”');
});

test('says what decides while both are the same, and resets', async () => {
  await openHome({ read: { way: 'hold', keys: 'Ctrl' } });
  expect(text()).not.toContain('Same for both');
  at('reset').focus();
  button('Reset')!.click();
  await settle();
  expect(focused()).toBe('edit');
  expect(text()).toContain('Same for both');
  expect(button('Reset')).toBeUndefined();
});

test('shows the shortcut once if it is the same for both, and how each is changed only when asked', async () => {
  const shown = () => [...document.querySelectorAll('.press')].map((p) => p.textContent);
  await openHome();
  expect(shown()).toEqual(['Double-tapCtrl']);
  at('edit').click();
  expect([at('edit').getAttribute('aria-expanded'), at('read-keys')]).toEqual(['false', null]);
  await openHome({ read: { way: 'hold', keys: 'Shift' } });
  expect(shown()).toEqual(['HoldShift', 'Double-tapCtrl']);
});

test('a shortcut that another program has taken is there to be changed at once', async () => {
  commands = { view: () => view({ taken: ['F9'] }, { engine: 'local', write: { way: 'once', keys: 'F9' } }) };
  vi.resetModules();
  document.body.innerHTML = '<main id="settings"></main><p id="spoken" role="status"></p>';
  await import('./settings');
  expect(at('edit').getAttribute('aria-expanded')).toBe('true');
  expect(text()).toContain('Another program uses these keys.');
  expect(document.querySelector('.press.off')!.textContent).toBe('Press onceF9');
});

test('a key is only removed after a second click, on another button', async () => {
  const removed = vi.fn(() => view());
  await open(view({ keys: ['deepseek'] }, { engine: 'deepseek' }), { remove_key: removed });
  at('change').click();
  at('remove-key').click();
  expect(focused(), 'a double click does not remove it').toBe('keep-key');
  at('keep-key').click();
  expect([focused(), removed.mock.calls.length]).toEqual(['remove-key', 0]);
  at('new-key').click();
  at('keep-key').focus();
  at('keep-key').click();
  expect(focused()).toBe('new-key');
  at('remove-key').click();
  at('remove-now').focus();
  at('remove-now').click();
  await settle();
  expect(removed).toHaveBeenCalledOnce();
  expect(focused(), 'its button is gone').toBe('key');
});

test('the focus stays near what they did, also when that fails', async () => {
  const now = view({ keys: ['deepseek'] }, { engine: 'deepseek' });
  await open(now, { remove_key: () => { throw problem('save'); }, use_engine: () => ({ view: now, text: 'sí', milliseconds: 900 }) });
  at('change').click();
  at('remove-key').click();
  at('remove-now').focus();
  at('remove-now').click();
  await settle();
  expect(focused()).toBe('remove-key');
  at('new-key').click();
  at('key').value = 'sk-2';
  at('key').dispatchEvent(new Event('input'));
  at('key').form!.dispatchEvent(new Event('submit', { cancelable: true }));
  await settle();
  expect(focused(), 'the new key works').toBe('new-key');
});

test('nothing takes the focus from what they went on to', async () => {
  await openHome({}, { save: async () => { await settle(5); throw problem('onlyalone'); }, open_apps: async () => { await settle(5); return ['chrome']; }, installed_apps: () => [] });
  at('try').click();
  at('read-once').focus();
  pick('read-once');
  await settle(1);
  at('reply').focus();
  await settle(20);
  expect(focused()).toBe('reply');
  expect(text()).toContain('This key alone is a part of other shortcuts.');
  press('F9');
  await settle(20);
  expect(saved()).toHaveLength(1);
  at('add-app').focus();
  at('add-app').click();
  at('reply').focus();
  await settle(20);
  expect([focused(), at('app') !== null]).toEqual(['reply', true]);
});

test('the place in a key stays when the page is drawn again', async () => {
  await open(view());
  at('open-key').click();
  at('key').value = 'sk-123';
  at('key').dispatchEvent(new Event('input'));
  at('key').focus();
  at('key').setSelectionRange(1, 3);
  changed();
  await settle();
  expect([focused(), at('key').value, at('key').selectionStart, at('key').selectionEnd]).toEqual(['key', 'sk-123', 1, 3]);
});

test('the sample chat follows the app, and is off while new keys are chosen', async () => {
  await openHome();
  const on = () => asked.filter(([name]) => name === 'try_shortcuts').map(([, input]) => input.on);
  expect(on()).toEqual([false]); // it may still be on from before a reload
  at('try').click();
  expect(on()).toEqual([false, true]);
  events.tried({ payload: { read: true, write: true, typed: true } });
  expect(at('reply').value).toBe('dale, nos vemos a las 8');
  events.tried({ payload: { read: true, write: true, typed: true } });
  expect(at('reply').value).toBe('sure, see you at 8');
  events.tried({ payload: { read: true, write: false, typed: true } });
  expect(text()).toContain('Now point at the message first.');
  at('reply').value = 'hello there';
  at('reply').dispatchEvent(new Event('input'));
  events.tried({ payload: { read: true, write: true, typed: true } });
  expect(text()).toContain('In a chat, it swaps your words for their translation.');
  pick('write-hold');
  await settle();
  expect(text()).toContain('Then do your shortcut.');
  at('read-keys').click();
  expect(on()).toEqual([false, true, false]);
  keyDown({ key: 'Escape', code: 'Escape', keyCode: 27 });
  at('change').click();
  expect(on()).toEqual([false, true, false, true, false]);
});

test('nothing gets lost while a shortcut is recorded', async () => {
  const next = await open(view({ keys: ['deepseek'] }, { engine: 'deepseek' }));
  at('read-keys').click();
  next(view({ keys: ['deepseek'], problem: problem('credit') }, { engine: 'deepseek' }));
  changed();
  await settle();
  expect(at('read-keys').textContent).toBe('Cancel');
  keyDown({ key: 'Escape', code: 'Escape', keyCode: 27 });
  await settle();
  expect(text()).toContain('out of credit');
});

test('two quick changes are both kept', async () => {
  await open(view({}, { engine: 'local' }), { save: async ({ new: s }) => { await settle(5); return view({}, s); } });
  at('language').value = 'Hebrew';
  at('language').dispatchEvent(new Event('change'));
  at('both-true').dispatchEvent(new Event('change'));
  await settle(30);
  expect(asked.at(-1)![1].new).toMatchObject({ myLanguage: 'Hebrew', keepBoth: true });
  // Nothing else, because the bubble may have changed the rest meanwhile.
  expect(changes).toEqual([{ myLanguage: 'Hebrew' }, { keepBoth: true }]);
});

test('your language is also the language of this window', async () => {
  await open(view({ languages: ['English', 'Spanish', 'Hebrew'] }, { engine: 'local', myLanguage: null }), {
    save: ({ new: s }) => view({ languages: ['English', 'Spanish', 'Hebrew'] }, s),
  });
  const pickLanguage = async (name: string) => {
    at('language').value = name;
    at('language').dispatchEvent(new Event('change'));
    await settle(20);
  };
  expect(at('language').value, 'automatic').toBe('');
  const names = () => [...at('language').querySelectorAll('option')].map((o) => o.textContent);
  expect(names()).toEqual(['Automatic (English)', 'English', 'Español', 'עברית']);
  await pickLanguage('Spanish');
  expect(saved().at(-1).myLanguage).toBe('Spanish');
  await vi.waitFor(() => expect(text()).toContain(es.settings.languageHint));
  expect(document.documentElement.lang).toBe('es');
  // The one who writes in the sample chat then writes in another language.
  at('try').click();
  expect(document.querySelector('#sample p')!.getAttribute('lang')).toBe('en');
  await pickLanguage('');
  expect(saved().at(-1).myLanguage).toBeNull();
  await vi.waitFor(() => expect(text()).toContain('WordTaxi uses it too'));
});

test('an app can be added without opening it', async () => {
  const installed = [{ exe: 'chrome', name: 'Google Chrome' }, { exe: 'discord', name: 'Discord' }, { exe: 'gajim', name: 'Gajim' }];
  await open(view({}, { engine: 'local' }), {
    open_apps: () => ['chrome', 'discord', 'my-chat'],
    installed_apps: () => installed,
    save: ({ new: s }) => view({}, s),
  });
  at('add-app').click();
  await settle();
  const groups = [...at('app').querySelectorAll('optgroup')].map((g) => [g.label, ...[...g.children].map((o) => o.textContent)]);
  expect(groups).toEqual([['Open now', 'Google Chrome', 'My-chat'], ['Not open', 'Gajim']]);
  at('app').value = 'gajim';
  at('app').dispatchEvent(new Event('change'));
  await settle();
  expect(focused(), 'the list is gone').toBe('add-app');
  expect(saved().at(-1).apps).toEqual(['discord', 'gajim']);
  expect(text()).toContain('Ready in Discord and Gajim');
  at('remove-gajim').focus();
  at('remove-gajim').click();
  await settle();
  expect(document.activeElement!.id, 'its button is gone').toBe('add-app');
});

test('all other apps are off until you turn them on', async () => {
  await open(view({}, { engine: 'local', apps: [], everywhere: false }), { save: ({ new: s }) => view({}, s) });
  expect(at('everywhere').checked).toBe(false);
  expect(text(), 'what it means is there before').toContain("every app that isn't full screen");
  expect(text()).toContain('Add an app below to start');
  pick('everywhere');
  await settle();
  expect(saved().at(-1)).toMatchObject({ everywhere: true, apps: [] });
  expect(text()).toContain('Ready in every app');
  expect(text()).toContain("every app that isn't full screen");
});

test('it starts with Windows only if you say so, and shows what Windows does', async () => {
  let on = false;
  await openHome({}, {
    start_with_windows: async ({ on: now }) => { await settle(5); on = now; return view({ startup: on }, { engine: 'local' }); },
    starts_with_windows: () => on,
  });
  expect(at('startup').checked).toBe(false);
  at('startup').click();
  await settle(20);
  expect(at('startup').checked).toBe(true);
  at('startup').click();
  at('startup').click();
  await vi.waitFor(() => {
    expect(asked.filter(([name]) => name === 'start_with_windows').map(([, input]) => input.on)).toEqual([true, false, true]);
    expect(at('startup').checked).toBe(true);
  });
  expect(saved()).toEqual([]);

  on = false; // in the Task Manager
  const box = at('startup');
  dispatchEvent(new Event('focus'));
  await settle();
  expect(at('startup'), 'nothing else is drawn again').toBe(box);
  expect(box.checked).toBe(false);

  // The click that brings them back to the window is on the box itself, and the older answer comes last.
  const answers: ReturnType<typeof later<boolean>>[] = [];
  commands.starts_with_windows = () => { answers.push(later<boolean>()); return answers.at(-1)!.promise; };
  dispatchEvent(new Event('focus'));
  box.click();
  await settle(20);
  answers.at(-1)!.done(false); // the others are for the pages of earlier tests
  await settle();
  expect(at('startup').checked).toBe(true);
  at('startup').click();
  await settle(20);
  expect(at('startup').checked).toBe(false);

  commands.start_with_windows = async () => { throw { code: 'startup', detail: 'Access is denied.' }; };
  at('startup').click();
  await settle(20);
  expect(at('startup').checked).toBe(false);
  expect(text()).toContain("Windows didn't allow this.");
});

test('two quick clicks on the taxi leave it on', async () => {
  await openHome({}, { save: async ({ new: s }) => { await settle(5); return view({}, s); } });
  at('taxi').click();
  at('taxi').click();
  await settle(40);
  expect(saved().map((s) => s.taxi)).toEqual([false, true]);
});

const dialog = () => document.querySelector('dialog');
const off = { way: 'off', keys: 'Ctrl' };

test('a shortcut can be off, and gets its keys back', async () => {
  const shown = () => [...document.querySelectorAll('.press')].map((p) => p.textContent);
  await openHome();
  pick('read-off');
  await settle();
  expect(saved().at(-1)).toMatchObject({ read: off, write: ctrl });
  expect(shown()).toEqual(['Click the taxi', 'Double-tapCtrl']);
  expect(text()).not.toContain('Same for both');
  expect([at('read-keys'), dialog()], 'no keys to change, and the taxi is there').toEqual([null, null]);
  pick('read-hold');
  await settle();
  expect(saved().at(-1)).toMatchObject({ read: { way: 'hold', keys: 'Ctrl' } });
  pick('read-off');
  await settle();
  at('reset').click();
  await settle();
  expect(shown()).toEqual(['Double-tapCtrl']);
});

test('keys that another program has taken do not matter while they are off', async () => {
  await open(view({ taken: ['F9'] }, { engine: 'local', read: { way: 'off', keys: 'F9' }, write: { way: 'once', keys: 'F9' } }));
  expect(document.querySelectorAll('.shortcut.off').length).toBe(1);
  expect(document.querySelector('.press')!.textContent).toBe('Click the taxi');
});

test('without the taxi, turning a shortcut off asks whether to show it', async () => {
  await openHome({ taxi: false });
  at('write-off').focus();
  pick('write-off');
  await settle();
  expect(dialog()!.textContent).toContain('You can click the taxi beside it instead.');
  at('no-taxi').click();
  expect([dialog(), focused()]).toEqual([null, 'write-off']);
  expect(document.querySelectorAll('.press')[1].textContent).toBe('Off');

  pick('read-off');
  await settle();
  expect(dialog()!.textContent).toContain('Both shortcuts are off');
  expect(text()).toContain('The shortcuts and the taxi are off');
  expect(at('try'), 'nothing to try').toBeNull();
  at('show-taxi').click();
  await settle();
  expect(dialog()).toBeNull();
  expect(saved().at(-1)).toMatchObject({ taxi: true, read: off, write: off });
  expect(at('taxi').checked).toBe(true);
  expect(text()).toContain('Ready in Discord');
});

test('with a shortcut off, turning the taxi off asks too, but not if it is on again', async () => {
  await openHome({ read: off });
  at('taxi').click();
  await settle();
  expect(dialog()!.textContent).toContain('In Discord, you can click the taxi beside the message instead.');
  at('show-taxi').click();
  await settle();
  at('taxi').click();
  at('taxi').click();
  await settle();
  expect([dialog(), at('taxi').checked]).toEqual([null, true]);

  await openHome();
  at('taxi').click();
  await settle();
  expect(dialog(), 'both shortcuts work').toBeNull();
});

test('without a shortcut it only works in the apps on the list', async () => {
  await openHome({ read: off, write: off, apps: [], everywhere: true });
  expect(text()).toContain('Add an app below to start');
  await openHome({ read: off, write: off, apps: ['slack'], everywhere: true });
  expect(text()).toContain('Ready in Slack');
  const shown = [...document.querySelectorAll('.press')].map((p) => p.textContent);
  expect(shown, 'the taxi knows only the messages of Discord').toEqual(['Off', 'Click the taxi']);
});

test('the first page names the shortcut that is set', async () => {
  await open(view({}, { write: { way: 'off', keys: 'F8' } }));
  expect(text()).toContain('It translates your chats when you double-tap Ctrl.');
  await open(view({}, { read: off, write: off }));
  expect(document.querySelector('header')!.textContent).toBe('Set up WordTaxi');
  await open(view());
  expect(text()).toContain('It translates your chats when you double-tap Ctrl.');
  await open(view({}, { read: { way: 'hold', keys: 'F8' } }));
  expect(text()).toContain('It translates your chats with your own shortcuts.');
});

test('trying again says how it went', async () => {
  let works = false;
  const broken = view({ keys: ['deepseek'], problem: problem('key') }, { engine: 'deepseek' });
  await open(broken, {
    use_engine: () => {
      if (!works) throw problem('key');
      return { view: { ...broken, problem: null }, text: 'sí', milliseconds: 900 };
    },
  });
  at('again').click();
  await settle();
  expect(text()).toContain("It still doesn't work.");
  works = true;
  at('again').click();
  await settle();
  expect(text()).toContain('It works');
});
