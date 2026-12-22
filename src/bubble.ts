import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import taxi from '../src-tauri/icons/icon-small.svg';
import { apart, h, icon, keys, ways, type Gesture } from './dom';
import { failureText, isHint, offerText } from './text';

export type Bubble =
  | { kind: 'working' }
  | { kind: 'read'; from: string | null; to: string; text: string; seen: boolean }
  | { kind: 'same'; to: string }
  | { kind: 'ask'; chat: string; wholeApp: boolean; first: string[] }
  | { kind: 'written'; from: string; to: string; original: string; undo: Gesture }
  | { kind: 'offer'; why: string; mine: boolean; text: string }
  | { kind: 'note'; code: string; detail: string; fix: boolean };
type Content = Parameters<typeof h>[2];

const box = document.getElementById('bubble')!;
let number = 0;
/** Room around the bubble for its shadow. */
const EDGE = 10;

/** Asks the app to make the window as big as the bubble and show it. */
function fit() {
  const { width, height } = box.getBoundingClientRect();
  void invoke('bubble_fit', { number, width: width + 2 * EDGE, height: height + 2 * EDGE });
}

function draw(...content: Content[]) {
  box.replaceChildren(h('div', {}, ...content));
  fit();
}

/** The line with the taxi. */
const status = (look: string, ...content: Content[]) =>
  h('div', { class: `status ${look}` }, h('img', { src: taxi, alt: '' }), ...content);
const title = (mark: Content, text: string, closes = true) =>
  h('div', { class: 'title' }, mark, h('b', {}, text),
    closes && h('button', { class: 'close', 'aria-label': 'Close', onclick: () => invoke('bubble_close') }, icon('close')));
const action = (text: string, command: string) =>
  h('div', { class: 'action' }, h('button', { class: 'main', onclick: () => invoke(command) }, text));

function languages(all: string[], few: number) {
  const list = h('div', { class: 'languages' });
  const fill = (shown: string[]) =>
    list.replaceChildren(...shown.map((l) => h('button', { onclick: () => invoke('bubble_pick', { language: l }) }, l)));
  const showAll = () => {
    fill([...all].sort());
    list.classList.add('all');
  };
  if (all.length <= few) {
    showAll();
    return list;
  }
  fill(all.slice(0, few));
  list.append(h('button', { class: 'more', onclick: () => { showAll(); fit(); } }, 'More', icon('down')));
  return list;
}

let known: string[] = [];

function show(bubble: Bubble) {
  switch (bubble.kind) {
    case 'working':
      return draw(status('busy', 'Translating…'));
    case 'read':
      return draw(h('p', { class: 'text' }, bubble.text),
        status('', (bubble.from ? `From ${bubble.from}` : `Into ${bubble.to}`) + (bubble.seen ? ', read from your screen' : '')));
    case 'same':
      return draw(status('', `This is already in ${bubble.to}`));
    case 'ask':
      known = bubble.first;
      return draw(
        title(false, `Which language for ${apart(bubble.chat)}?`),
        languages(bubble.first, 5),
        status('', `${bubble.wholeApp ? `This is for all chats in ${bubble.chat}.` : "You're asked once per chat."} You can change it later.`));
    case 'written': {
      const pick = h('button', {
        class: 'pick',
        'aria-label': `Now in ${bubble.to}. Change the language`,
        onclick: async () => {
          pick.disabled = true;
          if (known.length < 10) known = await invoke<string[]>('languages');
          box.firstElementChild!.append(languages(known.filter((l) => l !== bubble.from && l !== bubble.to), 999));
          fit();
        },
      }, bubble.to, icon('down'));
      return draw(
        status('', 'Now in', pick, h('span', { class: 'undo' }, ways[bubble.undo.way], keys(bubble.undo.keys), 'to undo')),
        bubble.original && h('p', { class: 'wrote' }, h('span', {}, 'You wrote: '), h('bdi', {}, bubble.original)));
    }
    case 'offer': {
      const [what, why] = offerText(bubble.why, bubble.mine);
      return draw(
        title(icon('alert'), what),
        h('p', { class: 'under' }, why),
        h('p', { class: 'text copy' }, bubble.text),
        action(bubble.mine ? 'Copy your text' : 'Copy translation', 'bubble_copy'));
    }
    case 'note': {
      const [what, todo] = failureText(bubble);
      if (isHint(bubble.code)) return draw(status('says', [what, todo].join(' ').trim()));
      return draw(
        title(icon('alert'), what, bubble.fix),
        todo && h('p', { class: 'under' }, todo),
        bubble.fix && action('Open settings', 'show_settings'));
    }
  }
}

// With one shortcut for both, it doesn't undo while the user points at a message.
void listen<boolean>('undoable', ({ payload }) => {
  box.querySelector<HTMLElement>('.undo')?.style.setProperty('visibility', payload ? 'visible' : 'hidden');
});
void listen<Bubble & { number: number }>('bubble', ({ payload }) => {
  number = payload.number;
  show(payload);
});
