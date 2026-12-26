import { writer, type Scene, type Translator } from './cast';
import { ctrlTarget, sampleClick } from './ctrl';
import { fill, h, icon, lines } from './dom';
import { getLocale, nameInText, nameOf, t } from './i18n';
import taxiArt from '../../public/brand/mark.svg?url';

interface Exchange {
  element: HTMLElement;
  setTranslator(which: Translator): void;
}

let live: HTMLElement | undefined;

function liveRegion() {
  if (!live?.isConnected) {
    live = h('div', { class: 'exchange-live', role: 'status', 'aria-atomic': 'true' });
    document.body.append(live);
  }
  return live;
}

function announce(...content: (string | Node)[]) {
  liveRegion().replaceChildren(...content);
}

export function exchange(scene: Scene, options?: { enter?: boolean }): Exchange {
  queueMicrotask(liveRegion);
  const person = writer(scene);
  const locale = getLocale() || 'en';
  const original = person.says[scene]!;
  const meaning = scene === 'since'
    ? t('theirs.since', { language: nameInText(person.language) })
    : t(`theirs.${scene}`);
  const key = () => h('kbd', {}, t('app.key'));
  const draftId = `reply-${scene}`;
  // Both are always there: the taxi drives over your words and leaves theirs behind it.
  const ownWords = h('span', { class: 'words own', lang: locale });
  const theirWords = h('span', { class: 'words foreign', lang: person.language });
  const draftButton = h('button', {
    class: 'target-button', 'aria-label': t('sample.translate'), 'aria-describedby': draftId,
    onclick: sampleClick(toggleDraft),
  });
  const box = h('div', { class: 'box', role: 'group', 'aria-label': t('sample.yourReply') },
    ownWords, theirWords, draftButton);

  const picker = h('button', {
    id: `read-language-${scene}`, class: 'pick', 'aria-haspopup': 'menu', 'aria-expanded': 'false',
    'aria-label': t('app.changeTo', { language: nameOf(locale) }),
    onclick: () => document.dispatchEvent(new CustomEvent('your-language', { detail: picker })),
  }, nameOf(locale), icon('down'));
  const close = h('button', { class: 'close', 'aria-label': t('app.close'), title: t('app.close'), onclick: sampleClick(toggleRead) }, icon('close'));
  const read = h('div', { class: 'read', id: `translation-${scene}` },
    h('div', { class: 'top' },
      h('p', { class: 'source' }, h('b', {}, t('app.message')), ' ',
        h('span', { lang: person.language }, original.replaceAll('\n', person.language === 'ja' ? '' : ' '))),
      close),
    h('h2', { class: 'meaning', id: `meaning-${scene}` }, ...lines(meaning)),
    h('div', { class: 'foot' }, h('img', { src: taxiArt, alt: '', width: 26, height: 26 }),
      h('b', {}, nameOf(person.language)), h('span', { class: 'road', 'aria-hidden': 'true' }), icon('to'), picker));
  const readButton = h('button', {
    class: 'target-button', 'aria-label': t('sample.fromTo', { from: nameOf(person.language), to: nameOf(locale) }),
    'aria-expanded': 'true', 'aria-controls': read.id, onclick: sampleClick(toggleRead),
  });

  function taxi(toggle: () => void, label: string) {
    return h('button', { class: 'taxi', 'aria-label': label, onclick: sampleClick(toggle), tabindex: '-1' },
      h('img', { src: taxiArt, alt: '', width: 64, height: 64 }));
  }

  const theirs = h('div', { class: 'theirs' },
    h('p', { class: 'name', lang: person.language }, person.name),
    h('p', { class: 'big', lang: person.language }, h('span', { class: 'side' }), ...lines(original)),
    readButton, taxi(toggleRead, readButton.getAttribute('aria-label')!));
  const hint = h('p', { class: 'hint' },
    h('span', { class: 'for-keys' }, ...fill(t('sample.tryKeys', { key: '{key}' }), { key: key() })),
    h('span', { class: 'for-touch' }, ...fill(t('sample.tryTap', { key: '{key}' }), { key: key() })));
  const before = h('p', { class: 'source' });
  const now = h('p', { class: 'now' });
  const undo = h('button', { class: 'undo', onclick: sampleClick(toggleDraft) },
    h('span', { class: 'for-keys' }, ...fill(t('app.undo', { keys: '{keys}' }), { keys: key() })),
    h('span', { class: 'for-touch' }, ...fill(t('app.undoOnce', { keys: '{keys}' }), { keys: key() })));
  const wrote = h('div', { class: 'wrote', inert: true }, before,
    h('div', { class: 'foot' }, h('img', { src: taxiArt, alt: '', width: 22, height: 22 }), now, undo));
  const again = h('button', { class: 'again', onclick: sampleClick(reset) }, t('sample.again'));
  const sentNote = h('div', { class: 'sent-note', inert: true }, h('p', {}, t('sample.sent')), again);
  const enter = options?.enter ? h('button', {
    class: 'enter', 'aria-label': t('sample.enter'), onclick: sampleClick(send),
  }, icon('enter'), t('sample.enterKey')) : undefined;
  const mine = h('div', { class: 'mine' }, taxi(toggleDraft, t('sample.translate')), box,
    h('div', { class: 'under' }, hint, wrote, enter && sentNote), enter);
  const element = h('div', {
    class: 'exchange', 'data-scene': scene, 'data-voice': person.language, 'data-state': 'own',
  }, theirs, read, mine);

  let translator: Translator = 'pc';
  let state: 'own' | 'theirs' | 'sent' = 'own';
  let sentInTheirLanguage = false;
  let open = true;

  const draftKey = () => scene === 'who' ? `who-${translator}` as const : scene;
  const own = () => t(`mine.${draftKey()}`);
  const foreign = () => person.hears[draftKey()];

  function render() {
    const translated = state === 'theirs' || (state === 'sent' && sentInTheirLanguage);
    element.dataset.state = state;
    mine.toggleAttribute('data-sent', state === 'sent');
    element.toggleAttribute('data-translated', translated);
    ownWords.textContent = own();
    theirWords.textContent = foreign();
    for (const words of [ownWords, theirWords]) {
      const isDraft = words === (translated ? theirWords : ownWords);
      words.classList.toggle('draft', isDraft);
      words.inert = !isDraft;
      if (isDraft) words.id = draftId;
      else words.removeAttribute('id');
    }
    draftButton.setAttribute('aria-pressed', String(translated));
    draftButton.disabled = state === 'sent';
    before.textContent = own();
    now.textContent = t('app.nowIn', { language: nameOf(person.language) });
    hint.inert = state !== 'own';
    wrote.inert = state !== 'theirs';
    sentNote.inert = state !== 'sent';
    if (enter) enter.hidden = state === 'sent';
  }

  function announceDraft() {
    if (state === 'theirs') {
      announce(...fill(t('sample.nowIn', { language: nameInText(person.language), text: '{text}' }),
        { text: h('span', { lang: person.language }, foreign()) }));
    } else {
      announce(t('sample.back', { text: own() }));
    }
  }

  function toggleDraft() {
    if (state === 'sent') return;
    const restoreFocus = document.activeElement === undo;
    state = state === 'own' ? 'theirs' : 'own';
    render();
    if (restoreFocus) draftButton.focus({ preventScroll: true });
    announceDraft();
  }

  function toggleRead() {
    open = !open;
    if (!open && read.contains(document.activeElement)) readButton.focus({ preventScroll: true });
    read.classList.toggle('closed', !open);
    read.inert = !open;
    readButton.setAttribute('aria-expanded', String(open));
    announce(open ? t('sample.opened', { text: meaning.replaceAll('\n', ' ') }) : t('sample.closed'));
  }

  function send() {
    sentInTheirLanguage = state === 'theirs';
    state = 'sent';
    render();
    again.focus({ preventScroll: true });
    announce(t('sample.sent'));
  }

  function reset() {
    state = 'own';
    render();
    draftButton.focus({ preventScroll: true });
    announceDraft();
  }

  ctrlTarget(theirs, toggleRead);
  ctrlTarget(mine, toggleDraft);
  render();

  return {
    element,
    setTranslator(which) {
      if (scene !== 'who' || translator === which) return;
      translator = which;
      render();
    },
  };
}
