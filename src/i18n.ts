import { createWhisper, formatNumber, intl, localeDir, localeName, type WhisperKey } from 'whisper-i18n';
import en from './locales/en.json';

/** The languages of the app, named as in `languages.rs`. Each one is also a language of these windows. */
export const tags: Record<string, string> = {
  English: 'en', Spanish: 'es', Portuguese: 'pt', French: 'fr', German: 'de', Italian: 'it', Russian: 'ru', Ukrainian: 'uk',
  Polish: 'pl', Turkish: 'tr', Arabic: 'ar', Hebrew: 'he', Persian: 'fa', Hindi: 'hi', Urdu: 'ur', Bengali: 'bn', Tamil: 'ta',
  Telugu: 'te', Marathi: 'mr', 'Chinese (Simplified)': 'zh-Hans', 'Chinese (Traditional)': 'zh-Hant', Cantonese: 'yue',
  Japanese: 'ja', Korean: 'ko', Vietnamese: 'vi', Thai: 'th', Indonesian: 'id', Malay: 'ms', Filipino: 'fil', Dutch: 'nl',
  Swedish: 'sv', Danish: 'da', Norwegian: 'no', Finnish: 'fi', Greek: 'el', Czech: 'cs', Romanian: 'ro', Hungarian: 'hu',
  Bulgarian: 'bg', Croatian: 'hr',
};
/** The file for a language. Messages can be in any Portuguese, but these texts are in Brazil's. */
export const fileOf = (language: string) => (language === 'Portuguese' ? 'pt-BR' : tags[language] ?? 'en');

const whisper = createWhisper();
// English is always there, so a text that isn't translated yet still says something.
whisper.addDictionary('en', en);
whisper.registerLoader(import.meta.glob(['./locales/*.json', '!./locales/en.json']));
whisper.subscribe(() => {
  const id = whisper.getLocale();
  document.documentElement.lang = id;
  document.documentElement.dir = localeDir(id);
});
void whisper.init({ fallback: 'en' });
export const { t, has, subscribe } = whisper;
/** For keys that come from data. Ask `has` first. */
export const any = { t: t as (key: string, vars?: Record<string, unknown>) => string };

/** Shows everything in this language from here on, one of `tags`. */
export const speak = (language: string) => whisper.setLocale(fileOf(language));

/** A text with elements where its placeholders are, because their place differs between languages. */
export function fill(key: WhisperKey, nodes: Record<string, Node>): (Node | string)[] {
  const marked = Object.fromEntries(Object.keys(nodes).map((name) => [name, `\0${name}\0`]));
  const parts = t(key, marked).split('\0');
  return parts.map((part, i) => (i % 2 ? nodes[part] : part.trim())).filter((part) => part !== '');
}

/** Edge itself has nothing in Cantonese, but it has Hong Kong's Chinese. */
const inEdge = (id: string) => (id === 'yue' ? 'zh-HK' : id);
const here = () => inEdge(whisper.getLocale());
/** What a language is called in the language of these windows, or in itself. */
export function languageName(language: string, own = false) {
  const id = tags[language] ?? language;
  return localeName(id, own ? inEdge(id) : here());
}
export const inOrder = (names: string[]) => names.sort(intl('Collator', undefined, here()).compare);
export const listed = (names: string[], type: 'conjunction' | 'unit' = 'conjunction') => intl('ListFormat', { type }, here()).format(names);
/** Kept together, because "1.4 GB" would turn around in a sentence from right to left, or end up on two lines. */
export const measure = (value: number, unit: 'second' | 'gigabyte') =>
  `\u2068${formatNumber(value, { style: 'unit', unit, unitDisplay: 'short', maximumFractionDigits: 1 }, here()).replace(' ', '\u00a0')}\u2069`;
/** One sentence after the other. Chinese and Japanese have no space between them. */
export const together = (...sentences: string[]) =>
  sentences.filter(Boolean).reduce((all, next) => all + (all.endsWith('。') ? '' : ' ') + next, '').trim();
