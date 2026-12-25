import { h, icon } from './dom';
import { getLocale, language, LOCALES, nameOf, ownName, t } from './i18n';

/** The same setting as in the app: it decides what the page speaks and what messages are translated into.
 * The list also opens at "to English" in a bubble, as it does there. */
let opener: HTMLElement | null = null;
let list: HTMLElement | null = null;

function close(back = false) {
  list?.remove();
  list = null;
  opener?.setAttribute('aria-expanded', 'false');
  if (back) opener?.focus();
  opener = null;
}

/** Under the button, or above it if there is more room, and always whole on the screen. */
function place() {
  if (!list || !opener) return;
  const edge = 8;
  const at = opener.getBoundingClientRect();
  if (at.bottom < 0 || at.top > innerHeight) return close(); // they scrolled away from it
  list.style.maxHeight = '';
  const { width, height } = list.getBoundingClientRect();
  const under = innerHeight - at.bottom - 2 * edge;
  const over = at.top - 2 * edge;
  const down = height <= under || under >= over;
  // In a very low window it covers the button rather than showing only one language.
  const tall = Math.min(height, Math.max(down ? under : over, Math.min(160, innerHeight - 2 * edge)));
  const top = down ? at.bottom + edge : at.top - edge - tall;
  list.style.maxHeight = `${tall}px`;
  list.style.top = `${Math.max(edge, Math.min(top, innerHeight - edge - tall))}px`;
  list.style.left = `${Math.max(edge, Math.min(at.right - width, document.documentElement.clientWidth - width - edge))}px`;
}

function open(at: HTMLElement) {
  opener = at;
  const chosen = language.getChoice();
  /** The list stays until the language is there. If they went on to something else, it is gone by then,
   * and the focus stays with them. */
  const pick = (id?: string) => async () => {
    const mine = list!;
    problem.textContent = '';
    const worked = await (id ? language.setLocale(id) : language.resetLocale().then(() => true));
    if (list !== mine || worked === undefined) return; // closed, or they have picked another one since
    if (!worked) {
      problem.textContent = t('head.notLoaded');
      return place();
    }
    close();
    // The page was drawn again, so this is a new button.
    document.getElementById(at.id)?.focus({ preventScroll: true });
  };
  const problem = h('p', { role: 'alert' });
  const option = (own: string, isChosen: boolean, id?: string) =>
    h('button', { role: 'menuitemradio', 'aria-checked': String(isChosen), lang: id, tabindex: -1, onclick: pick(id) },
      h('span', {}, own), isChosen && icon('tick'));
  list = h('div', { class: 'languages', role: 'menu', 'aria-label': t('head.yourLanguage') },
    option(t('head.automatic'), !chosen),
    ...LOCALES.map((id) => option(ownName(id), chosen === id, id)),
    problem);
  list.addEventListener('keydown', keys);
  document.body.append(list);
  at.setAttribute('aria-expanded', 'true');
  place();
  const items = [...list.querySelectorAll('button')];
  (items.find((item) => item.getAttribute('aria-checked') === 'true') ?? items[0]).focus({ preventScroll: true });
  document.activeElement?.scrollIntoView({ block: 'nearest', behavior: 'instant' });
}

function keys(event: KeyboardEvent) {
  const items = [...list!.querySelectorAll('button')];
  const now = items.indexOf(document.activeElement as HTMLButtonElement);
  const go = (to: number) => { event.preventDefault(); items[(to + items.length) % items.length].focus(); };
  switch (event.key) {
    case 'ArrowDown': return go(now + 1);
    case 'ArrowUp': return go(now - 1);
    case 'Home': return go(0);
    case 'End': return go(items.length - 1);
    case 'Escape': event.preventDefault(); return close(true);
    case 'Tab': return close(true);
  }
  // The first letter of a name, as in a menu of the system.
  if (event.key.length === 1 && !event.ctrlKey && !event.metaKey && !event.altKey) {
    const letter = event.key.toLocaleLowerCase();
    const next = [...items.slice(now + 1), ...items.slice(0, now + 1)].find((item) => item.textContent!.toLocaleLowerCase().startsWith(letter));
    next?.focus();
  }
}

/** The page was drawn again while the list is open: it belongs to the new button now. */
export function followPage() {
  if (!list || !opener) return;
  const at = document.getElementById(opener.id);
  if (!at) return close();
  opener = at;
  at.setAttribute('aria-expanded', 'true');
  list.setAttribute('aria-label', t('head.yourLanguage'));
  list.querySelector('span')!.textContent = t('head.automatic');
  place();
}

const toggle = (at: HTMLElement) => {
  const again = opener === at;
  close();
  if (!again) open(at);
};
document.addEventListener('your-language', (event) => toggle((event as CustomEvent<HTMLElement>).detail));
document.addEventListener('pointerdown', (event) => {
  const on = event.target as Node;
  if (list && !list.contains(on) && !opener?.contains(on)) close();
});
addEventListener('resize', () => close());
addEventListener('scroll', place, { passive: true });

export const languageButton = () => {
  const button = h('button', {
    id: 'your-language',
    class: 'your-language',
    'aria-haspopup': 'menu',
    'aria-expanded': 'false',
    onclick: () => toggle(button),
  }, icon('globe'), h('span', { class: 'label' }, t('head.yourLanguage')), h('span', { class: 'now' }, nameOf(getLocale())), icon('down'));
  return button;
};
