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
  to: 'M6 4l4 4-4 4',
  back: 'M10 4L6 8l4 4',
  tick: 'M3.5 8.5l3 3 6-7',
  copy: 'M6 5.5h7.5V14H6ZM10 5.5V2H2.5v8.5H6',
  undo: 'M6.5 3L3 6.5 6.5 10M3 6.5h6.5a3.5 3.5 0 0 1 0 7H7',
  enter: 'M13 3.5v4a2 2 0 0 1-2 2H3.5M6.5 6l-3.5 3.5L6.5 13',
  download: 'M8 2.5v8M4.5 7L8 10.5 11.5 7M3 13.5h10',
  sun: 'M8 5.2a2.8 2.8 0 1 0 0 5.6 2.8 2.8 0 0 0 0-5.6ZM8 1.2v1.3M8 13.5v1.3M1.2 8h1.3M13.5 8h1.3M3.2 3.2l.9.9M11.9 11.9l.9.9M3.2 12.8l.9-.9M11.9 4.1l.9-.9',
  moon: 'M13.4 9.7A5.8 5.8 0 0 1 6.3 2.6a5.8 5.8 0 1 0 7.1 7.1Z',
  globe: 'M14 8A6 6 0 1 1 2 8a6 6 0 0 1 12 0ZM2 8h12M8 2c2 1.7 2.8 3.7 2.8 6s-.8 4.3-2.8 6c-2-1.7-2.8-3.7-2.8-6S6 3.7 8 2Z',
  github: 'M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.3-5.466-1.332-5.466-5.93 0-1.31.465-2.38 1.235-3.22-.135-.303-.54-1.523.105-3.176 0 0 1.005-.322 3.3 1.23.96-.267 1.98-.399 3-.405 1.02.006 2.04.138 3 .405 2.28-1.552 3.285-1.23 3.285-1.23.645 1.653.24 2.873.12 3.176.765.84 1.23 1.91 1.23 3.22 0 4.61-2.805 5.625-5.475 5.92.42.36.81 1.096.81 2.22 0 1.606-.015 2.896-.015 3.286 0 .315.21.69.825.57C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12', // a filled shape of 24 by 24
};

export function icon(name: keyof typeof icons) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', name === 'github' ? '0 0 24 24' : '0 0 16 16');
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
