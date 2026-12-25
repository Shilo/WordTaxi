# Translating the website

`en.json` is the source. After changing it: `npx whisper-i18n todo`, translate what it lists, `npx whisper-i18n apply <file> --dir site/locales` (the app has a `sample` group too). The steps and rules are in `node_modules/whisper-i18n/skills/whisper-translate/SKILL.md`. The app's own rules in [src/locales/TRANSLATING.md](../../src/locales/TRANSLATING.md) hold here too: tone, names, keys and terms.

After changing Chinese, Japanese or Korean, run `uv run site/fonts/make.py`, or new characters show in another font.

## What it is

The page is a story in five short chats. Friends write to the visitor in their own languages: a game that went well, "since when do you speak Japanese?", "I want it too", "who sees our chat?", "I downloaded it, why is Windows complaining?". The visitor answers in their own language, and a double-tap of Ctrl swaps the answer into the friend's language.

| Group | Who speaks | How |
| --- | --- | --- |
| `theirs` | The friend, as WordTaxi would translate it | The way friends type in a chat: casual, short, often without a capital or a full stop. A line break is a new message. |
| `mine` | The visitor, answering the friend | The same. It stands in a message box in large type, so keep it short. |
| `sample` | The page, about the sample chat | Short and plain. `fromTo`, `nowIn`, `back`, `opened` and `closed` are never seen, only read out by screen readers. `fromTo` is the name of the button that opens and closes a translation. |
| `app` | The app | Never translate these here. They are copied from `src/locales`, and a test compares them. |
| The rest | The page | Like a helpful friend: plain, short words. |

What each friend writes in their own language, and what they get as an answer, is in [src/cast.ts](../src/cast.ts). The `mine` texts of Japanese, Turkish, Korean, German and Chinese are the same lines. Spanish is not: Toño writes like someone from Mexico, `mine` fits every country.

## Things to keep

- `start.catchphrase` is the catchphrase. It is short and stands alone in large type.
- `theirs.since`: `{language}` is the name of a language as it is written inside a sentence.
- `warning` and `mine.warning` name a window of Windows. Use the exact words that Windows shows in that language, also for “More info” and “Run anyway”.
- The site speaks 10 languages, the app 40. The number in the text is the app's.
- `mine.who-chatgpt` and `mine.who-key` must stay exact: only the text that is translated goes to that service, not the whole chat.
