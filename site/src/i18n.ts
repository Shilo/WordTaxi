import { createWhisper, localeName } from 'whisper-i18n';
import { browser } from 'whisper-i18n/browser';
import en from '../locales/en.json';

/** The site's own texts, apart from the app's. The words of the app's interface are in `app`, and a test
 * compares them with the app's files. */
const whisper = createWhisper();
whisper.addDictionary('en', en);
whisper.registerLoader(import.meta.glob(['../locales/*.json', '!../locales/en.json']));

/** Stored under its own name, because other projects have the same address before the folder. */
export const language = browser(whisper, { persistKey: 'wordtaxi-site-language' });
export const { t, subscribe, getLocale } = whisper;

/** As in the brief for the site, English first. */
export const LOCALES = ['en', 'es', 'zh-Hans', 'pt-BR', 'ja', 'de', 'fr', 'ko', 'tr', 'id'] as const;
export type Locale = (typeof LOCALES)[number];
/** Language tags without what nobody needs to know here: "Chinese", not "Chinese (Simplified)". */
const short = (id: string) => ({ 'zh-Hans': 'zh', 'pt-BR': 'pt' })[id] ?? id;
/** What a language is called in the visitor's language, as it stands alone in a button. */
export const nameOf = (id: string) => localeName(short(id), getLocale());
/** The same inside a sentence, where French and others write it small. */
export const nameInText = (id: string) => localeName(short(id), getLocale(), true);
/** What it calls itself, for the menu. */
export const ownName = (id: string) => localeName(id === 'pt-BR' ? 'pt-BR' : id);
