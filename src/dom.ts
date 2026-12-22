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
  file: 'M9.25 1.75H4.5a1 1 0 0 0-1 1v10.5a1 1 0 0 0 1 1h7a1 1 0 0 0 1-1V5ZM9.25 1.75V5h3.25M6 8.25h4M6 11h4',
  tick: 'M3.5 8.5l3 3 6-7',
  copy: 'M6 5.5h7.5V14H6ZM10 5.5V2H2.5v8.5H6',
  reply: 'M6.5 3.5L2.5 7.5l4 4M2.5 7.5H9a4.5 4.5 0 0 1 4.5 4.5v1',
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

/** Keeps someone's words in their own direction, such as Hebrew, inside a sentence in English. */
export const apart = (text: string) => `\u2068${text}\u2069`;

export type Way = 'twice' | 'hold' | 'once';
/** What the user does to get a translation. */
export interface Gesture { way: Way; keys: string }
export const ways: Record<Way, string> = { twice: 'Double-tap', hold: 'Hold', once: 'Press' };

export const keys = (shortcut: string) =>
  h('span', { class: 'keys' }, ...shortcut.split('+').flatMap((k, i) => [i > 0 && '+', h('kbd', {}, k)]));
