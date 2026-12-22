import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import taxi from '../src-tauri/icons/icon.svg';
import smallTaxi from '../src-tauri/icons/icon-small.svg';
import { apart, h, icon, keys, ways, type Gesture } from './dom';
import { failureText, isHint, offerText, type Failure } from './text';

type Reply =
  | { state: 'busy' }
  | { state: 'copied'; text: string; meaning: string }
  | ({ state: 'failed' } & Failure);
export type Bubble =
  | { kind: 'working'; doing: 'theirs' | 'mine' | 'undo'; original: string | null }
  | { kind: 'read'; original: string; from: string | null; to: string; text: string; seen: boolean; canReply: boolean; reply: Reply | null }
  | { kind: 'same'; original: string; to: string }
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
  const line = box.querySelector<HTMLButtonElement>('.original[aria-expanded=false]');
  if (line) {
    const words = line.firstElementChild!;
    line.disabled = words.scrollWidth <= words.clientWidth && !words.textContent!.includes('\n'); // all of it is there
  }
  fit();
}

/** The message that they opened. It stays open while its bubble changes. */
let opened: string | null = null;

/** One line of the message itself, to see whether the right thing was translated. A click shows all of it. */
function original(text: string) {
  const line = h('button', { class: 'original', onclick: () => { open(opened !== text); fit(); } }, h('span', {}, text), icon('down'));
  const open = (all: boolean) => {
    opened = all ? text : null;
    line.setAttribute('aria-expanded', String(all));
    line.title = all ? 'Show one line' : 'Show the whole message';
  };
  open(opened === text);
  return line;
}

/** The line with the taxi. The small drawing is pixel for pixel, so it is only for screens at 100%. */
const status = (look: string, ...content: Content[]) =>
  h('div', { class: `status ${look}` }, h('img', { src: taxi, srcset: `${smallTaxi} 1x, ${taxi} 1.25x`, alt: '' }), ...content);
const tool = (name: string, picture: Node, act: (button: HTMLButtonElement) => unknown, word?: string) => {
  const button = h('button', { class: 'tool', title: name, 'aria-label': name, onclick: () => act(button) }, picture, word);
  return button;
};
const close = () => tool('Close', icon('close'), () => invoke('bubble_close'));
const title = (mark: Content, text: string, closes = true) =>
  h('div', { class: 'title' }, mark, h('b', {}, text), closes && close());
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

/** A button with a language. It opens the list of the others. */
function picker(language: string, label: string, ...others: string[]) {
  const pick = h('button', {
    class: 'pick',
    title: 'Change the language',
    'aria-label': `${label} ${language}. Change the language`,
    onclick: async () => {
      pick.disabled = true;
      if (known.length < 10) known = await invoke<string[]>('languages');
      box.firstElementChild!.append(languages(known.filter((l) => l !== language && !others.includes(l)), 999));
      fit();
    },
  }, language, icon('down'));
  return pick;
}

const working = { theirs: 'Translating this message…', mine: 'Translating your text…', undo: 'Putting your text back…' };

/** The reply is for sending, so it has the same look as the text to copy when typing wasn't safe. */
function replied(reply: Reply): Content[] {
  switch (reply.state) {
    case 'busy':
      return [status('busy', 'Writing a reply…')];
    case 'failed':
      return [h('div', { class: 'status says' }, failureText(reply).join(' ').trim())];
    case 'copied':
      return [
        h('div', { class: 'reply' },
          h('p', { class: 'text' }, reply.text),
          reply.meaning && h('p', { class: 'soft meaning' }, reply.meaning)),
        h('div', { class: 'status says' }, h('b', {}, 'Reply copied.'), 'Paste it with', keys('Ctrl+V')),
      ];
  }
}

function show(bubble: Bubble) {
  switch (bubble.kind) {
    case 'working':
      return draw(bubble.original && original(bubble.original), status('busy', working[bubble.doing]));
    case 'read':
      return draw(original(bubble.original), h('p', { class: 'text' }, bubble.text),
        status('', 'From', picker(bubble.from ?? 'Unknown', 'From', bubble.to),
          bubble.seen && h('span', { title: 'A letter may be wrong. For the exact text, select it first.' }, 'read off screen'),
          h('span', { class: 'tools' },
            tool('Copy translation', icon('copy'), (button) => {
              void invoke('bubble_copy');
              button.replaceChildren(icon('tick'));
              setTimeout(() => button.replaceChildren(icon('copy')), 1500);
            }),
            bubble.canReply && tool(bubble.reply?.state === 'copied' ? 'Write another reply and copy it' : 'Write a reply and copy it', icon('reply'), (button) => {
              button.disabled = true;
              void invoke('bubble_reply');
            }, 'Reply'),
            close())),
        ...(bubble.reply ? replied(bubble.reply) : []));
    case 'same':
      return draw(original(bubble.original), status('', 'This is already in', picker(bubble.to, 'This is already in'), h('span', { class: 'tools' }, close())));
    case 'ask':
      known = bubble.first;
      return draw(
        title(false, `Which language for ${apart(bubble.chat)}?`),
        languages(bubble.first, 5),
        status('', `${bubble.wholeApp ? `This is for all chats in ${bubble.chat}.` : "You're asked once per chat."} You can change it later.`));
    case 'written':
      return draw(
        h('div', { class: 'line' },
          status('', 'Now in', picker(bubble.to, 'Now in', bubble.from), h('span', { class: 'undo' }, ways[bubble.undo.way], keys(bubble.undo.keys), 'to undo')),
          h('span', { class: 'tools' }, close())),
        bubble.original && h('p', { class: 'wrote' }, h('span', {}, 'You wrote: '), h('bdi', {}, bubble.original)));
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

void listen<Bubble & { number: number }>('bubble', ({ payload }) => {
  number = payload.number;
  show(payload);
});
