import { invoke } from '@tauri-apps/api/core';
import { h, keys } from './dom';
import { plainText, type Failure } from './text';

type Engine = 'chatgpt' | 'deepseek' | 'claude' | 'opencode' | 'local';
type Service = 'deepseek' | 'claude' | 'opencode';
interface Model { id: string; name: string }
interface Settings {
  myLanguage: string;
  readShortcut: string;
  writeShortcut: string;
  keepBoth: boolean;
  engine: Engine | null;
  models: Partial<Record<Engine, string>>;
  apps: string[];
}
interface View {
  settings: Settings;
  languages: string[];
  models: Record<Service, Model[]>;
  keys: Service[];
  account: string | null;
  saved: { id: string; email: string | null }[];
  plans: Model[];
  installed: boolean;
  downloading: number | null;
  taken: string[];
}

const services: Record<Service, { name: string; note: string }> = {
  deepseek: { name: 'DeepSeek', note: 'Pay as you go.' },
  claude: {
    name: 'Claude',
    note: "Pay as you go. Anthropic doesn't let other apps use a Claude subscription.",
  },
  opencode: {
    name: 'OpenCode',
    note: "Uses your OpenCode credit. The Go subscription and OpenCode's free models don't work here.",
  },
};
const isService = (engine: Engine | null): engine is Service => engine !== null && engine in services;

const page = document.getElementById('settings')!;
let view: View;
let plans: Model[] = [];
/** What is going on or went wrong, shown in the engine's card. */
let status: { text: string; bad?: boolean; detail?: string } | null = null;
let busy = '';
/** The ChatGPT account to sign in with. Empty means one that hasn't been used here. */
let chosen: string | null = null;

const say = (text: string) => {
  status = text ? { text } : null;
  draw();
};

function fail(error: unknown) {
  const { code, detail } = error as Failure;
  status = { text: plainText(code), bad: true, detail: code ? detail : String(error) };
  draw();
}

const statusLines = () => status
  ? [h('p', { class: status.bad ? 'status bad' : 'status', role: 'status' }, status.text,
      status.detail ? h('small', {}, `Details: ${status.detail}`) : false)]
  : [];

/** Runs a command and shows its failure instead of losing it. */
async function run(command: string, input: Record<string, unknown> = {}, label = ''): Promise<boolean> {
  busy = label;
  say(label);
  try {
    const answer = await invoke<View | null>(command, input);
    if (answer) view = answer;
    if (answer?.plans.length) plans = answer.plans;
    busy = '';
    say('');
    return true;
  } catch (error) {
    busy = '';
    // It may have failed halfway: signed out here, for example, but not at OpenAI.
    view = await invoke<View>('view');
    if ((error as Failure).code === 'stopped') say('');
    else fail(error);
    return false;
  }
}

const save = (change: Partial<Settings>) => run('save', { new: { ...view.settings, chats: {}, ...change } });

function select(options: [string, string][], value: string, pick: (value: string) => void, label: string) {
  const list = h(
    'select',
    { 'aria-label': label, onchange: () => pick(list.value) },
    ...options.map(([id, name]) => h('option', { value: id }, name)),
  );
  list.value = value;
  return list;
}

const link = (name: string, text: string) =>
  h('button', { class: 'link', onclick: () => invoke('open_page', { page: name }) }, text);
const button = (text: string, onclick: () => void, main = false) =>
  h('button', { class: main ? 'main' : 'plain', disabled: busy !== '', onclick }, text);

function modelPicker(engine: Engine, models: Model[]) {
  const value = view.settings.models[engine] ?? models[0]?.id ?? '';
  return h('label', { class: 'row' }, 'Model',
    select(models.map((m) => [m.id, m.name]), value, (id) => save({ models: { ...view.settings.models, [engine]: id } }), 'Model'));
}

// ---- Translate with ----

async function signIn(saved: string) {
  if (!(await run('sign_in', { saved: saved || null }, 'Finish signing in in your browser…'))) return;
  chosen = null;
  const done = h('dialog', { 'aria-labelledby': 'plan-title' },
    h('h2', { id: 'plan-title' }, "You're using your ChatGPT plan"),
    h('p', {}, "Translations count toward your plan's usage. You can see and limit it in ChatGPT's settings."),
    h('div', { class: 'row' },
      h('button', { class: 'main', onclick: () => done.close() }, 'Got it'),
      link('usage', 'Manage usage')));
  done.addEventListener('close', () => done.remove());
  document.body.append(done);
  done.showModal();
}

function chatgpt() {
  if (busy) return [cancel('stop_sign_in')];
  if (view.account === null) {
    const saved = view.saved.map((a): [string, string] => [a.id, a.email ?? 'The account you used before']);
    const id = chosen ?? saved[0]?.[0] ?? '';
    return [h('div', { class: 'row' },
      saved.length > 0 && select([...saved, ['', 'Another account']], id, (value) => { chosen = value; draw(); }, 'ChatGPT account'),
      h('button', { class: 'black', onclick: () => signIn(id) }, 'Continue with ChatGPT'))];
  }
  return [
    h('div', { class: 'row' },
      h('span', {}, view.account ? `Using the ChatGPT plan of ${view.account}` : 'Using ChatGPT plan'),
      link('usage', 'Manage usage'),
      h('button', { class: 'link', onclick: () => run('sign_out') }, 'Sign out')),
    plans.length > 0 && modelPicker('chatgpt', plans),
    test(),
  ];
}

const cancel = (command: string) =>
  h('div', { class: 'row' }, h('button', { class: 'plain', onclick: () => invoke(command) }, 'Cancel'));

function test() {
  return h('div', { class: 'row' }, button('Test', async () => {
    busy = 'Testing…';
    say(busy);
    try {
      const { text, milliseconds } = await invoke<{ text: string; milliseconds: number }>('try_engine');
      busy = '';
      say(`It works: “${text}” in ${(milliseconds / 1000).toFixed(1)} s`);
    } catch (error) {
      busy = '';
      fail(error);
    }
  }));
}

function apiKey(engine: Service) {
  const saved = view.keys.includes(engine);
  const input = h('input', {
    type: 'password', autocomplete: 'off', spellcheck: 'false', 'aria-label': `${services[engine].name} API key`,
    placeholder: saved ? 'Saved. Paste a new key to replace it' : 'Paste your API key',
  });
  const store = async (event: Event) => {
    event.preventDefault();
    if (input.value.trim()) await run('set_key', { engine, key: input.value });
  };
  return [
    h('div', { class: 'row' },
      select(Object.entries(services).map(([id, s]) => [id, s.name]), engine, (id) => save({ engine: id as Engine }), 'Service'),
      link(engine, 'Get a key')),
    h('p', { class: 'small' }, services[engine].note),
    h('form', { class: 'row', onsubmit: store }, input, h('button', { class: saved ? 'plain' : 'main' }, 'Save')),
    saved && modelPicker(engine, view.models[engine]),
    saved && h('div', { class: 'row' }, ...test().childNodes,
      h('button', { class: 'link', onclick: () => run('set_key', { engine, key: '' }) }, 'Remove key')),
  ];
}

function local() {
  if (view.downloading !== null) {
    return [
      h('progress', { max: 100, value: view.downloading, 'aria-label': 'Download' }),
      cancel('stop_install'),
    ];
  }
  if (view.installed) return [test()];
  return [h('div', { class: 'row' }, button('Download (1.4 GB)', () => {
    void run('install_local');
    void watchDownload();
  }, true))];
}

async function watchDownload() {
  for (;;) {
    await new Promise((resolve) => setTimeout(resolve, 500));
    const now = await invoke<number | null>('local_progress');
    if (now === null) break;
    const first = view.downloading === null;
    view.downloading = now;
    const bar = page.querySelector('progress');
    if (first || !bar) draw();
    else bar.value = now;
  }
  view.downloading = null;
  draw();
}

function engines() {
  const { engine } = view.settings;
  const card = (picked: boolean, value: Engine, title: string, note: string, details: () => (Node | false)[]) =>
    h('div', { class: picked ? 'card picked' : 'card' },
      h('label', {},
        h('input', { type: 'radio', name: 'engine', checked: picked, disabled: busy !== '', onchange: () => save({ engine: value }) }),
        h('span', {}, h('b', {}, title), h('small', {}, note))),
      picked && h('div', { class: 'details' }, ...details(), ...statusLines()));
  const service = isService(engine) ? engine : view.keys[0] ?? 'deepseek';
  return h('section', {},
    h('h2', {}, 'Translate with'),
    card(engine === 'chatgpt', 'chatgpt', 'My ChatGPT plan', "Needs Plus or Pro. Uses your plan's allowance. Good with slang.", chatgpt),
    card(isService(engine), service, 'An API key', 'DeepSeek, Claude or OpenCode.', () => apiKey(service)),
    card(engine === 'local', 'local', 'This PC', 'Free and private. Uses 2 GB of memory. Weaker with slang.', local));
}

// ---- The rest ----

function shortcut(name: 'readShortcut' | 'writeShortcut', label: string) {
  const value = view.settings[name];
  const key = h('button', {
    class: 'plain', 'aria-label': `${label}: ${value}. Change`,
    onclick: () => {
      key.replaceChildren('Press the new keys');
      const listen = (e: KeyboardEvent) => {
        if (['Alt', 'Control', 'Shift', 'Meta'].includes(e.key)) return;
        e.preventDefault();
        stop();
        if (e.key === 'Escape') return draw();
        const letter = /^(?:Key|Digit)([A-Z0-9])$/.exec(e.code)?.[1] ?? (/^F\d+$/.test(e.code) ? e.code : '');
        const parts = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', letter];
        void save({ [name]: parts.filter(Boolean).join('+') });
      };
      const stop = () => {
        removeEventListener('keydown', listen, true);
        key.removeEventListener('blur', giveUp);
      };
      const giveUp = () => { stop(); draw(); };
      addEventListener('keydown', listen, true);
      key.addEventListener('blur', giveUp);
    },
  }, keys(value));
  return h('div', { class: 'field' }, h('span', {}, label), key,
    view.taken.includes(value) && h('small', { class: 'bad' }, 'Another program uses this. Pick another.'));
}

function mode(both: boolean, text: string) {
  return h('label', {},
    h('input', { type: 'radio', name: 'mode', checked: view.settings.keepBoth === both, onchange: () => save({ keepBoth: both }) }),
    h('span', {}, text));
}

const appNames: Record<string, string> = { 'whatsapp.root': 'WhatsApp', 'ms-teams': 'Teams', msedge: 'Edge' };
const appName = (exe: string) => appNames[exe] ?? exe[0].toUpperCase() + exe.slice(1);

function apps() {
  const { apps } = view.settings;
  const add = h('button', {
    class: 'link',
    onclick: async () => {
      const open = (await invoke<string[]>('open_apps')).filter((a) => !apps.includes(a));
      add.replaceWith(select([['', 'Pick an open app'], ...open.map((a) => [a, appName(a)] as [string, string])], '',
        (exe) => exe && save({ apps: [...apps, exe] }), 'Open apps'));
    },
  }, 'Add an app');
  return h('div', { class: 'field' }, h('span', {}, 'Works in'),
    h('div', { class: 'chips' },
      ...apps.map((a) => h('span', { class: 'chip' }, appName(a),
        h('button', { 'aria-label': `Remove ${appName(a)}`, onclick: () => save({ apps: apps.filter((x) => x !== a) }) }, '×'))),
      add),
    h('small', {}, 'Works best in Discord. If an app hides its text from Windows, as Gajim does, I use your clipboard for a moment.'));
}

function draw() {
  const s = view.settings;
  const scroll = document.scrollingElement!.scrollTop;
  page.replaceChildren(
    h('ul', { class: 'how' },
      h('li', {}, keys(s.readShortcut), h('span', {}, 'Point at a message to read it in your language')),
      h('li', {}, keys(s.writeShortcut), h('span', {}, 'Translate what you typed. Press again to get your text back'))),
    engines(),
    h('section', {},
      h('h2', {}, 'Settings'),
      h('div', { class: 'field' }, h('span', {}, 'My language'),
        select(view.languages.map((l) => [l, l]), s.myLanguage, (l) => save({ myLanguage: l }), 'My language')),
      shortcut('readShortcut', 'Read theirs'),
      shortcut('writeShortcut', 'Translate mine'),
      h('div', { class: 'field' }, h('span', {}, 'Put the translation'),
        h('div', { class: 'choices' }, mode(false, 'In place of my text'), mode(true, 'Under my text, so both are sent'))),
      apps()),
    ...(s.engine ? [] : statusLines()));
  document.scrollingElement!.scrollTop = scroll;
}

view = await invoke<View>('view');
draw();
if (view.downloading !== null) void watchDownload();
if (view.account !== null) {
  try {
    plans = await invoke<Model[]>('chatgpt_models');
    draw();
  } catch (error) {
    fail(error);
  }
}
