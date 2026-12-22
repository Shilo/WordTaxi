// @vitest-environment happy-dom
import { beforeEach, expect, test, vi } from 'vitest';

type Commands = Record<string, (input: any) => unknown>;
let commands: Commands;
let changed: () => void;
const asked: [string, any][] = [];

vi.mock('@tauri-apps/api/core', () => ({
  invoke: async (name: string, input: unknown) => {
    asked.push([name, input]);
    return structuredClone(await commands[name]?.(input));
  },
}));
vi.mock('@tauri-apps/api/event', () => ({ listen: async (_: string, heard: () => void) => { changed = heard; } }));

const models = { deepseek: [{ id: 'flash', name: 'Flash' }, { id: 'pro', name: 'V4 Pro' }], claude: [{ id: 'opus', name: 'Opus' }], opencode: [] };
const view = (more: object = {}, settings: object = {}) => ({
  settings: { myLanguage: 'English', readShortcut: 'Alt+W', writeShortcut: 'Alt+T', keepBoth: false, engine: null, models: {}, apps: ['discord'], ...settings },
  languages: ['English', 'Hebrew'], models, keys: [], account: null, saved: [], plans: [], installed: false,
  downloading: null, installFailure: null, taken: [], problem: null, ...more,
});
const problem = (code: string) => ({ code, detail: '' });

/** Opens the page with these answers from the app. */
async function open(now: object, more: Commands = {}) {
  let current = now;
  commands = { view: () => current, chatgpt_models: () => [{ id: 'luna', name: 'Luna' }], local_progress: () => null, ...more };
  vi.resetModules();
  asked.length = 0;
  document.body.innerHTML = '<main id="settings"></main><p id="spoken" role="status"></p>';
  await import('./settings');
  return (next: object) => { current = next; };
}
const settle = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));
const text = () => document.getElementById('settings')!.textContent!;
const at = (id: string) => document.getElementById(id) as HTMLButtonElement & HTMLInputElement;
const button = (name: string) => [...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === name);
const part = (id: string) => document.querySelector(`[aria-labelledby="${id}-name"]`)!;
const keyDown = (init: object) => dispatchEvent(Object.assign(new KeyboardEvent('keydown', { cancelable: true }), init));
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
  expect(asked.map(([name]) => name)).toEqual(['view', 'chatgpt_models']);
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

test('records the letter on the key, wherever it is', async () => {
  await open(view({}, { engine: 'local' }), { save: ({ new: s }) => view({}, s) });
  at('readShortcut').click();
  expect(document.getElementById('spoken')!.textContent).toContain('Press the new keys');
  keyDown({ key: 'z', code: 'KeyW', keyCode: 90, altKey: true }); // Z on a French keyboard
  await settle();
  expect(asked.at(-1)![1].new.readShortcut).toBe('Alt+Z');
});

test('nothing gets lost while a shortcut is recorded', async () => {
  const next = await open(view({ keys: ['deepseek'] }, { engine: 'deepseek' }));
  at('readShortcut').click();
  next(view({ keys: ['deepseek'], problem: problem('credit') }, { engine: 'deepseek' }));
  changed();
  await settle();
  expect(at('readShortcut').textContent).toBe('Cancel');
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
