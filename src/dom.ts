import { any, has } from './i18n';

type Child = Node | string | false | null | undefined;

/** Makes an element. Properties that start with "on" become listeners. */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  properties: Partial<Record<string, unknown>> = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  if (element instanceof HTMLButtonElement) element.type = 'button'; // never submits a form by accident
  for (const [name, value] of Object.entries(properties)) {
    if (value === undefined || value === false) continue;
    if (name.startsWith('on')) element.addEventListener(name.slice(2), value as EventListener);
    else element.setAttribute(name, value === true ? '' : String(value));
  }
  element.append(...children.filter((c) => c !== false && c != null) as (Node | string)[]);
  return element;
}

const icons = {
  close: 'M4 4l8 8M12 4l-8 8',
  down: 'M4 6l4 4 4-4',
  back: 'M13 8H3M7 4L3 8l4 4',
  pen: 'M3 13l.6-2.8L10.8 3l2.2 2.2-7.2 7.2ZM9.2 4.6l2.2 2.2',
  out: 'M6 4h6v6M12 4L4 12',
  to: 'M6 4l4 4-4 4',
  file: 'M9.25 1.75H4.5a1 1 0 0 0-1 1v10.5a1 1 0 0 0 1 1h7a1 1 0 0 0 1-1V5ZM9.25 1.75V5h3.25M6 8.25h4M6 11h4',
  tick: 'M3.5 8.5l3 3 6-7',
  copy: 'M6 5.5h7.5V14H6ZM10 5.5V2H2.5v8.5H6',
  reply: 'M6.5 3.5L2.5 7.5l4 4M2.5 7.5H9a4.5 4.5 0 0 1 4.5 4.5v1',
  undo: 'M5.5 2.5L2.5 5.5l3 3M2.5 5.5H9a4 4 0 0 1 0 8H5',
  info: 'M14 8A6 6 0 1 1 2 8a6 6 0 0 1 12 0ZM8 7.3v3.7M8 4.8v.2',
  gear: 'M6.7 3.2L6.9 1.4L9.1 1.4L9.3 3.2L10.5 3.6L11.9 2.5L13.5 4.1L12.4 5.5L12.8 6.7L14.6 6.9L14.6 9.1L12.8 9.3L12.4 10.5L13.5 11.9L11.9 13.5L10.5 12.4L9.3 12.8L9.1 14.6L6.9 14.6L6.7 12.8L5.5 12.4L4.1 13.5L2.5 11.9L3.6 10.5L3.2 9.3L1.4 9.1L1.4 6.9L3.2 6.7L3.6 5.5L2.5 4.1L4.1 2.5L5.5 3.6ZM10 8a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z',
  // A filled circle with the "!" left open.
  alert: 'M8 .8a7.2 7.2 0 1 0 0 14.4A7.2 7.2 0 0 0 8 .8ZM7 4h2v5.2H7ZM7 10.6h2v2H7Z',
};

export function icon(name: keyof typeof icons) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 16 16');
  svg.setAttribute('class', `icon icon-${name}`);
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', icons[name]);
  svg.append(path);
  return svg;
}

/** The dashed line that the words travel along. */
export const road = () => h('span', { class: 'road', 'aria-hidden': 'true' });

/** Keeps someone's words in their own direction, such as Hebrew inside a sentence in English. */
export const apart = (text: string) => `\u2068${text}\u2069`;

export type Way = 'twice' | 'hold' | 'once';
/** What the user does to get a translation. When it is off, the keys stay for when they want them back. */
export interface Gesture { way: Way | 'off'; keys: string }
export const isOn = (gesture: Gesture): gesture is Gesture & { way: Way } => gesture.way !== 'off';

/** As they are called on the user's keyboard: "Strg" in German. */
const named = (shortcut: string) => shortcut.split('+').map((key) => (has(`keys.${key}`) ? any.t(`keys.${key}`) : key));
export const keyNames = (shortcut: string) => named(shortcut).join('+');
export const keys = (shortcut: string) =>
  h('span', { class: 'keys', dir: 'ltr' }, ...named(shortcut).flatMap((k, i) => [i > 0 && '+', h('kbd', {}, k)]));
