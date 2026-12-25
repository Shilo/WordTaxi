import { TRANSLATORS, type Translator } from './cast';
import { h, icon } from './dom';
import { t } from './i18n';

export function chooser(pick: (which: Translator) => void, picked: Translator = 'pc'): HTMLElement {
  const field = h('fieldset', { class: 'translator-chooser' }, h('legend', {}, t('who.legend')));
  const options = h('div', { class: 'translator-options' });
  const details = h('div', { class: 'translator-details' });
  const sheets = new Map<Translator, HTMLElement>();

  for (const which of TRANSLATORS) {
    const radio = h('input', { type: 'radio', name: 'sample-translator', value: which, checked: which === picked });
    options.append(h('label', {}, radio, t(`who.${which}`)));
    const sheet = h('dl', { class: 'translator-sheet', inert: which !== picked });
    for (const [label, suffix] of [['sees', 'Sees'], ['costs', 'Costs'], ['good', 'Good']] as const) {
      // Who sees the text is a road: it turns round on this PC, or goes over to their side and back.
      const trip = label === 'sees' && h('span', { class: 'trip', 'aria-hidden': 'true' }, icon('back'));
      sheet.append(h('div', { class: label, 'data-leaves': label === 'sees' && which !== 'pc' },
        h('dt', {}, t(`who.${label}`)), h('dd', {}, trip, h('span', {}, t(`who.${which}${suffix}`)))));
    }
    sheets.set(which, sheet);
    details.append(sheet);
    radio.addEventListener('change', () => {
      if (!radio.checked) return;
      for (const [engine, facts] of sheets) facts.inert = engine !== which;
      pick(which);
    });
  }
  field.append(options, details);
  return field;
}
