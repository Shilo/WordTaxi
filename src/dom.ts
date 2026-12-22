type Child = Node | string | false | null | undefined;

/** Makes an element. Properties that start with "on" become listeners. */
export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  properties: Partial<Record<string, unknown>> = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(properties)) {
    if (value === undefined || value === false) continue;
    if (name.startsWith('on')) element.addEventListener(name.slice(2), value as EventListener);
    else element.setAttribute(name, value === true ? '' : String(value));
  }
  element.append(...children.filter((c) => c !== false && c != null) as (Node | string)[]);
  return element;
}

export const keys = (shortcut: string) => h('kbd', {}, shortcut.replaceAll('+', ' '));
