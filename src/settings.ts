import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import taxi from '../src-tauri/icons/icon.svg';
import { apart, h, icon, isOn, keyNames, keys, road, type Gesture, type Way } from './dom';
import { inOrder, languageName, listed, measure, speak, subscribe, t, together } from './i18n';
import type en from './locales/en.json';
import { plainText, type Failure } from './text';

type Engine = 'chatgpt' | 'local' | Service;
type Service = 'deepseek' | 'claude' | 'opencode';
type Job = 'read' | 'write';
interface Model { id: string; name: string }
interface Settings {
  /** Null means the language of Windows. */
  myLanguage: string | null;
  read: Gesture;
  write: Gesture;
  taxi: boolean;
  keepBoth: boolean;
  engine: Engine | null;
  models: Partial<Record<Engine, string>>;
  apps: string[];
  /** The shortcuts work in all other apps too. */
  everywhere: boolean;
}
interface View {
  settings: Settings;
  /** The language of Windows, or English if it isn't one of ours. */
  automatic: string;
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
  gap: number;
  problem: Failure | null;
  startup: boolean;
}
interface Tried { view: View; text: string; milliseconds: number }
type Content = Parameters<typeof h>[2];

const services: Record<Service, string> = { deepseek: 'DeepSeek', claude: 'Claude', opencode: 'OpenCode' };
const isService = (engine: Engine | null): engine is Service => engine !== null && engine in services;
const nameOf = (engine: Engine) =>
  isService(engine) ? services[engine] : engine === 'chatgpt' ? 'ChatGPT' : t('local.name');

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
/** They pressed Remove key, and are asked once more. */
let removing = false;
/** The ChatGPT account to sign in with. Empty means one that hasn't been used here. */
let chosen: string | null = null;
/** The job that is getting new keys, and how they will be used. Nothing changes until they fit.
 * `picked` means that the user came here by picking that way, not by pressing the keys. */
let listening: { job: Job; way: Way; picked: boolean } | null = null;
/** The user is changing the shortcuts. Null until they decide, and then it is open if one doesn't work. */
let editing: boolean | null = null;
/** The user opened the sample chat, to try the shortcuts in this window. */
let trying = false;
let installing = false;
/** A command that is running, and how to stop it. */
let busy: { at: string; text: string; stop?: string } | null = null;
/** What went well or wrong, shown where it happened. */
let message: { at: string; what: string; code?: string; todo?: string; detail?: string; bad?: boolean; fix?: { text: string; act: () => void } } | null = null;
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
  message = { at: choosing ? 'local' : 'translator', what: t('translators.nowUses', { name: nameOf(engine) }) };
}

function fail(at: string, error: unknown) {
  const { code, detail } = error as Failure;
  const [what, todo] = plainText(code);
  if (code === 'plan') chosen = ''; // this account can't be used, so offer another
  message = { at, what, code, todo, detail: code ? detail : String(error), bad: true };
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

/** What had the focus is gone, so this gets it, unless they went on to something else. */
function land(id: string) {
  waiting = '';
  if (!document.activeElement?.id) document.getElementById(id)?.focus();
}

/** Something to read or answer before they go on. Esc closes it too. */
function popUp(title: string, text: string, ...buttons: ((close: () => void) => Content)[]) {
  const from = document.activeElement?.id;
  const box = h('dialog', { 'aria-labelledby': 'dialog-title', 'aria-describedby': 'dialog-text' },
    h('h2', { id: 'dialog-title' }, title),
    h('p', { id: 'dialog-text' }, text),
    h('div', { class: 'line' }, ...buttons.map((make) => make(() => box.close()))));
  box.addEventListener('close', () => {
    box.remove();
    if (from) document.getElementById(from)?.focus(); // the page may have been drawn again under it
  });
  document.body.append(box);
  box.showModal();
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

/** One after the other, because the answer to each has all settings. */
let saving = Promise.resolve(true);
const save = (at: string, new_: Partial<Settings>, failed?: (why: Failure) => void) =>
  (saving = saving.then(() => change(at, 'save', { new: new_ }, '', undefined, failed)));

const startWithWindows = (on: boolean) => (saving = saving.then(() => change('startup', 'start_with_windows', { on })));

// ---- Small parts ----

const button = (id: string, text: Content, onclick: () => void, look = 'plain', label?: string) =>
  h('button', { id, class: look, disabled: busy !== null, 'aria-label': label, onclick }, text);

const link = (id: string, text: string, onclick: () => void) =>
  h('button', { id, class: 'link', disabled: busy !== null, onclick }, text);

/** Opens a page in the browser. */
const web = (name: string, text: string, first?: Content) =>
  h('button', { id: `open-${name}`, class: 'link', onclick: () => invoke('open_page', { page: name }) }, first, text, icon('out'));

/** The blue top of every view, with the road along its edge. */
const header = (mark: Content, title: Content, under: Content) =>
  h('header', {}, mark, h('div', {}, h('h1', { tabindex: -1 }, title), under), road());
const standing = () => h('img', { src: taxi, alt: '' });

/** A setting: what it is, and what to change it with beside that. More goes under both. */
const row = (name: string, hint: Content, control: Content, ...more: Content[]) =>
  h('div', { class: 'row' }, h('div', { class: 'about' }, h('h2', {}, name), hint && h('p', { class: 'soft' }, hint)), control, ...more);

/** A setting that is on or off. All of it can be clicked. */
function toggle(id: string, name: string, hint: Content, on: boolean, change: (on: boolean) => void, ...more: Content[]) {
  const box = h('input', { id, type: 'checkbox', role: 'switch', checked: on, disabled: busy !== null,
    'aria-labelledby': `${id}-name`, 'aria-describedby': !!hint && `${id}-hint`, onchange: () => change(box.checked) });
  return h('div', { class: 'row' },
    h('label', { class: 'toggle' },
      h('span', { class: 'about' }, h('b', { id: `${id}-name` }, name), hint && h('span', { id: `${id}-hint`, class: 'soft' }, hint)), box),
    ...more);
}

const terms = () => h('footer', {}, web('terms', t('settings.terms'), icon('file')));

type Option = [value: string, name: string];

function select(id: string, options: (Option | { group: string; options: Option[] })[], value: string, pick: (value: string) => void, label: string, left?: () => void) {
  const option = ([v, name]: Option) => h('option', { value: v }, name);
  const list = h(
    'select',
    { id, 'aria-label': label, disabled: busy !== null, onchange: () => pick(list.value), onblur: () => drawing || left?.() },
    ...options.map((o) => 'group' in o ? h('optgroup', { label: o.group }, ...o.options.map(option)) : option(o)),
  );
  list.value = value;
  return list;
}

const details = (detail?: string) =>
  detail ? h('details', {}, h('summary', {}, t('problem.details')), h('p', {}, detail)) : false;

/** What is going on at this place, or how it ended. */
function news(at: string): Content[] {
  if (busy?.at === at && busy.text) {
    return [h('div', { class: 'news' }, h('p', {}, busy.text),
      busy.stop && h('button', { id: 'stop', class: 'plain', onclick: () => invoke(busy!.stop!) }, t('translators.cancel')))];
  }
  if (message?.at !== at) return [];
  const { what, todo, detail, bad, fix } = message;
  return [h('div', { class: 'news' }, icon(bad ? 'alert' : 'tick'),
    h('div', {}, h('p', { id: `${at}-news` }, together(what, todo ?? '')), details(detail)),
    fix && button('fix-it', fix.text, fix.act))];
}

const myLanguage = () => view.settings.myLanguage ?? view.automatic;

/** The languages have their own names, so that everybody finds theirs, whatever this window is in. */
function languagePicker() {
  const byName = new Map(view.languages.map((l) => [languageName(l, true), l]));
  return select('language',
    [['', t('settings.automatic', { language: languageName(view.automatic) })],
      ...inOrder([...byName.keys()]).map((name): Option => [byName.get(name)!, name])],
    view.settings.myLanguage ?? '', (l) => save('language', { myLanguage: l || null }), t('settings.language'));
}

const modelsOf = (engine: Engine) => (engine === 'chatgpt' ? plans : isService(engine) ? view.models[engine] : []);
const modelOf = (engine: Engine) =>
  modelsOf(engine).find((m) => m.id === view.settings.models[engine]) ?? modelsOf(engine)[0];

// ---- Setting up a translator ----

/** Tries a translator. If it works, it is the one in use from then on. */
async function use(at: string, engine: Engine, key?: string) {
  const before = view.settings.engine;
  const tried = await run<Tried>(at, 'use_engine', { engine, key: key ?? null }, t('translators.testing', { name: nameOf(engine) }));
  if (!tried) return;
  view = tried.view;
  typed = null;
  if (engine !== before) goHome();
  const works = t('translators.works', { text: apart(tried.text), time: measure(tried.milliseconds / 1000, 'second') });
  message = { at: engine === before && at !== 'problem' ? at : 'translator', what: works };
  draw();
  if (key && engine === before) land('new-key');
}

function goHome() {
  choosing = false;
  service = null;
  typed = null;
  removing = false;
  message = null;
  trying = false;
}

/** Shows the translators, and maybe the box for a new key of the one in use. */
function choose(newKey = false) {
  const { engine } = view.settings;
  picks++;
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
  const done = await change('chatgpt', 'sign_in', { saved: savedAccount() || null }, t('chatgpt.signingIn'), 'stop_sign_in');
  if (!done) return;
  chosen = null;
  goHome();
  draw();
  // OpenAI asks for this after the first sign-in that works.
  if (localStorage.getItem('plan-notice')) return;
  localStorage.setItem('plan-notice', 'shown');
  popUp(t('chatgpt.noticeTitle'), t('chatgpt.notice'),
    (close) => h('button', { class: 'main', onclick: close }, t('chatgpt.gotIt')),
    () => web('usage', t('chatgpt.manageUsage')));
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
    if (now === null) break;
    const old = page.querySelector('.trip');
    if (old) old.replaceWith(trip(now));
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
        h('h3', { id: `${id}-name` }, title, used && h('span', { class: 'used' }, icon('tick'), t('translators.inUse'))),
        h('p', {}, first),
        h('p', { class: 'soft' }, note)),
      action),
    ...more,
    ...(problem ? [h('div', { class: 'news' }, icon('alert'), h('div', {}, h('p', {}, together(...plainText(problem.code))), details(problem.detail)))] : news(id)));
}

/** The ChatGPT account can be used, as far as we know. */
function signedIn() {
  const refused = view.settings.engine === 'chatgpt' && ['signin', 'rejected', 'declined'].includes(view.problem?.code ?? '');
  return view.account !== null && !refused;
}

/** The one yellow button among the translators: for the key they are entering, or else the only one
 * that is ready. If they have to choose between more, none is. */
function next() {
  const { engine } = view.settings;
  if (service && (typed !== null || !view.keys.includes(service))) return 'save-key';
  const others = [view.installed && 'local', signedIn() && 'chatgpt', service].filter((id) => id && id !== engine);
  if (others.length > 1) return '';
  const [only] = others;
  return only ? `${only === service ? 'key' : only}-use` : engine ? '' : 'download';
}
const look = (id: string) => (next() === id ? 'main' : 'plain');

/** The model and what else there is for a translator that is ready. */
function ready(at: string, engine: Engine, ...links: Content[]) {
  const used = view.settings.engine === engine;
  const models = modelsOf(engine);
  return h('div', { class: 'line' },
    models.length > 0 && h('label', { class: 'line' }, t('translators.model'),
      select(`${at}-model`, models.map((m) => [m.id, m.name]), modelOf(engine).id,
        (id) => save(at, { models: { ...view.settings.models, [engine]: id } }), t('translators.model'))),
    used ? button(`${at}-test`, t('translators.test'), () => use(at, engine)) : button(`${at}-use`, t('translators.use', { name: nameOf(engine) }), () => use(at, engine), look(`${at}-use`)),
    ...links);
}

function chatgpt() {
  const usable = signedIn();
  const waiting = busy?.at === 'chatgpt';
  const accounts = view.saved.map((a): [string, string] => [a.id, a.email ?? t('chatgpt.usedBefore')]);
  return choice('chatgpt', 'ChatGPT',
    !usable ? t('chatgpt.needs') : view.account ? t('chatgpt.yourPlanOf', { account: view.account }) : t('chatgpt.yourPlan'),
    t('chatgpt.note'),
    !usable && !waiting && button('sign-in', t('chatgpt.signIn'), signIn, 'black'),
    !usable && !waiting && accounts.length > 0 && h('label', { class: 'line' }, t('chatgpt.account'),
      select('account', [...accounts, ['', t('chatgpt.another')]], savedAccount(), (value) => { chosen = value; }, t('chatgpt.accountLabel'))),
    usable && ready('chatgpt', 'chatgpt', web('usage', t('chatgpt.manageUsage')),
      link('sign-out', t('chatgpt.signOut'), () => change('chatgpt', 'sign_out', {}, t('chatgpt.signingOut')))));
}

/** How far the download is, with the taxi on its way. */
function trip(done: number) {
  const all = h('div', { class: 'trip' }, h('progress', { max: 100, value: done, 'aria-label': t('local.progress') }), standing());
  all.style.setProperty('--done', String(done / 100)); // the app's rules for its pages don't allow a style attribute
  return all;
}

const download = () => t('local.download', { size: measure(1.4, 'gigabyte') });

function local() {
  const loading = view.downloading !== null;
  const starting = installing && !loading;
  return choice('local', t('local.name'), t('local.free'),
    t('local.note', { memory: measure(2.3, 'gigabyte') }),
    !view.installed && !loading && !starting && button('download', download(), install, look('download')),
    loading && h('div', { class: 'loading' },
      trip(view.downloading!),
      h('div', { class: 'line' }, h('p', { class: 'soft' }, t('local.downloading')),
        h('button', { id: 'stop-download', class: 'plain', onclick: () => invoke('stop_install') }, t('translators.cancel')))),
    starting && h('p', { class: 'soft' }, t('local.starting')),
    view.installed && !loading && !starting && ready('local', 'local'));
}

function apiKey() {
  const { engine } = view.settings;
  const used = isService(engine) ? engine : null;
  const about = [t('key.name'), t('key.pay'), t('key.about')] as const;
  if (!service && !used) {
    const open = () => {
      service = view.keys[0] ?? 'deepseek';
      draw();
      document.getElementById('key')?.focus();
    };
    return choice('deepseek', ...about, button('open-key', t(view.keys.length ? 'key.show' : 'key.enter'), open));
  }
  const now = service ?? used!;
  const name = services[now];
  const saved = view.keys.includes(now);
  const pick = (id: Service) => { service = id; typed = null; removing = false; message = null; draw(); };
  const ask = (on: boolean) => {
    removing = on;
    draw();
    document.getElementById(on ? 'keep-key' : 'remove-key')?.focus();
  };
  const remove = async () => {
    removing = false;
    service = now;
    focusLater('remove-now', '');
    land(await change('key', 'remove_key', { engine: now }) ? 'key' : 'remove-key');
  };
  const box = () => {
    const input = h('input', {
      id: 'key', type: 'password', autocomplete: 'off', spellcheck: 'false', 'aria-label': t('key.field', { name }),
      placeholder: t('key.paste'), disabled: busy !== null, value: typed ?? '', oninput: () => { typed = input.value; },
    });
    const store = (event: Event) => {
      event.preventDefault();
      if (input.value.trim()) void use('key', now, input.value);
      else input.focus();
    };
    return h('form', { onsubmit: store },
      h('div', { class: 'line apart' }, h('label', { for: 'key' }, t('key.yours', { name })), web(now, t('key.get'))),
      h('div', { class: 'line' }, input,
        h('button', { id: 'save-key', type: 'submit', class: look('save-key'), disabled: busy !== null }, used === now ? t('key.save') : t('translators.use', { name })),
        saved && link('keep-key', t('translators.cancel'), () => { typed = null; message = null; focusLater('keep-key', 'new-key'); draw(); })));
  };
  return choice(used ?? now, ...about, false,
    h('div', { class: 'services', role: 'radiogroup', 'aria-label': t('key.service') },
      ...(Object.keys(services) as Service[]).map((id) => h('label', {},
        h('input', { id: `service-${id}`, type: 'radio', name: 'service', checked: id === now, disabled: busy !== null, onchange: () => pick(id) }),
        h('span', {}, services[id], id === used && icon('tick'))))),
    h('p', { class: 'soft' }, t(`key.${now}`)),
    saved && typed === null
      ? removing
        ? h('div', { class: 'line' }, button('keep-key', t('translators.cancel'), () => ask(false)), button('remove-now', t('key.remove'), remove, 'plain danger'))
        : ready('key', now, link('new-key', t('key.replace'), () => { typed = ''; draw(); document.getElementById('key')?.focus(); }),
          link('remove-key', t('key.remove'), () => ask(true)))
      : box());
}

function translators() {
  const { engine } = view.settings;
  const list = h('div', { class: 'group' }, local(), chatgpt(), apiKey());
  if (engine) {
    return [
      header(button('back', icon('back'), () => { goHome(); draw(); }, 'back', t('translators.back')), t('translators.title'),
        h('p', {}, view.problem ? t('translators.chooseOrFix') : t('translators.staysInUse', { name: nameOf(engine) }))),
      list,
    ];
  }
  return [
    header(standing(), t('setup.title'), summary() && h('p', {}, summary())),
    h('p', {}, t('setup.promise')),
    h('div', { class: 'group' }, row(t('setup.whichLanguage'), false, languagePicker(), ...news('language'))),
    h('section', {}, h('h2', {}, t('setup.chooseTranslator')), list),
    terms(),
  ];
}

/** What this app does, in one line. Nothing if both shortcuts are off. */
function summary() {
  const [first, second] = [view.settings.read, view.settings.write].filter(isOn);
  if (!first) return '';
  return !second || isSame(first, second) ? t(`setup.how.${first.way}`, { keys: keyNames(first.keys) }) : t('setup.how.own');
}

// ---- Once it is set up ----

/** Why the translator in use doesn't work, with the button that fixes it. */
function trouble({ code, detail }: Failure) {
  const { engine } = view.settings;
  const [what, todo] = plainText(code);
  const tried = message?.at === 'problem' && message.bad && message.code === code;
  const again = button('again', t('problem.tryAgain'), () => use('problem', engine!));
  const other = (look = 'plain') => button('fix', t('settings.changeTranslator'), () => choose(), look);
  const fixes: Record<string, () => Content[]> = {
    signin: () => [button('fix', t('chatgpt.signIn'), signIn, 'black')],
    nokey: () => [button('fix', t('problem.addKey'), () => choose(true), 'main')],
    key: () => [button('fix', t('problem.newKey'), () => choose(true), 'main'), again],
    model: () => [button('fix', t('problem.pickModel'), () => choose(), 'main'), again],
    download: () => [button('fix', download(), install, 'main'), other()],
    plan: () => [other('main')],
    planlimit: () => [h('button', { id: 'open-usage', class: 'main', onclick: () => invoke('open_page', { page: 'usage' }) }, t('chatgpt.manageUsage')), other(), again],
  };
  fixes.rejected = fixes.declined = fixes.signin;
  return h('section', { class: 'trouble', 'aria-label': t('problem.title') }, icon('alert'),
    h('div', {}, h('h2', {}, what), todo && h('p', {}, todo),
      h('div', { class: 'line' }, ...(fixes[code] ?? (() => [other('main'), again]))()),
      tried ? h('p', { class: 'soft' }, t('problem.stillThere')) : false,
      details(detail), ...(tried ? [] : news('problem'))));
}

/** What to press and what it does. The same keys for both are there once, and the road splits. */
function how(works: boolean) {
  const { read, write } = view.settings;
  const press = (job: Job) => {
    const now = view.settings[job];
    if (isOn(now)) return h('div', { class: isTaken(now) ? 'press off' : 'press' }, h('span', {}, t(`shortcuts.way.${now.way}`)), keys(now.keys));
    return byTaxi(job)
      ? h('div', { class: 'press' }, h('span', {}, t('shortcuts.clickTaxi')), standing())
      : h('div', { class: 'press off' }, h('span', {}, t('shortcuts.way.off')));
  };
  const does = (job: Job) => h('div', { class: 'does' }, icon('to'),
    h('div', {}, h('h2', {}, t(`shortcuts.${job}.title`)), (isOn(view.settings[job]) || byTaxi(job)) && h('p', {}, t(`shortcuts.${job}.hint`))));
  const same = hasShortcut() && isSame(read, write);
  const open = editing || listening !== null;
  return h('div', { class: works ? 'how' : 'how off' }, h('div', {},
    h('div', { class: 'fork' }, ...(same
      ? [press('read'), h('span', { class: 'split' }, road()), does('read'), does('write')]
      : [press('read'), road(), does('read'), press('write'), road(), does('write')])),
    same && h('p', {}, t('shortcuts.same')),
    h('div', { class: 'line apart' },
      hasShortcut() && button('try', t(trying ? 'sample.close' : 'sample.open'), () => { trying = !trying; said = 'start'; draw(); }, 'quiet'),
      h('button', { id: 'edit', class: 'quiet', disabled: busy !== null, 'aria-expanded': String(open), onclick: () => { stop(false); picks++; editing = !open; draw(); } },
        icon('pen'), t('shortcuts.title')))));
}

const allWays: Gesture['way'][] = ['twice', 'hold', 'once', 'off'];
const usual: Gesture = { way: 'twice', keys: 'Ctrl' };
const isSame = (a: Gesture, b: Gesture) => a.way === b.way && a.keys === b.keys;
const isTaken = (gesture: Gesture) => isOn(gesture) && view.taken.includes(gesture.keys);
const hasShortcut = () => isOn(view.settings.read) || isOn(view.settings.write);
/** Whether a click on the taxi does this job in any of their apps. It only knows Discord's messages. */
const byTaxi = (job: Job) => view.settings.taxi && view.settings.apps.some((a) => job === 'write' || a.startsWith('discord'));
const prompt = (way: Way) => t(`shortcuts.press.${way}`);

function shortcut(job: Job) {
  const current = view.settings[job];
  const { way, keys: value } = current;
  const title = t(`shortcuts.${job}.title`);
  const now = listening?.job === job ? listening : null;
  const taken = isTaken(current);
  const hint = isOn(current) ? t(`shortcuts.${job}.hint`) : byTaxi(job) && t('shortcuts.clickTaxi');
  const change = (now || isOn(current)) && h('button', { id: `${job}-keys`, class: 'plain change', disabled: busy !== null,
    'aria-label': now ? t('shortcuts.cancel') : t('shortcuts.change', { keys: keyNames(value), job: title }), 'aria-describedby': !!now && `${job}-news`,
    onclick: () => (!now && isOn(current) ? listenFor(job, current.way) : stop()) },
  ...(now ? [t('shortcuts.cancel')] : [keys(value), icon('pen')]));
  // Read as a sentence: "Double-tap", then "Ctrl"
  return h('div', { class: taken ? 'row shortcut off' : 'row shortcut' },
    h('div', { class: 'about' }, h('h2', {}, title), (now || hint) && h('p', { class: now ? 'asks' : 'soft' }, now ? prompt(now.way) : hint)),
    h('div', { class: 'line' }, h('div', { class: 'services', role: 'radiogroup', 'aria-label': title },
      ...allWays.map((id) => h('label', {},
        h('input', { id: `${job}-${id}`, type: 'radio', name: job, checked: id === (now?.way ?? way), disabled: busy !== null,
          onchange: () => setShortcut(job, { way: id, keys: value }, true) }),
        h('span', {}, t(`shortcuts.way.${id}`))))), change),
    taken && !now && message?.at !== job && h('div', { class: 'news' }, icon('alert'), h('p', {}, t('shortcuts.taken'))),
    ...news(job));
}

/** Codes for keys that can't be used this way. The user is still choosing, so it keeps listening. */
const refusals = ['shortcut', 'onlyalone', 'typing', 'editing', 'altgr', 'altalone', 'closes', 'winkey', 'f12'];

/** Counts what the user picked, because the app may only refuse it after they picked something else. */
let picks = 0;

function saveShortcuts(at: string, new_: Partial<Settings>, failed?: (why: Failure) => void) {
  said = 'start'; // that was about the old ones
  return save(at, new_, failed);
}

async function setShortcut(job: Job, gesture: Gesture, picked = false) {
  stop(false);
  const mine = ++picks;
  const focused = document.activeElement?.id;
  let code = '';
  await saveShortcuts(job, { [job]: gesture }, (failure) => { code = failure.code; });
  if (mine !== picks || choosing) return;
  if (!isOn(gesture)) return offerTaxi();
  const now = document.activeElement?.id;
  if (now && now !== focused) return; // they went on, so it only says why
  if (refusals.includes(code)) listenFor(job, gesture.way, picked, message);
  else if (code === 'clash') clash(job, gesture);
}

/** Without a shortcut for a job, only the taxi is left. So if that is off as well, it asks. */
async function offerTaxi() {
  const last = saving;
  if (!(await last) || last !== saving || view.settings.taxi) return;
  const off = (['read', 'write'] as const).filter((job) => !isOn(view.settings[job]));
  if (!off.length) return;
  popUp(t('noTaxi.title'), t(`noTaxi.${off.length > 1 ? 'both' : off[0]}`),
    (close) => h('button', { id: 'show-taxi', class: 'main', onclick: () => { close(); void save('taxi', { taxi: true }); } }, t('noTaxi.show')),
    (close) => h('button', { id: 'no-taxi', class: 'plain', onclick: close }, t('noTaxi.leave')));
}

/** One press can't share its keys, because it would act before the second tap. Offers a way out. */
function clash(job: Job, wanted: Gesture) {
  const other: Job = job === 'read' ? 'write' : 'read';
  const title = t(`shortcuts.${other}.title`);
  const { way: before } = view.settings[other];
  if (wanted.way === 'once' && (before === 'twice' || before === 'hold')) {
    message = {
      at: job, bad: true, what: t(`shortcuts.tooSoon.${before}`, { job: title }),
      fix: { text: t('shortcuts.pickOthers'), act: () => listenFor(job, 'once', true) },
    };
  } else {
    const way = wanted.way === 'hold' ? 'twice' : 'hold';
    const act = () => {
      focusLater('fix-it', `${job}-keys`);
      void saveShortcuts(job, { [job]: wanted, [other]: { way, keys: wanted.keys } });
    };
    message = {
      at: job, bad: true, what: t('shortcuts.alreadyOnce', { job: title }),
      fix: { text: t(`shortcuts.instead.${way}`, { job: title }), act },
    };
  }
  draw();
}

function underShortcuts() {
  const { read, write } = view.settings;
  const reset = () => {
    focusLater('reset', 'edit');
    void saveShortcuts('shortcuts', { read: usual, write: usual });
  };
  const usualNow = isSame(read, usual) && isSame(write, usual);
  if (usualNow && message?.at !== 'shortcuts') return false;
  return h('div', { class: 'row' }, !usualNow && h('div', { class: 'line' }, link('reset', t('shortcuts.reset'), reset)), ...news('shortcuts'));
}

// ---- The sample chat ----

/** The other one writes Spanish, or English to somebody who reads Spanish. */
const mateo = () => (myLanguage() === 'Spanish'
  ? { lang: 'en', says: 'want to play at 8?', yours: 'sure, see you at 8' }
  : { lang: 'es', says: '¿jugamos a las 8?', yours: 'dale, nos vemos a las 8' });
/** What the user typed there. Null means the reply that is there at first. */
let written: string | null = null;
/** What the app did there last. */
let said: keyof typeof en.sample = 'start';
const saying = () => t(`sample.${said}`, { text: t('sample.theirs') });

function tryIt() {
  const box = h('input', { id: 'reply', type: 'text', dir: 'auto', value: written ?? t('sample.mine'), autocomplete: 'off', spellcheck: 'false', 'aria-label': t('sample.yourReply'), oninput: () => { written = box.value; } });
  return h('section', { class: 'group sample', 'aria-label': t('sample.title') },
    h('div', { id: 'sample' }, h('b', {}, 'Mateo'), h('p', { lang: mateo().lang, dir: 'auto' }, mateo().says)),
    box,
    h('p', { id: 'said', class: 'soft', role: 'status' }, saying()));
}

/** The app noticed a shortcut in this window. It decides here in the same way as in a chat. */
function tried({ read, write, typed }: { read: boolean; write: boolean; typed: boolean }) {
  const box = document.getElementById('reply') as HTMLInputElement | null;
  if (!box) return;
  const pointed = document.querySelector('#sample:hover') !== null;
  const reply = [t('sample.mine'), mateo().yours];
  const now = box.value;
  const reads = read && (!write || (pointed && !(typed && now.trim())));
  if (reads) said = pointed ? 'reads' : 'pointFirst';
  else if (!now.trim()) said = 'typeFirst';
  else if (!reply.includes(now)) said = 'swaps';
  else {
    const back = now === reply[1];
    said = back ? 'back' : 'translates';
    box.value = written = reply[back ? 0 : 1];
  }
  document.getElementById('said')!.textContent = saying();
}

/** Whether the app was asked to tell about shortcuts in this window. It may still do so after F5. */
let told: boolean | null = null;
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

/** Ends that. `back` moves the focus to where the user came from. */
let stop: (back?: boolean) => void = () => {};
/** The shortest hold, in milliseconds. The same as in `presses.rs`. */
const HOLD = 500;
/** Waits for new keys. `why` says what was wrong with the last ones. */
function listenFor(job: Job, way: Way, picked = false, why: typeof message = null) {
  stop(false);
  picks++;
  listening = { job, way, picked };
  message = why;
  draw();
  document.getElementById(`${job}-keys`)?.focus();
  /** Ctrl, Shift, Alt or the Windows key, as long as nothing else is pressed with it. It only counts
   * when it is used as it will be, because one tap of Ctrl also silences many screen readers. */
  let alone = '';
  let since = 0;
  let tapped = { key: '', at: 0 };
  const done = (keys: string) => void setShortcut(job, { way, keys }, picked);
  const heard = (e: KeyboardEvent) => {
    const modifier = modifiers[e.key];
    if (modifier) {
      e.preventDefault();
      if (e.repeat) return;
      alone = [e.ctrlKey, e.altKey, e.shiftKey, e.metaKey].filter(Boolean).length > 1 ? '' : modifier;
      since = performance.now();
      return;
    }
    alone = tapped.key = '';
    const parts = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', e.metaKey && 'Win'].filter(Boolean);
    // To move on, or to press Cancel.
    if (e.key === 'Tab' || (!parts.length && ['Enter', ' '].includes(e.key))) return;
    e.preventDefault();
    if (e.key === 'Escape' || (!parts.length && e.key.startsWith('Arrow'))) return stop();
    // The letter on the key, as Windows counts it. `code` is only its place on a US keyboard.
    const letter = /^[A-Z0-9]$/.exec(String.fromCharCode(e.keyCode))?.[0] ?? (/^F\d+$/.test(e.code) ? e.code : '?');
    done([...parts, letter].join('+'));
  };
  const letGo = (e: KeyboardEvent) => {
    if (!alone || modifiers[e.key] !== alone) return;
    // Only now, because they may hold Ctrl for a while before they find the other key.
    const held = performance.now() - since >= HOLD;
    const twice = tapped.key === alone && since - tapped.at <= view.gap;
    if ({ once: true, twice, hold: held }[way]) done(alone);
    else tapped = { key: alone, at: since };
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
    message = null;
    later();
  };
  stop = (back = true) => {
    quit();
    message = null;
    draw();
    if (back) document.getElementById(`${job}-${picked ? view.settings[job].way : 'keys'}`)?.focus();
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
let toAdd: { group: string; options: Option[] }[] | null = null;

function apps() {
  const { apps, everywhere } = view.settings;
  const set = (new_: string[]) => { toAdd = null; void save('apps', { apps: new_ }); };
  const remove = (app: string) => {
    focusLater(`remove-${app}`, 'add-app');
    set(apps.filter((a) => a !== app));
  };
  const added = (app: string) => {
    focusLater('app', 'add-app');
    set([...apps, app]);
  };
  const add = async () => {
    // Windows may be slow to say what is installed. The open ones are enough then.
    const slow = new Promise<never[]>((resolve) => setTimeout(resolve, 3000, []));
    const [open, installed] = await Promise.all([
      invoke<string[]>('open_apps'),
      Promise.race([invoke<{ exe: string; name: string }[]>('installed_apps').catch(() => []), slow]),
    ]);
    const others = installed.filter((a) => !apps.includes(a.exe) && !open.includes(a.exe));
    toAdd = [
      { group: t('settings.openNow'), options: open.filter((a) => !apps.includes(a)).map((a): Option => [a, installed.find((i) => i.exe === a)?.name ?? appName(a)]) },
      { group: t('settings.notOpen'), options: others.map((a): Option => [a.exe, a.name]) },
    ].filter((g) => g.options.length);
    const here = ['', 'add-app'].includes(document.activeElement?.id ?? '');
    draw();
    if (here) document.getElementById('app')?.focus();
  };
  return h('div', { class: 'group' }, h('div', { class: 'row' }, h('h2', {}, t('settings.worksIn')),
    h('div', { class: 'line' },
      ...apps.map((a) => h('span', { class: 'app' }, appName(a),
        button(`remove-${a}`, icon('close'), () => remove(a), 'bare', t('settings.removeApp', { app: appName(a) })))),
      toAdd
        ? select('app', [['', t('settings.pickApp')], ...toAdd], '',
          (exe) => exe && added(exe), t('settings.apps'), () => { toAdd = null; later(); })
        : button('add-app', t('settings.addApp'), add, apps.length || everywhere || view.problem ? 'plain' : 'main')),
    h('p', { class: 'soft' }, t('settings.appsHint'))),
  toggle('everywhere', t('settings.everywhere'), t('settings.everywhereHint'), everywhere,
    (on) => save('apps', { everywhere: on }), ...news('apps')));
}

function home() {
  const { engine, apps: works, keepBoth } = view.settings;
  const problem = view.problem;
  const keyed = hasShortcut();
  const everywhere = view.settings.everywhere && keyed; // there is no taxi there
  const nothing = !keyed && !view.settings.taxi;
  trying &&= keyed;
  const anywhere = works.length > 0 || everywhere;
  editing ??= view.taken.length > 0;
  const model = modelOf(engine!)?.name;
  const where = everywhere ? t('status.readyEverywhere')
    : works.length > 2 ? t('status.readyMany', { count: works.length }) : t('status.ready', { apps: listed(works.map(appName)) });
  const about = engine === 'local' ? t('settings.freeAndPrivate')
    : listed([engine === 'chatgpt' ? view.account : t('key.name'), model].filter((part) => !!part) as string[], 'unit');
  const mode = (both: boolean, text: string) => h('label', {},
    h('input', { id: `both-${both}`, type: 'radio', name: 'mode', checked: keepBoth === both, disabled: busy !== null, onchange: () => save('mode', { keepBoth: both }) }), text);
  const status = problem ? t('status.cannot')
    : !anywhere ? t('status.noApps')
      : view.taken.length ? t('status.badShortcut')
        : nothing ? t('status.allOff') : '';
  return [
    header(false, h('img', { src: '/brand/horizontal.svg', alt: 'WordTaxi' }), h('p', { class: 'state' }, icon(status ? 'alert' : 'tick'), status || where)),
    problem && trouble(problem),
    !anywhere && apps(),
    how(!problem && anywhere && !nothing),
    trying && tryIt(),
    (editing || listening) && h('div', { class: 'group' }, shortcut('read'), shortcut('write'), underShortcuts()),
    h('div', { class: 'group' },
      row(t('settings.language'), t('settings.languageHint'), languagePicker(), ...news('language')),
      h('div', { class: 'row' },
        h('div', { class: 'about' }, h('h2', {}, t('settings.translator')),
          h('p', {}, engine === 'chatgpt' ? t('chatgpt.usingPlan') : nameOf(engine!)), about && h('p', { class: 'soft' }, about)),
        button('change', t('settings.change'), () => choose(), 'plain', t('settings.changeTranslator')),
        engine === 'chatgpt' && h('div', { class: 'line' }, web('usage', t('chatgpt.manageUsage'))),
        ...news('translator')),
      row(t('settings.text'), false, false,
        h('div', { class: 'modes', role: 'radiogroup', 'aria-label': t('settings.text') },
          mode(false, t('settings.replace')), mode(true, t('settings.keepBoth'))),
        ...news('mode'))),
    anywhere && apps(),
    h('div', { class: 'group' },
      toggle('taxi', t('settings.showTaxi'), t('settings.taxiHint'), view.settings.taxi, (on) => { void save('taxi', { taxi: on }); if (!on) void offerTaxi(); }, ...news('taxi')),
      toggle('startup', t('settings.startWithWindows'), t('settings.startupHint'), view.startup, startWithWindows, ...news('startup'))),
    terms(),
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
  const field = document.activeElement as HTMLInputElement | null;
  const { selectionStart: start, selectionEnd: end } = field ?? {};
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
  else if (kept) {
    const now = document.getElementById(kept) as HTMLInputElement | null;
    now?.focus();
    if (start != null && now?.id === field?.id) now?.setSelectionRange(start, end ?? start);
  }
  waiting = !moved && document.activeElement?.id !== kept ? kept : '';
  const words = busy?.text || (listening ? `${message ? `${message.what} ${message.todo ?? ''} ` : ''}${prompt(listening.way)}`
    : message ? `${message.what} ${message.todo ?? ''}${message.fix ? t('shortcuts.button', { name: message.fix.text }) : ''}` : installing ? t('local.downloading') : '');
  if (spoken.textContent !== words) spoken.textContent = words;
  tellTrying();
  void speak(myLanguage());
}

view = await invoke<View>('view');
await speak(myLanguage()); // so that it starts in the right one
draw();
subscribe(draw);
if (view.downloading !== null) void watchDownload();
// After a translation, which may have shown that something is wrong, or a finished download.
void listen('changed', refresh);
// It can also be turned off in the Task Manager. Only the box changes, because drawing everything
// again would swallow the click that brought them back to this window.
addEventListener('focus', async () => {
  if (busy) return;
  const before = round;
  const on = await invoke<boolean>('starts_with_windows');
  if (before !== round) return; // they have changed something meanwhile
  view.startup = on;
  const box = document.getElementById('startup') as HTMLInputElement | null;
  if (box) box.checked = on;
});
void listen<Parameters<typeof tried>[0]>('tried', ({ payload }) => tried(payload));
if (view.account !== null) {
  try {
    plans = await invoke<Model[]>('chatgpt_models');
  } catch {
    view = await invoke<View>('view'); // the sign-in may have ended
  }
  draw();
}
