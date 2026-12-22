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
type Source = 'message' | 'selection' | 'screen';
export type Bubble =
  | { kind: 'working'; doing: 'theirs' | 'mine' | 'undo'; original: string | null }
  | { kind: 'read'; original: string; from: string | null; to: string; text: string; source: Source; canSelect: boolean; canReply: boolean; reply: Reply | null }
  | { kind: 'same'; original: string; to: string; source: Source; canSelect: boolean }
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
  box.replaceChildren(h('div', {}, ...content, corner()));
  fit();
}

/** The text that they opened. It stays open while its bubble changes. */
let opened: string | null = null;

/** Before the text that was translated. */
const sources: Record<Source, string> = { message: 'Message: ', selection: 'Selected: ', screen: 'On screen: ' };

/** One line of what was translated, to see whether that is right. A click shows all of it, and a way to copy it. */
function original(text: string, source?: Source) {
  const open = opened === text;
  const toggle = () => {
    opened = open ? null : text;
    const now = original(text, source);
    line.replaceWith(now);
    now.querySelector('button')!.focus();
    fit();
  };
  const line = h('div', { class: open ? 'original open' : 'original' },
    h('button', { class: 'words', title: open ? 'Show one line' : 'Show all of it', 'aria-expanded': String(open), onclick: toggle },
      source && h('b', {}, sources[source]), h('span', {}, text), icon('down')),
    open && copier('Copy original', 'bubble_copy_original'));
  return line;
}

/** The line with the taxi. The small drawing is pixel for pixel, so it is only for screens at 100%. */
const status = (look: string, ...content: Content[]) =>
  h('div', { class: `status ${look}` }, h('img', { src: taxi, srcset: `${smallTaxi} 1x, ${taxi} 1.25x`, alt: '' }), ...content);
const tool = (name: string, picture: Node, act: (button: HTMLButtonElement) => unknown, word?: string) => {
  const button = h('button', { class: 'tool', title: name, 'aria-label': name, onclick: () => act(button) }, picture, word);
  return button;
};
const copier = (name: string, command: string) => tool(name, icon('copy'), (button) => {
  void invoke(command);
  button.replaceChildren(icon('tick'));
  setTimeout(() => button.replaceChildren(icon('copy')), 1500);
});
/** In every bubble, always in the same place. */
const corner = () =>
  h('div', { class: 'corner' },
    tool('Settings', icon('gear'), () => invoke('show_settings')),
    tool('Close', icon('close'), () => invoke('bubble_close')));
const title = (mark: Content, text: string) => h('div', { class: 'title' }, mark, h('b', {}, text));
const action = (text: string, command: string) =>
  h('div', { class: 'action' }, h('button', { class: 'main', onclick: () => invoke(command) }, text));

function languages(all: string[], few: number, command = 'bubble_pick') {
  const list = h('div', { class: 'languages' });
  const fill = (shown: string[]) =>
    list.replaceChildren(...shown.map((l) => h('button', { onclick: () => invoke(command, { language: l }) }, l)));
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

/** All languages, once somebody opened a list of them. */
let known: string[] = [];

/** A button with a language. It opens the list of the others, and closes it again. */
function picker(language: string, label: string, others: string[] = [], command = 'bubble_pick') {
  let open = false;
  let list: HTMLElement | undefined;
  const pick = h('button', {
    class: 'pick',
    title: 'Change the language',
    'aria-label': `${label} ${language}. Change the language`,
    'aria-expanded': 'false',
    onclick: async () => {
      open = !open;
      if (open) box.querySelector<HTMLElement>('.pick[aria-expanded="true"]')?.click(); // the other one
      pick.setAttribute('aria-expanded', String(open));
      if (!known.length) known = await invoke<string[]>('languages');
      list?.remove();
      list = languages(known.filter((l) => l !== language && !others.includes(l)), 999, command);
      if (open) pick.closest('#bubble > div')?.append(list);
      fit();
    },
  }, language, icon('down'));
  return pick;
}

/** Says why a letter may be wrong: on hover, and after a click under the line that it is in. */
function about(canSelect: boolean) {
  const why = "This app didn't share the text, so WordTaxi read it from a picture of your screen. A letter may be wrong. For the exact text, "
    + (canSelect ? 'select it first, then translate.' : 'add this app to “Works in” in the settings. Then you can select the text first.');
  const button = h('button', {
    class: 'tool',
    title: why,
    'aria-label': 'About text from your screen',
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
      return draw(original(bubble.original, bubble.source), h('p', { class: 'text' }, bubble.text),
        status('', 'From', picker(bubble.from ?? 'Unknown', 'From', [bubble.to]),
          'to', picker(bubble.to, 'To', bubble.from ? [bubble.from] : [], 'bubble_pick_to'),
          h('span', { class: 'tools' },
            bubble.source === 'screen' && about(bubble.canSelect),
            copier('Copy translation', 'bubble_copy'),
            bubble.canReply && tool(bubble.reply?.state === 'copied' ? 'Write another reply and copy it' : 'Write a reply and copy it', icon('reply'), (button) => {
              button.disabled = true;
              void invoke('bubble_reply');
            }, 'Reply'))),
        ...(bubble.reply ? replied(bubble.reply) : []));
    case 'same':
      return draw(original(bubble.original, bubble.source),
        status('', 'This is already in', picker(bubble.to, 'This is already in'), bubble.source === 'screen' && h('span', { class: 'tools' }, about(bubble.canSelect))));
    case 'ask':
      return draw(
        title(false, `Which language for ${apart(bubble.chat)}?`),
        languages(bubble.first, 5),
        status('', `${bubble.wholeApp ? `This is for all chats in ${bubble.chat}.` : "You're asked once per chat."} You can change it later.`));
    case 'written':
      return draw(
        original(bubble.original),
        status('', 'Now in', picker(bubble.to, 'Now in', [bubble.from]), h('span', { class: 'undo' }, ways[bubble.undo.way], keys(bubble.undo.keys), 'to undo')));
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
        title(icon('alert'), what),
        todo && h('p', { class: 'under' }, todo),
        bubble.fix && action('Open settings', 'show_settings'));
    }
  }
}

void listen<Bubble & { number: number }>('bubble', ({ payload }) => {
  number = payload.number;
  show(payload);
});
