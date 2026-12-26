import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import taxi from '../src-tauri/icons/icon.svg';
import smallTaxi from '../src-tauri/icons/icon-small.svg';
import type { WhisperKey } from 'whisper-i18n';
import { apart, h, icon, isOn, keys, road, type Gesture } from './dom';
import { formatted, outlined, plain, type Marked } from './marked';
import { fill, inOrder, languageName, speak, subscribe, t, together } from './i18n';
import { failureText, isHint, offerText, type Failure } from './text';

type Reply =
  | { state: 'busy' }
  | { state: 'written'; text: string; meaning: string; copied: boolean }
  | ({ state: 'failed' } & Failure);
type Source = 'message' | 'selection' | 'screen';
/** A text that can be copied. */
type Part = 'text' | 'original' | 'reply';
export type Bubble =
  | { kind: 'working'; doing: 'theirs' | 'mine' | 'undo'; original: Marked | null; source: Source | null }
  | { kind: 'read'; original: Marked; from: string | null; to: string; text: Marked; source: Source; canSelect: boolean; canReply: boolean; reply: Reply | null }
  | { kind: 'same'; original: Marked; to: string; source: Source; canSelect: boolean }
  | { kind: 'ask'; chat: string; wholeApp: boolean; first: string[] }
  | { kind: 'written'; from: string; to: string; original: Marked; undo: Gesture }
  | { kind: 'offer'; why: string; mine: boolean; text: string }
  | { kind: 'note'; code: string; detail: string; fix: boolean };
type Content = Parameters<typeof h>[2];

const box = document.getElementById('bubble')!;
let number = 0;
/** Room around the bubble for its shadow. */
const EDGE = 10;
/** The height of a line of the translation. */
const LINE = 24;

/** The lines after which the text gets more room to the side. */
const MANY = 6;
/** The lines of a long text that are always visible. */
const FEW = 5;
/** What the bubble is about. As long as that stays, it only gets wider. */
let subject = '';
/** How much it can grow downwards without anything in it moving. */
let room = Infinity;

/** Asks the app to make the window as big as the bubble and show it. The bubble then fills the window,
 * and if that got less room than this asks for, the text scrolls. `over` means that what changed is
 * above the button they pressed, which has to stay where it is. */
function fit(over = false) {
  const text = box.querySelector<HTMLElement>('.main-text');
  const places = scrolled();
  // On a small screen with large letters, even this is too much.
  box.style.setProperty('--most', `${screen.availWidth - 2 * EDGE}px`);
  box.classList.add('free');
  const lines = text ? text.offsetHeight / LINE : 0;
  // Not while the original is open, because its lines would break in other places.
  const open = box.querySelector('.original.open') !== null;
  if (lines > MANY && !open) box.classList.add('wide');
  const { width, height } = box.getBoundingClientRect();
  const spare = text ? Math.max(0, text.offsetHeight - FEW * LINE) : 0;
  box.classList.remove('free');
  box.style.setProperty('--least', `${width}px`);
  places();
  void invoke('bubble_fit', { number, width: width + 2 * EDGE, height: height + 2 * EDGE, least: height - spare + 2 * EDGE, open, over });
}

/** Remembers how far they scrolled, to do that again. */
function scrolled() {
  const parts = () => [box, box.querySelector('.words > span'), box.querySelector('.main-text')];
  const before = parts().map((part) => part?.scrollTop ?? 0);
  return () => parts().forEach((part, i) => { if (part) part.scrollTop = before[i]; });
}

/** While the window was still smaller, there may have been a scroll bar. That makes the lines shorter,
 * so more of them, and then it stays although there is room now. */
addEventListener('resize', () => {
  box.classList.add('still');
  void box.offsetHeight;
  box.classList.remove('still');
});

/** Parts that can still be there in the next bubble, by what they say. Then they stay the same element:
 * they may be scrolling it, or have the focus or a selection in it. */
let kept = new Map<string, HTMLElement>();
let used = new Map<string, HTMLElement>();
function keep(name: string, make: () => HTMLElement) {
  const part = kept.get(name) ?? make();
  used.set(name, part);
  return part;
}

function draw(...content: Content[]) {
  const all = [...content, keep('corner', corner)].filter((c) => c instanceof Node);
  const inside = box.firstElementChild ?? box.appendChild(h('div'));
  for (const old of [...inside.childNodes]) if (!all.includes(old)) old.remove();
  // Moving an element would lose its scroll position, so only new ones are put in.
  all.forEach((part, i) => { if (inside.childNodes[i] !== part) inside.insertBefore(part, inside.childNodes[i] ?? null); });
  kept = used;
  used = new Map();
  fit();
}

/** The text that they opened. It stays open while its bubble changes. */
let opened: string | null = null;

/** One line of what was translated, to see whether that is right. A click shows all of it, and a way to copy it. */
const original = (marked: Marked, source: Source | null = null) => keep(`${source}: ${JSON.stringify(marked)}`, () => {
  const text = JSON.stringify(marked);
  const all = h('span');
  const words = h('button', { class: 'words', onclick: () => { opened = opened === text ? null : text; update(); fit(); } },
    source && h('b', {}, `${t(`bubble.${source}`)} `), all, icon('down'));
  const copy = copier(t('bubble.copyOriginal'), 'original');
  const line = h('div', { class: 'original' }, words);
  const update = () => {
    const open = opened === text;
    line.classList.toggle('open', open);
    all.replaceChildren(...(open ? formatted(marked) : [plain(marked)]));
    words.title = t(open ? 'bubble.showLess' : 'bubble.showAll');
    words.setAttribute('aria-expanded', String(open));
    if (open) line.append(copy);
    else copy.remove();
  };
  update();
  return line;
});
/** The translation. */
const translated = (text: Marked) =>
  keep(`text: ${JSON.stringify(text)}`, () => h('div', { class: 'text main-text' }, ...formatted(text)));
/** Where the translation will be: gray lines as long as those of the original, so that the bubble has
 * about the right size from the start. */
const expected = (text: Marked) => h('div', { class: 'text main-text expected', 'aria-hidden': 'true' }, ...outlined(text));

const openSettings = () => invoke('show_settings');
/** The line with the taxi, which also opens the settings. While it is busy, the road moves past it: the
 * taxi itself stays, because it is a button. The small drawing is pixel for pixel, so it is only for
 * screens at 100%. */
const status = (look: string, ...content: Content[]) =>
  h('div', { class: `status ${look}` },
    h('button', { class: 'taxi', title: t('bubble.settings'), 'aria-label': t('bubble.settings'), onclick: openSettings },
      h('img', { src: taxi, srcset: `${smallTaxi} 1x, ${taxi} 1.25x`, alt: '' })),
    look === 'busy' && road(),
    ...content);
/** The line under the text, with what they open in it. It stays the same while more comes under it. */
const foot = (about: unknown[], content: () => Content[]) =>
  keep(`foot: ${JSON.stringify(about)}`, () => h('div', { class: 'foot' }, status('', ...content())));
const tool = (name: string, picture: Node, act: (button: HTMLButtonElement) => unknown, word?: string) => {
  const button = h('button', { class: 'tool', title: name, 'aria-label': name, onclick: () => act(button) }, picture, word);
  return button;
};
const copier = (name: string, part: Part) => {
  const button = tool(name, icon('copy'), () => invoke('bubble_copy', { part }));
  button.dataset.copies = part;
  return button;
};
/** The button of the text that was copied just now. It has a tick for a moment. */
let ticked: HTMLElement | null = null;
let ticking = 0;
function untick() {
  clearTimeout(ticking);
  ticked?.replaceChildren(icon('copy'));
  ticked = null;
}
/** The app says how it went. If it failed, the text has to stay, because it may be the only one left. */
function copied({ part, failure }: { part: Part; failure: Failure | null }) {
  untick();
  box.querySelector('.uncopied')?.remove();
  if (failure) box.firstElementChild!.append(h('p', { class: 'uncopied', role: 'alert' }, icon('alert'), together(...failureText(failure))));
  else {
    ticked = box.querySelector<HTMLElement>(`[data-copies=${part}]`);
    ticked?.replaceChildren(icon('tick'));
    ticking = window.setTimeout(untick, 1500);
  }
  fit();
}
/** In every bubble, always in the same place. */
const corner = () =>
  h('div', { class: 'corner' },
    tool(t('bubble.settings'), icon('gear'), openSettings),
    tool(t('bubble.close'), icon('close'), () => invoke('bubble_close')));
const title = (mark: Content, text: string) => h('div', { class: 'title' }, mark, h('b', {}, text));
const action = (text: string, command: string, input = {}) =>
  h('div', { class: 'action' }, h('button', { class: 'main', onclick: () => invoke(command, input) }, text));

/** Which language to pick, and what for. For the language of the user they have their own names, so that
 * they can be read when the wrong one was picked. */
type Command = 'bubble_pick' | 'bubble_pick_to';

function languages(all: string[], few: number, command: Command = 'bubble_pick') {
  const list = h('div', { class: 'languages' });
  const byName = new Map(all.map((l) => [languageName(l, command === 'bubble_pick_to'), l]));
  const show = (names: string[]) =>
    list.replaceChildren(...names.map((name) => h('button', { onclick: () => invoke(command, { language: byName.get(name) }) }, name)));
  const showAll = () => {
    show(inOrder([...byName.keys()]));
    list.classList.add('all');
  };
  if (all.length <= few) {
    showAll();
    return list;
  }
  show([...byName.keys()].slice(0, few));
  list.append(h('button', { class: 'more', onclick: () => { showAll(); fit(); } }, t('bubble.more'), icon('down')));
  return list;
}

/** All languages, once somebody opened a list of them. */
let known: string[] = [];

/** A button with a language. It opens the list of the others, and closes it again. */
function picker(language: string | null, label: WhisperKey, other: string | null = null, command: Command = 'bubble_pick') {
  const name = language ? languageName(language) : t('bubble.unknown');
  let open = false;
  let list: HTMLElement | undefined;
  const pick = h('button', {
    class: 'pick',
    title: t('bubble.change'),
    'aria-label': t(label, { language: name }),
    'aria-expanded': 'false',
    onclick: async () => {
      open = !open;
      if (open) box.querySelector<HTMLElement>('.pick[aria-expanded="true"]')?.click(); // the other one
      pick.setAttribute('aria-expanded', String(open));
      if (!known.length) known = await invoke<string[]>('languages');
      const line = pick.closest('.status')!;
      let over = list?.nextElementSibling === line;
      list?.remove();
      list = languages(known.filter((l) => l !== language && l !== other), 999, command);
      // This one also changes what WordTaxi itself speaks.
      if (command === 'bubble_pick_to') list.prepend(h('p', { class: 'soft' }, t('settings.languageHint')));
      if (open) {
        line.parentElement!.append(list);
        // The bubble above a text box grows upwards, and others too if there is no room under them.
        // Then a list under the button would push that away. They are 8 pixels apart.
        over = list.offsetHeight + 8 > room;
        if (over) line.before(list);
      }
      fit(over);
      if (open) list.scrollIntoView({ block: 'nearest' });
    },
  }, name, icon('down'));
  return pick;
}

/** Says why a letter may be wrong: on hover, and after a click under the line that it is in. */
function about(canSelect: boolean) {
  const why = canSelect ? t('bubble.screenSelect') : t('bubble.screenAdd', { worksIn: t('settings.worksIn') });
  const button = h('button', {
    class: 'tool',
    title: why,
    'aria-label': t('bubble.aboutScreen'),
    'aria-expanded': 'false',
    onclick: () => {
      const line = button.closest('.status')!;
      const old = line.parentElement!.querySelector('.why');
      button.setAttribute('aria-expanded', String(!old));
      if (old) old.remove();
      else line.after(h('p', { class: 'soft why' }, why));
      fit();
    },
  }, icon('info'));
  return button;
}

/** The reply is for sending, so it has the same look as the text to copy when typing wasn't safe. */
function replied(reply: Reply): Content[] {
  switch (reply.state) {
    case 'busy':
      return [h('div', { class: 'status busy' }, road(), t('bubble.writingReply'))]; // the taxi is in the line above
    case 'failed':
      return [h('div', { class: 'status says' }, together(...failureText(reply)))];
    case 'written':
      return [
        h('div', { class: 'reply' },
          h('p', { class: 'text' }, reply.text),
          reply.meaning && h('p', { class: 'soft meaning' }, reply.meaning),
          copier(t('bubble.copyReply'), 'reply')),
        reply.copied && h('div', { class: 'status says' }, h('b', {}, t('bubble.replyCopied')), ...fill('bubble.paste', { keys: keys('Ctrl+V') })),
      ];
  }
}

function show(bubble: Bubble) {
  const now = JSON.stringify('original' in bubble ? bubble.original : bubble);
  if (now !== subject) {
    subject = now;
    box.classList.remove('wide');
    box.style.removeProperty('--least');
  }
  // A longer reply gets more lines, not more width, because that would move what is there.
  box.classList.toggle('settled', bubble.kind === 'read' && bubble.reply !== null);
  switch (bubble.kind) {
    case 'working':
      return draw(
        bubble.original && original(bubble.original, bubble.source),
        bubble.original && bubble.doing === 'theirs' && expected(bubble.original),
        status('busy', t(`bubble.working.${bubble.doing}`)));
    case 'read': {
      const { reply, from, to, source, canSelect, canReply } = bubble;
      const line = foot([from, to, source, canSelect, canReply], () => [
          picker(from, 'bubble.changeFrom', to), road(), icon('to'),
          picker(to, 'bubble.changeTo', from, 'bubble_pick_to'),
          h('span', { class: 'tools' },
            source === 'screen' && about(canSelect),
            copier(t('bubble.copyTranslation'), 'text'),
            canReply && tool('', icon('reply'), (button) => {
              button.disabled = true;
              void invoke('bubble_reply');
            }, t('bubble.reply'))),
      ]);
      const button = line.querySelector('.icon-reply')?.closest('button');
      if (button) {
        button.title = t(reply?.state === 'written' ? 'bubble.writeAnother' : 'bubble.writeReply');
        button.setAttribute('aria-label', button.title);
        button.disabled = reply?.state === 'busy';
      }
      return draw(original(bubble.original, source), translated(bubble.text), line, ...(reply ? replied(reply) : []));
    }
    case 'same':
      return draw(original(bubble.original, bubble.source),
        foot([bubble.to, bubble.source, bubble.canSelect], () => [
          ...fill('bubble.alreadyIn', { language: picker(bubble.to, 'bubble.changeAlready') }),
          bubble.source === 'screen' && h('span', { class: 'tools' }, about(bubble.canSelect)),
        ]));
    case 'ask':
      return draw(
        title(false, t('bubble.whichLanguage', { chat: apart(bubble.chat) })),
        languages(bubble.first, 5),
        status('', t(bubble.wholeApp ? 'bubble.askedForAll' : 'bubble.askedOnce', { chat: bubble.chat })));
    case 'written':
      return draw(
        original(bubble.original),
        foot([bubble.to, bubble.from, bubble.undo], () => [
          ...fill('bubble.nowIn', { language: picker(bubble.to, 'bubble.changeNow', bubble.from) }),
          isOn(bubble.undo)
            ? h('span', { class: 'undo' }, ...fill(`bubble.undo.${bubble.undo.way}`, { keys: keys(bubble.undo.keys) }))
            : h('span', { class: 'tools' }, tool(t('bubble.undoNow'), icon('undo'), () => invoke('bubble_undo'), t('bubble.undoNow'))),
        ]));
    case 'offer': {
      const [what, why] = offerText(bubble.why, bubble.mine);
      return draw(
        title(icon('alert'), what),
        h('p', { class: 'under' }, why),
        h('p', { class: 'text main-text copy' }, bubble.text),
        action(t(bubble.mine ? 'bubble.copyMine' : 'bubble.copyTranslation'), 'bubble_copy', { part: 'text' }));
    }
    case 'note': {
      const [what, todo] = failureText(bubble);
      if (isHint(bubble.code)) return draw(status('says', together(what, todo)));
      return draw(
        title(icon('alert'), what),
        todo && h('p', { class: 'under' }, todo),
        bubble.fix && action(t('bubble.openSettings'), 'show_settings'));
    }
  }
}

/** What is in the bubble, to say it again in another language. */
let last: Bubble | null = null;
/** It is closed, so nothing in it needs to move, and nobody has to find what they read there. */
function clear() {
  untick();
  kept.clear();
  box.replaceChildren();
  box.classList.remove('wide');
  box.style.removeProperty('--least');
  last = opened = null;
  subject = '';
}
subscribe(() => {
  kept.clear();
  const places = scrolled();
  if (last) show(last);
  places();
});
await Promise.all([
  listen<Bubble & { number: number } | null>('bubble', ({ payload }) => {
    if (!payload) return clear();
    number = payload.number;
    last = payload;
    show(payload);
  }),
  listen<Parameters<typeof copied>[0]>('copied', ({ payload }) => copied(payload)),
  listen<number>('room', ({ payload }) => { room = payload; }),
  listen<string>('language', ({ payload }) => speak(payload)),
]);
// Even if it can't have the words of that language, it has the English ones.
await invoke<string>('my_language').then(speak).catch(() => {});
void invoke('bubble_ready');
