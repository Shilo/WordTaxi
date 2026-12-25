# Product

<!-- impeccable:product-schema 1 -->

Written from the README, the brand guide, the research notes and the code on 25 December 2026, without an interview. Lines marked (inferred) are not stated anywhere yet.

## Platform

web

A Windows 11 desktop app. Both windows are web pages inside Tauri.

## Users

People who chat with friends in languages they don't speak, mostly in Discord. They read and answer in the middle of a conversation or a game, often in the evening with a dark chat app in front (inferred). They don't know technical terms, and they speak any of 40 languages.

## Product Purpose

Read messages in your language and reply in theirs, right in the chat. It works when someone gets the meaning and is back in the chat within a few seconds, and when nothing is ever sent or changed without them.

## Positioning

One shortcut, a double-tap of Ctrl, both reads the message you point at and swaps the text you typed, in the same box. It translates only what you ask for, never sends a message, and can run fully on your own PC.

## Operating Context

- **The bubble** appears beside a chat message, on top of someone else's app, light or dark. It never takes the focus from the text box.
- **The settings window** is opened rarely: to set up, to change the translator or the shortcuts, or because something stopped working. It is 560 × 720 at first and 400 × 420 at least.
- **The taxi** is a 24 px button beside what the shortcut would translate.
- After setup the app waits in the tray.

## Capabilities and Constraints

- Three kinds of translator: a model on this PC, a ChatGPT Plus or Pro plan, or an API key for DeepSeek, Claude or OpenCode. The one in use stays until another has passed a test.
- 40 interface languages, right to left included. Every changed text has to be translated 39 times.
- The pages may only load their own styles, scripts, fonts and images, and `data:` images.
- The bubble keeps still what the user is reading or pointing at.
- "Bubble" is never said to the user. Terms are in `src/locales/TRANSLATING.md`.

## Brand Commitments

- The name WordTaxi and the taxi drawing, which is also a speech bubble. The artwork stays as it is.
- Taxi yellow `#FFC21A` and ink `#1F1B12` belong to the logo. The interface may use them if that makes sense.
- "Continue with ChatGPT" looks like OpenAI's own button: black, or white in the dark.
- Voice: short, plain and friendly. What happened first, then what to do. No exclamation marks, no "please", no "sorry".

## Evidence on Hand

- Logos and icons in `public/brand/`, speed and compatibility tests in `docs/research/README.md`.
- There are no testimonials, user numbers or ratings. Don't make any up.

## Product Principles

1. The translation comes first, and everything else stays quiet.
2. The user decides: nothing is sent, switched or changed without them.
3. A problem shows where it can be fixed, with the button that fixes it.
4. Say what is uncertain, such as a letter read from a picture.
5. Setting it up once is enough.

## Accessibility & Inclusion

- Works with the keyboard and a screen reader, with Windows high contrast, with large text and with less motion.
- Text has a contrast of at least 4.5:1, and colour never says something alone.
