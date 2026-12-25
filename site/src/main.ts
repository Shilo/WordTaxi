import { language, subscribe } from './i18n';
import { followPage } from './menu';
import { page } from './page';

const DOWNLOAD_WAIT = 1500;
/** On a slow connection the page opens in English, and changes when the visitor's file is there. */
const patience = new Promise<void>((done) => { setTimeout(done, DOWNLOAD_WAIT); });

function draw() {
  const parts = page();
  document.querySelectorAll('body > :is(header, main, footer, .bar)').forEach((part) => part.remove());
  document.body.append(...parts);
}

await Promise.race([language.init({ fallback: 'en' }), patience]);
draw();
subscribe(() => {
  const top = scrollY;
  draw();
  scrollTo({ top, behavior: 'instant' });
  followPage();
});
