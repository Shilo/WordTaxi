import { icon, h } from './dom';
import { t } from './i18n';

const KEY = 'wordtaxi-site-theme';
const night = matchMedia('(prefers-color-scheme: dark)');
const root = document.documentElement;
const isDark = () => (root.dataset.theme ? root.dataset.theme === 'dark' : night.matches);

/** The bar of a phone's browser takes the color of the page. */
function colorBrowser() {
  document.querySelectorAll('meta[name=theme-color]').forEach((meta) => {
    const dark = root.dataset.theme ? isDark() : meta.getAttribute('media')!.includes('dark');
    meta.setAttribute('content', dark ? '#17427f' : '#123a72');
  });
}

function choose(dark: boolean) {
  const theme = dark ? 'dark' : 'light';
  // What the system has anyway is not a choice to remember. Then the page follows it again.
  if (dark === night.matches) delete root.dataset.theme;
  else root.dataset.theme = theme;
  try {
    if (root.dataset.theme) localStorage.setItem(KEY, theme);
    else localStorage.removeItem(KEY);
  } catch {
    // It still holds for this visit.
  }
  colorBrowser();
}

const shown = new Set<() => void>();
night.addEventListener('change', () => { colorBrowser(); shown.forEach((show) => show()); });
colorBrowser();

export function themeSwitch() {
  const button = h('button', {
    id: 'theme',
    class: 'theme',
    role: 'switch',
    'aria-label': t('head.dark'),
    title: t('head.dark'),
    onclick: () => { choose(!isDark()); show(); },
  });
  const show = () => {
    button.setAttribute('aria-checked', String(isDark()));
    button.replaceChildren(icon(isDark() ? 'moon' : 'sun'));
  };
  shown.clear(); // the one before is gone from the page
  shown.add(show);
  show();
  return button;
}
