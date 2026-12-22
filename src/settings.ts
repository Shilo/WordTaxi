import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import taxi from '../src-tauri/icons/icon.svg';
import { apart, h, icon, keys, type Gesture, type Way } from './dom';
import { plainText, type Failure } from './text';

type Engine = 'chatgpt' | 'local' | Service;
type Service = 'deepseek' | 'claude' | 'opencode';
type Job = 'read' | 'write';
interface Model { id: string; name: string }
interface Settings {
  myLanguage: string;
  read: Gesture;
  write: Gesture;
  taxi: boolean;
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
  installFailure: Failure | null;
  taken: string[];
  problem: Failure | null;
}
interface Tried { view: View; text: string; milliseconds: number }
type Content = Parameters<typeof h>[2];

const services: Record<Service, { name: string; note: string }> = {
  deepseek: { name: 'DeepSeek', note: 'You pay DeepSeek for what you use.' },
  claude: {
    name: 'Claude',
    note: "You pay Anthropic for what you use. It doesn't let other apps use a Claude subscription.",
  },
  opencode: {
    name: 'OpenCode',
    note: "Uses your OpenCode credit. The Go subscription and OpenCode's free models don't work here.",
  },
};
const isService = (engine: Engine | null): engine is Service => engine !== null && engine in services;
const nameOf = (engine: Engine) =>
  isService(engine) ? services[engine].name : engine === 'chatgpt' ? 'ChatGPT' : 'This PC';

const page = document.getElementById('settings')!;
/** For screen readers: it stays when the page is drawn again. */
const spoken = document.getElementById('spoken')!;
let view: View;
let plans: Model[] = [];
/** The user pressed Change, to look at the other translators. */
let choosing = false;
/** The service shown under "API key", or null while that is closed. */
let service: Service | null = null;
/** A new key for the service, not saved yet. Null while there is no box for it. */
let typed: string | null = null;
/** The ChatGPT account to sign in with. Empty means one that hasn't been used here. */
let chosen: string | null = null;
/** The job that is getting new keys, and how they will be used. Nothing changes until they fit. */
let listening: { job: Job; way: Way } | null = null;
/** The user opened the sample chat, to try the shortcuts in this window. */
let trying = false;
let installing = false;
/** A command that is running, and how to stop it. */
let busy: { at: string; text: string; stop?: string } | null = null;
/** What went well or wrong, shown where it happened. */
let message: { at: string; what: string; todo?: string; detail?: string; bad?: boolean; fix?: { text: string; act: () => void } } | null = null;
/** Counts the answers that show everything, so that a late one never replaces a newer one. */
let round = 0;
/** Something changed while the page couldn't be drawn again. */
let stale = false;

/** Asks the app for everything there is to show. */
async function refresh() {
  stale = busy !== null || listening !== null;
  if (stale) return;
  const mine = ++round;
  const now = await invoke<View>('view');
  if (mine !== round) return;
  stale = busy !== null || listening !== null;
  if (stale) return;
  const { engine } = now.settings;
  if (engine && engine !== view.settings.engine) switched(engine);
  view = now;
  draw();
}

/** Another translator is in use, though nobody pressed its button just now: a download finished. */
function switched(engine: Engine) {
  if (typed === null && !busy) goHome();
  else choosing = true; // they are in the middle of setting up another one
  message = { at: choosing ? 'local' : 'translator', what: `Ready. WordTaxi now uses ${nameOf(engine)}.` };
}

function fail(at: string, error: unknown) {
  const { code, detail } = error as Failure;
  const [what, todo] = plainText(code);
  if (code === 'plan') chosen = ''; // this account can't be used, so offer another
  message = { at, what, todo, detail: code ? detail : String(error), bad: true };
}

/** Runs a command, and shows at `at` that it is running and why it failed. */
async function run<T>(at: string, command: string, input = {}, text = '', stop?: string, failed?: (why: Failure) => void): Promise<T | undefined> {
  busy = { at, text, stop };
  message = null;
  round++;
  const from = document.activeElement?.id ?? '';
  if (text) draw(); // most commands are done before anyone could see it
  if (stop) document.getElementById('stop')?.focus();
  try {
    return await invoke<T>(command, input);
  } catch (error) {
    // It may have failed halfway: signed out here, for example, but not at OpenAI.
    view = await invoke<View>('view');
    if ((error as Failure).code !== 'stopped') fail(at, error);
    failed?.(error as Failure);
  } finally {
    busy = null;
    if (stop) focusLater('stop', from);
    draw();
    if (stale) void refresh();
  }
}

/** The button at `now` goes away, so the focus goes back to the one that was pressed. */
function focusLater(now: string, then: string) {
  const focused = document.activeElement as HTMLElement | null;
  if (focused?.id !== now) return;
  focused.blur();
  waiting = then;
}

/** For commands that answer with everything there is to show. */
async function change(at: string, command: string, input = {}, text = '', stop?: string, failed?: (why: Failure) => void): Promise<boolean> {
  const answer = await run<View>(at, command, input, text, stop, failed);
  if (answer) {
    view = answer;
    if (answer.plans.length) plans = answer.plans;
    draw();
  }
  return !!answer;
}

/** One after the other, because each sends all settings. */
let saving = Promise.resolve(true);
const save = (at: string, new_: Partial<Settings>, failed?: (why: Failure) => void) =>
  (saving = saving.then(() => change(at, 'save', { new: { ...view.settings, chats: {}, ...new_ } }, '', undefined, failed)));

// ---- Small parts ----

const button = (id: string, text: Content, onclick: () => void, look = 'plain', label?: string) =>
  h('button', { id, class: look, disabled: busy !== null, 'aria-label': label, onclick }, text);

const link = (id: string, text: string, onclick: () => void) =>
  h('button', { id, class: 'link', disabled: busy !== null, onclick }, text);

/** Opens a page in the browser. */
const web = (name: string, text: string) =>
  h('button', { id: `open-${name}`, class: 'link', onclick: () => invoke('open_page', { page: name }) }, text, icon('out'));

function select(id: string, options: [string, string][], value: string, pick: (value: string) => void, label: string, left?: () => void) {
  const list = h(
    'select',
    { id, 'aria-label': label, disabled: busy !== null, onchange: () => pick(list.value), onblur: () => drawing || left?.() },
    ...options.map(([v, name]) => h('option', { value: v }, name)),
  );
  list.value = value;
  return list;
}

const details = (detail?: string) =>
  detail ? h('details', {}, h('summary', {}, 'Details'), h('p', {}, detail)) : false;

/** What is going on at this place, or how it ended. */
function news(at: string): Content[] {
  if (busy?.at === at && busy.text) {
    return [h('div', { class: 'news' }, h('p', {}, busy.text),
      busy.stop && h('button', { id: 'stop', class: 'plain', onclick: () => invoke(busy!.stop!) }, 'Cancel'))];
  }
  if (message?.at !== at) return [];
  const { what, todo, detail, bad, fix } = message;
  return [h('div', { class: 'news' }, icon(bad ? 'alert' : 'tick'),
    h('div', {}, h('p', {}, what, todo && ` ${todo}`), details(detail)),
    fix && button('fix-it', fix.text, fix.act))];
}

const languagePicker = () =>
  select('language', view.languages.map((l) => [l, l]), view.settings.myLanguage,
    (l) => save('language', { myLanguage: l }), 'Your language');

const modelsOf = (engine: Engine) => (engine === 'chatgpt' ? plans : isService(engine) ? view.models[engine] : []);
const modelOf = (engine: Engine) =>
  modelsOf(engine).find((m) => m.id === view.settings.models[engine]) ?? modelsOf(engine)[0];

// ---- Setting up a translator ----

/** Tries a translator. If it works, it is the one in use from then on. */
async function use(at: string, engine: Engine, key?: string) {
  const before = view.settings.engine;
  const tried = await run<Tried>(at, 'use_engine', { engine, key: key ?? null }, `Testing ${nameOf(engine)}…`);
  if (!tried) return;
  view = tried.view;
  typed = null;
  if (engine !== before) goHome();
  const works = `It works: “${apart(tried.text)}” in ${(tried.milliseconds / 1000).toFixed(1)} s`;
  message = { at: engine === before && at !== 'problem' ? at : 'translator', what: works };
  draw();
}

function goHome() {
  choosing = false;
  service = null;
  typed = null;
  message = null;
  trying = false;
}

/** Shows the translators, and maybe the box for a new key of the one in use. */
function choose(newKey = false) {
  const { engine } = view.settings;
  choosing = true;
  trying = false;
  message = null;
  service = isService(engine) ? engine : null;
  typed = newKey ? '' : null;
  draw();
  if (newKey) document.getElementById('key')?.focus();
}

const savedAccount = () => chosen ?? view.saved[0]?.id ?? '';

async function signIn() {
  choosing = true;
  const done = await change('chatgpt', 'sign_in', { saved: savedAccount() || null }, 'Finish signing in in your browser…', 'stop_sign_in');
  if (!done) return;
  chosen = null;
  goHome();
  draw();
  // OpenAI asks for this after the first sign-in that works.
  if (localStorage.getItem('plan-notice')) return;
  localStorage.setItem('plan-notice', 'shown');
  const notice = h('dialog', { 'aria-labelledby': 'plan-title' },
    h('h2', { id: 'plan-title' }, "You're using your ChatGPT plan"),
    h('p', {}, "Translations count toward your plan's usage. You can see and limit it in ChatGPT's settings."),
    h('div', { class: 'line' }, h('button', { class: 'main', onclick: () => notice.close() }, 'Got it'), web('usage', 'Manage usage')));
  notice.addEventListener('close', () => notice.remove());
  document.body.append(notice);
  notice.showModal();
}

async function install() {
  choosing = true;
  installing = true;
  message = null;
  view.downloading = 0;
  view.installFailure = null;
  draw();
  document.getElementById('stop-download')?.focus();
  void watchDownload();
  try {
    view = await invoke<View>('install_local');
    if (view.settings.engine === 'local') switched('local');
  } catch {
    view = await invoke<View>('view'); // says why
  }
  round++;
  installing = false;
  focusLater('stop-download', 'download');
  draw();
}

async function watchDownload() {
  for (;;) {
    await new Promise((resolve) => setTimeout(resolve, 500));
    const now = await invoke<number | null>('local_progress');
    view.downloading = now;
    const bar = page.querySelector('progress');
    if (now === null) break;
    if (bar) bar.value = now;
  }
  draw();
}

function choice(engine: Engine, title: string, first: string, note: string, action: Content, ...more: Content[]) {
  const id = isService(engine) ? 'key' : engine;
  const used = view.settings.engine === engine;
  const looksElsewhere = isService(engine) && service !== null && service !== engine;
  const known = used && view.problem && !looksElsewhere ? view.problem : engine === 'local' ? view.installFailure : null;
  const problem = message?.at !== id && busy?.at !== id && known;
  return h('section', { class: 'choice', 'aria-labelledby': `${id}-name` },
    h('div', { class: 'head' },
      h('div', {},
        h('h3', { id: `${id}-name` }, title, used && h('span', { class: 'used' }, icon('tick'), 'In use')),
        h('p', {}, first),
        h('p', { class: 'soft' }, note)),
      action),
    ...more,
    ...(problem ? [h('div', { class: 'news' }, icon('alert'), h('div', {}, h('p', {}, plainText(problem.code).join(' ')), details(problem.detail)))] : news(id)));
}

/** The model and what else there is for a translator that is ready. */
function ready(at: string, engine: Engine, ...links: Content[]) {
  const used = view.settings.engine === engine;
  const models = modelsOf(engine);
  return h('div', { class: 'line' },
    models.length > 0 && h('label', { class: 'line' }, 'Model',
      select(`${at}-model`, models.map((m) => [m.id, m.name]), modelOf(engine).id,
        (id) => save(at, { models: { ...view.settings.models, [engine]: id } }), 'Model')),
    used ? button(`${at}-test`, 'Test', () => use(at, engine)) : button(`${at}-use`, `Use ${nameOf(engine)}`, () => use(at, engine), 'main'),
    ...links);
}

function chatgpt() {
  const refused = view.settings.engine === 'chatgpt' && ['signin', 'rejected', 'declined'].includes(view.problem?.code ?? '');
  const signedIn = view.account !== null && !refused;
  const waiting = busy?.at === 'chatgpt';
  const accounts = view.saved.map((a): [string, string] => [a.id, a.email ?? 'The account you used before']);
  return choice('chatgpt', 'ChatGPT',
    signedIn ? `Your plan${view.account && `, ${view.account}`}` : 'Needs a Plus or Pro plan',
    "Good with slang. Counts toward your plan's usage. Your messages go to OpenAI.",
    !signedIn && !waiting && button('sign-in', 'Continue with ChatGPT', signIn, 'black'),
    !signedIn && !waiting && accounts.length > 0 && h('label', { class: 'line' }, 'Account',
      select('account', [...accounts, ['', 'Another account']], savedAccount(), (value) => { chosen = value; }, 'ChatGPT account')),
    signedIn && ready('chatgpt', 'chatgpt', web('usage', 'Manage usage'),
      link('sign-out', 'Sign out', () => change('chatgpt', 'sign_out', {}, 'Signing out…'))));
}

function local() {
  const loading = view.downloading !== null;
  const starting = installing && !loading;
  return choice('local', 'This PC', 'Free, no account',
    'Weaker with slang. Your messages stay on this PC. Needs 2 GB of memory.',
    !view.installed && !loading && !starting && button('download', 'Download (1.4 GB)', install, view.settings.engine || service ? 'plain' : 'main'),
    loading && h('div', { class: 'loading' },
      h('progress', { max: 100, value: view.downloading, 'aria-label': 'Download' }),
      h('div', { class: 'line' }, h('p', { class: 'soft' }, 'Downloading. You can close this window.'),
        h('button', { id: 'stop-download', class: 'plain', onclick: () => invoke('stop_install') }, 'Cancel'))),
    starting && h('p', { class: 'soft' }, 'Starting it for the first time…'),
    view.installed && !loading && !starting && ready('local', 'local'));
}

function apiKey() {
  const { engine } = view.settings;
  const used = isService(engine) ? engine : null;
  const about = ['For DeepSeek, Claude or OpenCode. Your messages go to the one you pick.', 'You pay for what you use'];
  if (!service && !used) {
    const open = () => {
      service = view.keys[0] ?? 'deepseek';
      draw();
      document.getElementById('key')?.focus();
    };
    return choice('deepseek', 'API key', about[1], about[0], button('open-key', view.keys.length ? 'Show' : 'Enter a key', open));
  }
  const now = service ?? used!;
  const { name, note } = services[now];
  const saved = view.keys.includes(now);
  const pick = (id: Service) => { service = id; typed = null; message = null; draw(); };
  const box = () => {
    const input = h('input', {
      id: 'key', type: 'password', autocomplete: 'off', spellcheck: 'false', 'aria-label': `${name} API key`,
      placeholder: 'Paste it here', disabled: busy !== null, value: typed ?? '', oninput: () => { typed = input.value; },
    });
    const store = (event: Event) => {
      event.preventDefault();
      if (input.value.trim()) void use('key', now, input.value);
      else input.focus();
    };
    return h('form', { onsubmit: store },
      h('div', { class: 'line apart' }, h('label', { for: 'key' }, `Your ${name} key`), web(now, 'Get a key')),
      h('div', { class: 'line' }, input,
        h('button', { id: 'save-key', type: 'submit', class: 'main', disabled: busy !== null }, used === now ? 'Save' : `Use ${name}`),
        saved && link('keep-key', 'Cancel', () => { typed = null; message = null; draw(); })));
  };
  return choice(used ?? now, 'API key', about[1], about[0], false,
    h('div', { class: 'services', role: 'radiogroup', 'aria-label': 'Service' },
      ...(Object.keys(services) as Service[]).map((id) => h('label', {},
        h('input', { id: `service-${id}`, type: 'radio', name: 'service', checked: id === now, disabled: busy !== null, onchange: () => pick(id) }),
        h('span', {}, services[id].name, id === used && icon('tick'))))),
    h('p', { class: 'soft' }, note),
    saved && typed === null
      ? ready('key', now, link('new-key', 'Replace key', () => { typed = ''; draw(); document.getElementById('key')?.focus(); }),
        link('remove-key', 'Remove key', () => change('key', 'remove_key', { engine: now })))
      : box());
}

function translators() {
  const { engine } = view.settings;
  const list = h('div', { class: 'choices' }, local(), chatgpt(), apiKey());
  if (engine) {
    return [
      h('header', {},
        button('back', icon('back'), () => { goHome(); draw(); }, 'plain back', 'Back'),
        h('div', {}, h('h1', { tabindex: -1 }, 'Change translator'),
          h('p', { class: 'soft' }, view.problem ? 'Choose another one, or fix the one in use.' : `${nameOf(engine)} stays in use until another one works.`))),
      list,
    ];
  }
  return [
    h('header', {}, h('img', { src: taxi, alt: '' }),
      h('div', {}, h('h1', { tabindex: -1 }, 'Set up WordTaxi'), h('p', { class: 'soft' }, 'It translates your chats when you double-tap Ctrl.'))),
    h('section', {}, h('h2', {}, 'Which language do you read?'), languagePicker(), ...news('language')),
    h('section', {}, h('h2', {}, 'Choose a translator'), list),
    h('p', { class: 'soft' }, 'WordTaxi reads a message only when you ask for it. It never sends one for you.'),
  ];
}

// ---- Once it is set up ----

/** Why the translator in use doesn't work, with the button that fixes it. */
function trouble({ code, detail }: Failure) {
  const { engine } = view.settings;
  const [what, todo] = plainText(code);
  const tried = message?.at === 'problem' && message.bad && message.what === what;
  const again = button('again', 'Try again', () => use('problem', engine!));
  const other = (look = 'plain') => button('fix', 'Change translator', () => choose(), look);
  const fixes: Record<string, () => Content[]> = {
    signin: () => [button('fix', 'Continue with ChatGPT', signIn, 'black')],
    nokey: () => [button('fix', 'Add a key', () => choose(true), 'main')],
    key: () => [button('fix', 'Enter a new key', () => choose(true), 'main'), again],
    model: () => [button('fix', 'Pick another model', () => choose(), 'main'), again],
    download: () => [button('fix', 'Download (1.4 GB)', install, 'main'), other()],
    plan: () => [other('main')],
    planlimit: () => [h('button', { id: 'open-usage', class: 'main', onclick: () => invoke('open_page', { page: 'usage' }) }, 'Manage usage'), other(), again],
  };
  fixes.rejected = fixes.declined = fixes.signin;
  return h('section', { class: 'trouble', 'aria-label': 'Problem' }, icon('alert'),
    h('div', {}, h('h2', {}, what), todo && h('p', {}, todo),
      h('div', { class: 'line' }, ...(fixes[code] ?? (() => [other('main'), again]))()),
      tried ? h('p', { class: 'soft' }, "Tried again. It still doesn't work.") : false,
      details(detail), ...(tried ? [] : news('problem'))));
}

const jobs: Record<Job, { title: string; hint: string }> = {
  read: { title: 'Read a message', hint: 'Point at it first.' },
  write: { title: 'Translate what you typed', hint: 'Do it again to undo. You press Enter to send.' },
};
const wayNames: [Way, string][] = [['twice', 'Double-tap'], ['hold', 'Hold'], ['once', 'Press once']];
const usual: Gesture = { way: 'twice', keys: 'Ctrl' };
const isSame = (a: Gesture, b: Gesture) => a.way === b.way && a.keys === b.keys;
const prompt = (way: Way) => `Press ${way === 'once' ? 'the keys' : 'a key'}, or Esc to cancel.`;

function shortcut(job: Job) {
  const { way, keys: value } = view.settings[job];
  const { title, hint } = jobs[job];
  const now = listening?.job === job ? listening : null;
  const taken = view.taken.includes(value);
  const change = h('button', { id: `${job}-keys`, class: 'plain change', disabled: busy !== null,
    'aria-label': now ? 'Cancel' : `Change ${value}`, onclick: () => (now ? stop() : listenFor(job, way)) },
  ...(now ? ['Cancel'] : [keys(value), icon('pen')]));
  return h('div', { class: taken ? 'shortcut off' : 'shortcut' },
    h('div', { class: 'head' },
      h('div', {}, h('b', {}, title), h('p', { class: now ? 'asks' : 'soft' }, now ? prompt(now.way) : hint)),
      change),
    h('div', { class: 'services', role: 'radiogroup', 'aria-label': title },
      ...wayNames.map(([id, name]) => h('label', {},
        h('input', { id: `${job}-${id}`, type: 'radio', name: job, checked: id === (now?.way ?? way), disabled: busy !== null,
          onchange: () => setShortcut(job, { way: id, keys: value }) }),
        h('span', {}, name)))),
    taken && !now && message?.at !== job && h('div', { class: 'news' }, icon('alert'), h('p', {}, 'Another program uses these keys. Change them.')),
    ...news(job));
}

/** Codes for keys that can't be used this way. The user is still choosing, so it keeps listening. */
const refusals = ['shortcut', 'onlyalone', 'typing', 'editing', 'altgr', 'altalone', 'closes', 'winkey', 'f12'];

async function setShortcut(job: Job, gesture: Gesture) {
  if (listening) stop();
  let code = '';
  await save(job, { [job]: gesture }, (failure) => { code = failure.code; });
  if (refusals.includes(code)) listenFor(job, gesture.way, message);
  else if (code === 'clash') clash(job, gesture);
}

/** One press can't share its keys, because it would act before the second tap. Offers a way out. */
function clash(job: Job, wanted: Gesture) {
  const other: Job = job === 'read' ? 'write' : 'read';
  const single = wanted.way === 'once' ? job : other;
  const kept = wanted.way === 'once' ? view.settings[other].way : wanted.way;
  const way: Way = kept === 'hold' ? 'twice' : 'hold';
  const does = way === 'hold' ? 'Hold them' : 'Double-tap them';
  message = {
    at: job, bad: true,
    what: single === job ? `One press would act before you can ${kept === 'hold' ? 'hold' : 'double-tap'} the keys for “${jobs[other].title}”.`
      : `“${jobs[other].title}” already acts on one press of these keys.`,
    fix: {
      text: single === job ? `${does} instead` : `${does} for “${jobs[other].title}”`,
      act: () => save(job, { [job]: wanted, [single]: { way, keys: wanted.keys } }),
    },
  };
  draw();
}

function underShortcuts() {
  const { read, write } = view.settings;
  const reset = () => save('shortcuts', { read: usual, write: usual });
  return h('div', { class: 'under' },
    isSame(read, write) && h('p', { class: 'soft' }, 'Same for both: it reads if you last moved the mouse, and translates if you last typed.'),
    h('div', { class: 'line' },
      link('try', trying ? 'Close the sample chat' : 'Try it here', () => { trying = !trying; draw(); }),
      !(isSame(read, usual) && isSame(write, usual)) && link('reset', 'Reset', reset)),
    ...news('shortcuts'));
}

// ---- The sample chat ----

const reply = ['sure, see you at 8', 'dale, nos vemos a las 8'];
let written = reply[0];
let said = '';

function tryIt() {
  const box = h('input', { id: 'reply', type: 'text', value: written, autocomplete: 'off', spellcheck: 'false', 'aria-label': 'Your reply', oninput: () => { written = box.value; } });
  return h('section', { class: 'sample', 'aria-label': 'Sample chat' },
    h('div', { id: 'sample' }, h('b', {}, 'Mateo'), h('p', { lang: 'es' }, '¿jugamos a las 8?')),
    box,
    h('p', { id: 'said', class: 'soft', role: 'status' }, said || 'Point at the message or type in your reply. Then do your shortcut.'));
}

/** The app noticed a shortcut in this window. It decides here in the same way as in a chat. */
function tried({ read, write, typed }: { read: boolean; write: boolean; typed: boolean }) {
  const box = document.getElementById('reply') as HTMLInputElement | null;
  if (!box) return;
  const pointed = document.querySelector('#sample:hover') !== null;
  const reads = read && (!write || (pointed && !(typed && written.trim())));
  if (reads && !pointed) said = 'That works. Now point at the message first.';
  else if (reads) said = 'That reads the message: “want to play at 8?”';
  else if (!written.trim()) said = 'That works. Now type something first.';
  else {
    const back = written === reply[1];
    said = back ? 'That puts your own words back.' : 'That translates what you typed.';
    if (back || written === reply[0]) box.value = written = reply[back ? 0 : 1];
  }
  document.getElementById('said')!.textContent = said;
}

/** Whether the app was asked to tell about shortcuts in this window. */
let told = false;
function tellTrying() {
  const now = trying && !listening && !choosing;
  if (now !== told) void invoke('try_shortcuts', { on: now });
  told = now;
}

const modifiers: Record<string, string> = { Control: 'Ctrl', Shift: 'Shift', Alt: 'Alt', AltGraph: 'Alt', Meta: 'Win' };

/** Draws after the click that took the focus away, because drawing removes the button under it. */
const later = () => setTimeout(() => {
  draw();
  if (stale) void refresh();
}, 200);

let stop = () => {};
/** Waits for new keys. `why` says what was wrong with the last ones. */
function listenFor(job: Job, way: Way, why: typeof message = null) {
  stop();
  listening = { job, way };
  message = why;
  draw();
  document.getElementById(`${job}-keys`)?.focus();
  /** Ctrl, Shift, Alt or the Windows key, as long as nothing else is pressed with it. */
  let alone = '';
  const done = (keys: string) => void setShortcut(job, { way, keys });
  const heard = (e: KeyboardEvent) => {
    const modifier = modifiers[e.key];
    if (modifier) {
      if (!e.repeat) alone = [e.ctrlKey, e.altKey, e.shiftKey, e.metaKey].filter(Boolean).length > 1 ? '' : modifier;
      return e.preventDefault();
    }
    alone = '';
    const parts = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win'].filter(Boolean);
    // To move on, or to press Cancel.
    if (e.key === 'Tab' || (!parts.length && ['Enter', ' '].includes(e.key))) return;
    e.preventDefault();
    if (e.key === 'Escape') return stop();
    // The letter on the key, as Windows counts it. `code` is only its place on a US keyboard.
    const letter = /^[A-Z0-9]$/.exec(String.fromCharCode(e.keyCode))?.[0] ?? (/^F\d+$/.test(e.code) ? e.code : '?');
    done([...parts, letter].join('+'));
  };
  const letGo = (e: KeyboardEvent) => {
    if (alone && modifiers[e.key] === alone) done(alone);
  };
  const quit = () => {
    removeEventListener('keydown', heard, true);
    removeEventListener('keyup', letGo, true);
    removeEventListener('blur', left);
    page.removeEventListener('focusout', left);
    stop = () => {};
    listening = null;
  };
  const left = () => {
    if (drawing) return;
    quit();
    later();
  };
  stop = () => {
    quit();
    message = null;
    draw();
    if (stale) void refresh();
  };
  addEventListener('keydown', heard, true);
  addEventListener('keyup', letGo, true);
  addEventListener('blur', left);
  page.addEventListener('focusout', left);
}

const appNames: Record<string, string> = { 'whatsapp.root': 'WhatsApp', 'ms-teams': 'Teams', msedge: 'Edge' };
const appName = (exe: string) => appNames[exe] ?? exe[0].toUpperCase() + exe.slice(1);

/** The programs to add to the list, once the user asks for them. */
let openApps: string[] | null = null;

function apps() {
  const { apps } = view.settings;
  const set = (new_: string[]) => { openApps = null; void save('apps', { apps: new_ }); };
  const add = async () => {
    const open = (await invoke<string[]>('open_apps')).filter((a) => !apps.includes(a));
    openApps = open.length ? open : null;
    message = open.length ? null : { at: 'apps', what: 'No other app is open.', todo: 'Start it, then press Add an app again.', bad: true };
    draw();
    document.getElementById('app')?.focus();
  };
  return h('div', {},
    h('div', { class: 'line' },
      ...apps.map((a) => h('span', { class: 'app' }, appName(a),
        button(`remove-${a}`, icon('close'), () => set(apps.filter((x) => x !== a)), 'bare', `Remove ${appName(a)}`))),
      openApps
        ? select('app', [['', 'Pick an open app'], ...openApps.map((a): [string, string] => [a, appName(a)])], '',
          (exe) => exe && set([...apps, exe]), 'Open apps', () => { openApps = null; later(); })
        : button('add-app', 'Add an app', add)),
    h('p', { class: 'soft' }, 'Works best in Discord. In apps that hide their text from Windows, like Gajim, WordTaxi uses your clipboard for a moment.'),
    ...news('apps'));
}

function home() {
  const { engine, apps: works, keepBoth } = view.settings;
  const problem = view.problem;
  const model = modelOf(engine!)?.name;
  const where = works.length > 2 ? `your ${works.length} apps` : works.map(appName).join(' and ');
  const about = engine === 'local' ? 'Free and private' : [engine === 'chatgpt' ? view.account : 'API key', model].filter(Boolean).join(', ');
  const mode = (both: boolean, text: string) => h('label', {},
    h('input', { id: `both-${both}`, type: 'radio', name: 'mode', checked: keepBoth === both, disabled: busy !== null, onchange: () => save('mode', { keepBoth: both }) }), text);
  const row = (name: string, ...content: Content[]) => h('div', { class: 'row' }, h('h2', {}, name), h('div', {}, ...content));
  const status = problem ? "Can't translate right now"
    : !works.length ? 'Add an app below to start'
      : view.taken.length ? "A shortcut doesn't work" : '';
  return [
    h('header', {}, h('img', { src: taxi, alt: '' }),
      h('div', {}, h('h1', { tabindex: -1 }, 'WordTaxi'), h('p', { class: status ? 'state bad' : 'state' }, status || `Ready in ${where}`))),
    problem && trouble(problem),
    h('section', { class: problem || !works.length ? 'shortcuts off' : 'shortcuts', 'aria-label': 'Shortcuts' },
      shortcut('read'), shortcut('write')),
    underShortcuts(),
    trying && tryIt(),
    h('div', { class: 'rows' },
      row('Your language', languagePicker(), ...news('language')),
      row('Translator',
        h('div', { class: 'line apart' },
          h('div', {}, h('p', {}, engine === 'chatgpt' ? 'Using ChatGPT plan' : nameOf(engine!)), about && h('p', { class: 'soft' }, about)),
          button('change', 'Change', () => choose(), 'plain', 'Change translator')),
        engine === 'chatgpt' && web('usage', 'Manage usage'),
        ...news('translator')),
      row('Your text',
        h('div', { class: 'modes', role: 'radiogroup', 'aria-label': 'Your text' },
          mode(false, 'Replace it with the translation'), mode(true, `Keep it, and add the translation under it${works.some((a) => a !== 'discord') ? ' (only in Discord)' : ''}`)),
        ...news('mode')),
      row('Works in', apps()),
      row('Taxi',
        h('div', { class: 'modes' }, h('label', {},
          h('input', { id: 'taxi', type: 'checkbox', checked: view.settings.taxi, disabled: busy !== null, onchange: () => save('taxi', { taxi: !view.settings.taxi }) }),
          'Show a taxi beside what would be translated')),
        h('p', { class: 'soft' }, 'Click it to translate, if you forget the keys. Outside Discord, it shows only beside your own text.'),
        ...news('taxi'))),
  ];
}

// ---- Drawing ----

let shown = '';
let drawing = false;
/** Had the focus before it was turned off while a command ran. */
let waiting = '';

function draw() {
  const kept = document.activeElement?.id || waiting;
  const top = document.scrollingElement!.scrollTop;
  const which = choosing || !view.settings.engine ? 'translators' : 'home';
  const moved = shown !== '' && shown !== which;
  shown = which;
  const parts: Content[] = which === 'home' ? home() : translators();
  page.className = which;
  drawing = true;
  page.replaceChildren(...parts.filter((p) => p instanceof Node));
  drawing = false;
  document.scrollingElement!.scrollTop = moved ? 0 : top;
  if (moved) page.querySelector('h1')!.focus();
  else if (kept) document.getElementById(kept)?.focus();
  waiting = !moved && document.activeElement?.id !== kept ? kept : '';
  const words = busy?.text || (listening ? `${message ? `${message.what} ${message.todo ?? ''} ` : ''}${prompt(listening.way)}`
    : message ? `${message.what} ${message.todo ?? ''}` : installing ? 'Downloading. You can close this window.' : '');
  if (spoken.textContent !== words) spoken.textContent = words;
  tellTrying();
}

view = await invoke<View>('view');
draw();
if (view.downloading !== null) void watchDownload();
// After a translation, which may have shown that something is wrong, or a finished download.
void listen('changed', refresh);
void listen<Parameters<typeof tried>[0]>('tried', ({ payload }) => tried(payload));
if (view.account !== null) {
  try {
    plans = await invoke<Model[]>('chatgpt_models');
  } catch {
    view = await invoke<View>('view'); // the sign-in may have ended
  }
  draw();
}
