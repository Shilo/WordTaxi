import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { SCENES, writer } from './cast';
import { LOCALES } from './i18n';
import { TONGUES } from './tongues';

const read = (path: string) => readFileSync(new URL(path, import.meta.url), 'utf8');
const site = (id: string) => JSON.parse(read(`../locales/${id}.json`));
const app = (id: string) => JSON.parse(read(`../../src/locales/${id}.json`));

describe('the words of the site', () => {
  it('has a file for each of its languages', () => {
    const files = readdirSync(new URL('../locales/', import.meta.url)).filter((file) => file.endsWith('.json'));
    expect(files.sort()).toEqual(LOCALES.map((id) => `${id}.json`).sort());
  });

  it.each(LOCALES)('says what the app says, in %s', (id) => {
    const { bubble, keys, settings } = app(id);
    expect(site(id).app).toEqual({
      key: keys.Ctrl,
      message: bubble.message,
      fromTo: bubble.fromTo,
      nowIn: bubble.nowIn,
      undo: bubble.undo.twice,
      undoOnce: bubble.undo.once,
      changeTo: bubble.changeTo,
      worksIn: settings.worksIn,
    });
  });

  it('names the languages that the app has', () => {
    const tags = /export const tags[^{]+\{([^}]+)\}/.exec(read('../../src/i18n.ts'))![1];
    expect(TONGUES).toEqual([...tags.matchAll(/: '([\w-]+)'/g)].map((tag) => tag[1]));
    expect(TONGUES).toHaveLength(40);
  });

  it.each(LOCALES)('lets nobody write in the language of the visitor: %s', (id) => {
    const writers = SCENES.map((scene) => writer(scene, id));
    for (const [i, person] of writers.entries()) {
      expect(person.language).not.toBe(id);
      expect(person.says[SCENES[i]]).toBeTruthy();
    }
    expect(new Set(writers.map((person) => person.name)).size).toBe(SCENES.length);
  });
});
