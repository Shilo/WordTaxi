import { language, subscribe } from './i18n';
import { page } from './page';

const DOWNLOAD_WAIT = 1500;
/** On a slow connection the page opens in English, and changes when the visitor's file is there. */
const patience = new Promise<void>((done) => { setTimeout(done, DOWNLOAD_WAIT); });

await Promise.race([language.init({ fallback: 'en' }), patience]);
document.body.append(...page());
subscribe(() => {
  const top = scrollY;
  document.querySelectorAll('body > :is(header, main, footer, .bar)').forEach((part) => part.remove());
  document.body.append(...page());
  scrollTo({ top, behavior: 'instant' });
});
