type Child = Node | string | false | null | undefined;

/** Makes an element. Properties that start with "on" become listeners. As in the app's src/dom.ts, which
 * can't be used here because it brings the app's 40 languages with it. */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  properties: Record<string, unknown> = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  if (element instanceof HTMLButtonElement) element.type = 'button';
  for (const [name, value] of Object.entries(properties)) {
    if (value === undefined || value === false || value === null) continue;
    if (name.startsWith('on')) element.addEventListener(name.slice(2), value as EventListener);
    else element.setAttribute(name, value === true ? '' : String(value));
  }
  element.append(...children.filter((c) => c !== false && c != null) as (Node | string)[]);
  return element;
}

/** The app's drawings, and a few in the same hand. */
const icons = {
  tap: 'M6.4 9.6V3.2a1.3 1.3 0 0 1 2.6 0v4.1l3.1.7a1.7 1.7 0 0 1 1.3 1.9l-.4 2.7a2.1 2.1 0 0 1-2.1 1.8H8.3a2.7 2.7 0 0 1-2.1-1L3 9.9a1.15 1.15 0 0 1 1.7-1.5Z',
  close: 'M4 4l8 8M12 4l-8 8',
  down: 'M4 6l4 4 4-4',
  out: 'M6 4h6v6M12 4L4 12',
  tick: 'M3.5 8.5l3 3 6-7',
  copy: 'M6 5.5h7.5V14H6ZM10 5.5V2H2.5v8.5H6',
  undo: 'M6.5 3L3 6.5 6.5 10M3 6.5h6.5a3.5 3.5 0 0 1 0 7H7',
  enter: 'M13 3.5v4a2 2 0 0 1-2 2H3.5M6.5 6l-3.5 3.5L6.5 13',
  download: 'M8 2.5v8M4.5 7L8 10.5 11.5 7M3 13.5h10',
  sun: 'M8 5.2a2.8 2.8 0 1 0 0 5.6 2.8 2.8 0 0 0 0-5.6ZM8 1.2v1.3M8 13.5v1.3M1.2 8h1.3M13.5 8h1.3M3.2 3.2l.9.9M11.9 11.9l.9.9M3.2 12.8l.9-.9M11.9 4.1l.9-.9',
  moon: 'M13.4 9.7A5.8 5.8 0 0 1 6.3 2.6a5.8 5.8 0 1 0 7.1 7.1Z',
  globe: 'M14 8A6 6 0 1 1 2 8a6 6 0 0 1 12 0ZM2 8h12M8 2c2 1.7 2.8 3.7 2.8 6s-.8 4.3-2.8 6c-2-1.7-2.8-3.7-2.8-6S6 3.7 8 2Z',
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

/** A text with elements where its placeholders are, because their place differs between languages. */
export function fill(text: string, nodes: Record<string, Node>): (Node | string)[] {
  return text.split(/\{(\w+)\}/).map((part, i) => (i % 2 ? nodes[part] : part)).filter((part) => part !== '');
}

/** One element for each line of a message. */
export const lines = (text: string) => text.split('\n').map((line) => h('span', { class: 'line' }, line));
