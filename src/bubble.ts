import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { h, keys } from './dom';
import { failureText, fixedInSettings, offers } from './text';

export type Bubble =
  | { kind: 'working' }
  | { kind: 'read'; from: string | null; to: string; text: string; seen: boolean }
  | { kind: 'same'; to: string }
  | { kind: 'ask'; chat: string; wholeApp: boolean; first: string[] }
  | { kind: 'written'; from: string; to: string; original: string; shortcut: string }
  | { kind: 'offer'; why: string; to: string; text: string }
  | { kind: 'note'; code: string; detail: string };

const box = document.getElementById('bubble')!;
let number = 0;
/** Room around the bubble for its shadow. */
const EDGE = 10;

/** Asks the app to make the window as big as the bubble and show it. */
function fit() {
  const { width, height } = box.getBoundingClientRect();
  void invoke('bubble_fit', { number, width: width + 2 * EDGE, height: height + 2 * EDGE });
}

function draw(...content: Parameters<typeof h>[2][]) {
  box.replaceChildren(h('div', {}, ...content));
  fit();
}

const line = (...content: Parameters<typeof h>[2][]) => h('div', { class: 'line' }, ...content);
const close = () =>
  h('button', { class: 'close', 'aria-label': 'Close', onclick: () => invoke('bubble_close') }, '×');

function languages(all: string[], few: number) {
  const list = h('div', { class: 'languages' });
  const fill = (shown: string[]) =>
    list.replaceChildren(
      ...shown.map((l) => h('button', { onclick: () => invoke('bubble_pick', { language: l }) }, l)),
    );
  fill(all.slice(0, few));
  if (all.length > few) {
    const more = () => {
      fill([...all.slice(0, few), ...all.slice(few).sort()]);
      list.classList.add('all');
      fit();
    };
    list.append(h('button', { class: 'more', onclick: more }, 'More…'));
  }
  return list;
}

let known: string[] = [];

function show(bubble: Bubble) {
  switch (bubble.kind) {
    case 'working':
      return draw(line('Translating…'));
    case 'read':
      return draw(
        line(
          bubble.from ? `${bubble.from} to ${bubble.to}` : `Into ${bubble.to}`,
          bubble.seen && h('span', { class: 'end' }, 'Read off the screen'),
        ),
        h('p', {}, bubble.text),
      );
    case 'same':
      return draw(line(`Already in ${bubble.to}`));
    case 'ask':
      known = bubble.first;
      return draw(
        line(h('b', {}, `Which language for ${bubble.chat}?`), close()),
        line(bubble.wholeApp
          ? `${bubble.chat} doesn't say which chat is open, so this is for all of them. You can change it each time.`
          : "You're asked once per chat."),
        languages(bubble.first, 5),
      );
    case 'written': {
      const others = () => [...known, bubble.to].filter((l, i, all) => l !== bubble.from && all.indexOf(l) === i);
      const change = h(
        'button',
        {
          class: 'change',
          'aria-label': `Written in ${bubble.to}. Change the language`,
          onclick: async () => {
            if (known.length < 10) known = await invoke<string[]>('languages');
            box.firstElementChild!.append(languages(others().filter((l) => l !== bubble.to), 999));
            box.querySelector('.languages')!.classList.add('all');
            change.disabled = true;
            fit();
          },
        },
        bubble.to,
      );
      return draw(
        line(h('span', {}, `${bubble.from} to `, change), h('span', { class: 'end' }, keys(bubble.shortcut), ' puts your text back')),
        bubble.original && h('p', { class: 'original' }, bubble.original),
      );
    }
    case 'offer':
      return draw(
        line(h('span', {}, offers[bubble.why]), close()),
        h('p', {}, bubble.text),
        h('div', { class: 'actions' }, h('button', { class: 'main', onclick: () => invoke('bubble_copy') }, 'Copy')),
      );
    case 'note':
      return draw(
        line(h('span', {}, failureText(bubble))),
        fixedInSettings(bubble.code) &&
          h('div', { class: 'actions' }, h('button', { class: 'main', onclick: () => invoke('show_settings') }, 'Open settings')),
      );
  }
}

void listen<Bubble & { number: number }>('bubble', ({ payload }) => {
  number = payload.number;
  show(payload);
});
