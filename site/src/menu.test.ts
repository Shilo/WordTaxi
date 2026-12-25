// @vitest-environment happy-dom
import { beforeEach, expect, it } from 'vitest';
import { language } from './i18n';
import { followPage, languageButton } from './menu';

const list = () => document.querySelector('.languages');
const button = () => document.getElementById('your-language')!;
const draw = () => document.body.append(languageButton());

beforeEach(async () => {
  document.body.replaceChildren();
  await language.init({ fallback: 'en' });
  draw();
});

it('keeps the open list when the page is drawn again in another language', () => {
  button().click();
  expect(list()).toBeTruthy();
  button().remove();
  draw();
  followPage();
  expect(button().getAttribute('aria-expanded')).toBe('true');
  button().click();
  expect(list()).toBeNull();
  expect(button().getAttribute('aria-expanded')).toBe('false');
});

it('closes the list when its button is gone', () => {
  button().click();
  button().remove();
  followPage();
  expect(list()).toBeNull();
});
