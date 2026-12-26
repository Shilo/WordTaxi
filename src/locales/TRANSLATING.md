# Translating WordTaxi

`en.json` is the source. After changing it: `npx whisper-i18n todo`, translate what it lists, `npx whisper-i18n apply <file>`. The steps and rules are in `node_modules/whisper-i18n/skills/whisper-translate/SKILL.md`.

## What it is

WordTaxi is a small Windows program for people who chat in languages they don't speak. They point the mouse at a message and double-tap Ctrl, and a small bubble shows the message in their language. They type their own message, double-tap Ctrl, and it is swapped for a translation. `bubble` and `failures` show up in that small bubble while people chat. The rest is the settings window.

## Tone

Like a helpful friend: plain, short words for people who don't know technical terms. Address one person, informally where that is normal in apps. No exclamation marks, no "please", no "sorry". Say what happened, then what to do. Buttons and labels stay short: they sit in small places, and the English length is about what fits.

## What stays unchanged

- Names: WordTaxi, Discord, Gajim, ChatGPT, OpenAI, Anthropic, Claude, DeepSeek, OpenCode, Windows. Also the names of plans: Plus, Pro, Go.
- `API`, `F12`, and what is in `{braces}`.
- Keys (`keys.*`, and Ctrl, Shift, Alt, Esc in sentences) are what is printed on keyboards sold for that language: `Strg` and `Umschalt` in German. Where those have the English names, keep them. Use the same name everywhere.

## Terms

Use one word for each, everywhere.

| English | What it means |
| --- | --- |
| message | A chat message. |
| translator | The program or service that does the translating, not a person. |
| double-tap | Press a key on the keyboard twice, quickly. Not a touch screen. |
| hold | Keep a key down. |
| press once | One press of a key. |
| off | Turned off, like a switch. In `shortcuts.way` it stands beside "Double-tap", "Hold" and "Press once", and means that this job has no shortcut. |
| point at | Move the mouse pointer over it. No click. |
| shortcut | Keys that do something. |
| taxi | The small picture of a taxi that appears beside a text. |
| bubble | Never said to the user. |
| sign in / sign out | With an account. |
| model | An AI model. |
| usage, plan, credit | Of a paid subscription. `credit` is money paid in advance. |
| Works in | A label. After it comes a list of apps. The same words are put into `{worksIn}`. |
| Message:, Selected:, On screen: | A label before the text that was translated: it was the whole message, what the user selected, or read from a picture of the screen. |
| Reply (`bubble.reply`) | A button that writes a reply. In `sample.yourReply` it is a noun. |

`sample.theirs` and `sample.mine` are two casual chat messages, about playing a game together.

## Placeholders

`{language}` in `bubble` is a button with a language's name as it stands alone in a list ("Spanish"), so the sentence must work without changing its form. If the grammar doesn't allow that, use a form with a colon. `{keys}` are drawings of keys.

## Languages

All of `src-tauri/src/languages.rs`, 40 with English. The file names are in `src/i18n.ts`.

| File | Language | Notes |
| --- | --- | --- |
| `pt-BR` | Portuguese | Brazil's, also for people from Portugal. |
| `no` | Norwegian | Bokmål. |
| `yue` | Cantonese | As it is written in Hong Kong chats and apps, with traditional characters, not standard Chinese. |
| `zh-Hant` | Chinese, Traditional | Taiwan's words. |
| `es` | Spanish | Neutral, for every country. |
| `ar` | Arabic | Modern Standard Arabic. |
| `fil` | Filipino | English loanwords that people really use are fine. |
