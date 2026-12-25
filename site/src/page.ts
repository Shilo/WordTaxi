import logoArt from '../../public/brand/horizontal.svg';
import { SCENES, writer, type Scene, type Translator } from './cast';
import { localeName } from 'whisper-i18n';
import { chooser } from './chooser';
import { ctrlKey } from './ctrl';
import { fill, h, icon } from './dom';
import { exchange } from './exchange';
import { t } from './i18n';
import { languageButton } from './menu';
import { themeSwitch } from './theme';
import { TONGUES } from './tongues';
import { way } from './way';

const REPO = 'https://github.com/Shilo/WordTaxi';
const RELEASE = `${REPO}/releases/latest`;
/** WordTaxi can't be installed there. A tablet that calls itself a Mac is one too. */
const onPhone = /Android|iPhone|iPad|iPod|Mobile/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);

/** The one thing to do next: get it, or on a phone take the link along to the PC. */
function getIt() {
  if (!onPhone) return h('a', { class: 'get', href: RELEASE }, icon('download'), h('span', {}, t('start.download')));
  const said = h('span', {}, t('start.copyLink'));
  const button = h('button', { class: 'get', onclick: async () => {
    try {
      await navigator.clipboard.writeText(RELEASE);
      said.textContent = t('start.copied');
      button.querySelector('svg')!.replaceWith(icon('tick'));
    } catch {
      // Then they can copy it by hand.
      button.replaceWith(h('p', { class: 'by-hand', role: 'status' }, t('start.notCopied'), ' ', h('a', { href: RELEASE }, RELEASE.replace('https://', ''))));
    }
  } }, icon('copy'), said);
  said.setAttribute('role', 'status');
  return button;
}

const logo = () =>
  h('a', { class: 'logo', href: '#top', 'aria-label': t('head.home') },
    h('img', { src: logoArt, alt: '', width: 184, height: 40 }));

const key = () => h('kbd', {}, t('app.key'));
/** What is true about the reply above, in the visitor's language. */
const facts = (...parts: Node[]) => h('div', { class: 'facts' }, ...parts);
const p = (...parts: (Node | string)[]) => h('p', {}, ...parts);

function apps() {
  const kinds = ['discord', 'windows', 'hidden'] as const;
  return h('dl', { class: 'kinds' }, ...kinds.flatMap((kind) => [
    h('dt', {}, t(`apps.${kind}`)),
    h('dd', {}, t(`apps.${kind}How`, { worksIn: t('app.worksIn') })),
  ]));
}

/** Stays when the page is drawn again in another language. */
let translator: Translator = 'pc';

function under(scene: Exclude<Scene, 'game'>, part: ReturnType<typeof exchange>) {
  switch (scene) {
    case 'since':
      return [facts(p(...fill(t('since.read'), { key: key() })), p(...fill(t('since.write'), { key: key() })), h('p', { class: 'strong' }, t('since.send')))];
    case 'apps':
      return [facts(apps()), h('div', { class: 'tongues' },
        h('h3', {}, t('apps.languages')),
        h('ul', {}, ...TONGUES.map((id) => h('li', { lang: id, dir: 'auto' }, localeName(id, id === 'yue' ? 'zh-HK' : id)))))];
    case 'who': {
      const pick = (which: Translator) => part.setTranslator(translator = which);
      pick(translator);
      return [facts(chooser(pick, translator), p(t('who.only')))];
    }
    case 'warning':
      return [facts(
        p(t('warning.why')), p(t('warning.how')), p(t('warning.then')),
        p(...fill(t('warning.early'), { tell: h('a', { href: `${REPO}/issues/new` }, t('warning.tell')) }))),
        h('div', { class: 'last' }, getIt(), onPhone && h('p', { class: 'note' }, t('start.phone')))];
  }
}

/** The first one has what the page is about in it. */
function scene(name: Scene, start?: HTMLElement) {
  const part = exchange(name, { enter: name === 'since' });
  if (name === 'game') part.element.prepend(h('p', { class: 'note' }, t('start.sample')));
  else part.element.append(...under(name, part)); // what stands beside whom is a matter of the grid
  const section = h('section', { class: 'scene', id: name, 'data-voice': writer(name).language }, start, part.element);
  way(section);
  return section;
}

let watch: IntersectionObserver | undefined;

/** Everything on the page, in the visitor's language. */
export function page() {
  document.title = t('page.title');
  document.querySelector('meta[name=description]')!.setAttribute('content', t('page.description'));

  const first = getIt();
  const start = h('div', { class: 'start' },
    h('h1', {}, t('start.catchphrase')),
    h('div', { class: 'pitch' },
      h('p', {}, h('span', { class: 'what' }, t('start.what')), ' ', h('span', {}, t('start.free'))),
      h('div', { class: 'go' }, first,
        onPhone ? h('p', { class: 'why' }, t('start.phone')) : h('a', { class: 'why', href: '#warning' }, t('start.warns')))));

  const main = h('main', { class: onPhone ? 'on-phone' : undefined }, ...SCENES.map((name) => scene(name, name === 'game' ? start : undefined)));
  const bar = h('div', { class: 'bar' }, ctrlKey(), getIt());
  // The button is on the screen all the time, but never twice.
  const last = main.querySelector('.last .get')!;
  const inSight = new Set<Element>();
  watch?.disconnect();
  watch = new IntersectionObserver((seen) => {
    for (const { target, isIntersecting } of seen) isIntersecting ? inSight.add(target) : inSight.delete(target);
    document.body.classList.toggle('has-button', inSight.size > 0);
  }, { rootMargin: '-72px 0px 0px' }); // what is behind the header is not in sight
  watch.observe(first);
  watch.observe(last);

  return [
    h('header', { id: 'top' }, logo(), getIt(), h('div', { class: 'choices' },
      h('a', { class: 'github', href: REPO, 'aria-label': 'GitHub', title: 'GitHub' }, icon('github')), languageButton(), themeSwitch())),
    bar, // always in sight, so nobody has to go through the whole page to reach it
    main,
    h('footer', {},
      h('nav', {},
        h('a', { href: REPO }, t('end.source')),
        h('a', { href: 'https://github.com/Shilo/Shilo/blob/main/TERMS.md' }, t('end.terms')),
        h('a', { href: `${REPO}/blob/main/LICENSE` }, t('end.license')),
        h('a', { href: `${REPO}/blob/main/docs/brand.md` }, t('end.brand'))),
      h('p', {}, t('end.others'))),
  ];
}
