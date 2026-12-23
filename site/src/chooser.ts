import { TRANSLATORS, type Translator } from './cast';
import { h } from './dom';
import { t } from './i18n';

export function chooser(pick: (which: Translator) => void): HTMLElement {
  const field = h('fieldset', { class: 'translator-chooser' }, h('legend', {}, t('who.legend')));
  const options = h('div', { class: 'translator-options' });
  const details = h('div', { class: 'translator-details' });
  const sheets = new Map<Translator, HTMLElement>();

  for (const which of TRANSLATORS) {
    const radio = h('input', { type: 'radio', name: 'sample-translator', value: which, checked: which === 'pc' });
    options.append(h('label', {}, radio, t(`who.${which}`)));
    const sheet = h('dl', { class: 'translator-sheet', inert: which !== 'pc' });
    for (const [label, suffix] of [['sees', 'Sees'], ['costs', 'Costs'], ['good', 'Good']] as const) {
      sheet.append(h('div', {}, h('dt', {}, t(`who.${label}`)), h('dd', {}, t(`who.${which}${suffix}`))));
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
