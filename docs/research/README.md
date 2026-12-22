# Recommendation: two keys, nothing to copy

Joint result of research by Claude Opus 5.6 and GPT 6.3 Astra (medium), 22 December 2026. Try it in [mockup.html](mockup.html). The prototype is now built; the sections below say what changed on the way.

## What to build

A small Windows tray app, MIT. It starts with Discord, and you can switch it on for other apps. Each app needs its own check, because some hide their text from Windows.

| You do | It does |
| --- | --- |
| Point at a message, press **Alt+W** | Shows it in English in a bubble |
| Type in English, press **Alt+T** | Swaps your text for theirs, in the same box |
| Press **Alt+T** again | Puts your English back |
| Press **Enter** | Nothing. You send it yourself, after seeing it |

- **Language:** each chat remembers its own. Your first reply in a chat asks once, with the language you last read there listed first. The bubble always names it, and one click changes it.
- **Settings:** my language, the two shortcuts, replace or keep both, and translate with.
- **Second release:** live captions, a strip beside the chat that shows new messages in English as they arrive.

## Rules that keep it safe

1. It never sends a message. A line break is typed as Shift+Enter, and only in the Discord app. Anywhere else, Discord in a browser included, a translation with several lines is pasted, which never sends.
2. Before replacing text it checks the window, its title, the text box and the draft, and checks the focus once more right before typing. If anything differs, it shows the translation with a Copy button instead.
3. Alt+T only restores your English if it is the same text box and the translated text hasn't been edited.
4. If the pointer is between two messages, it asks you to point again. It reads only from the window in front.
5. It types the translation. It uses the clipboard only when you press Copy, for line breaks and emoji outside Discord, and in apps that hide their text. Then it puts back what was there, and it does nothing if it couldn't.
6. It leaves the draft alone if emoji, links, mentions or code would be lost, or while an Asian-language keyboard is still composing a word.
7. After 3 seconds without an answer it asks once more, because services sometimes leave one request hanging. After 20 seconds it gives up and says so.
8. Messages are untrusted text. The model gets no tools, files or history.
9. No logs and no telemetry.
10. A bubble never stays over another window, because you may be sharing it. It comes back with the chat window.
11. The shortcuts are active only in apps you switched on, because Alt+W and Alt+T mean something else in Excel and Firefox.

## Translate with

- **My ChatGPT plan.** Best with slang in our small test. OpenAI [officially allows](https://developers.openai.com/siwc/token-sharing-open-source) open-source apps that run on your PC to use your plan. Still a preview.
- **An API key**, pay as you go:
  - **DeepSeek**, with `deepseek-flash`.
  - **Claude**, with Opus 5.6, Sonnet 5.6 or Haiku 5.5. Opus 5.6 is the default and needs 30-day data retention.
  - **OpenCode**, with your own [Console](https://opencode.ai/docs/console) credit. Its docs let other apps call the paid models with your key.
- **This PC.** [Hy-MT3 1.8B](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF), Apache-2.0. Free and private, a 1.4 GB download, weaker with slang.

Not offered:

- **Claude subscription.** [Anthropic](https://code.claude.com/docs/en/legal-and-compliance) doesn't let third-party apps use it for their users.
- **OpenCode Go.** Its [docs](https://opencode.ai/docs/console/go) describe it as a plan for coding agents, and this isn't one. That is our reading, not an answer from OpenCode.
- **Google without a key.** It works, but it is undocumented and [Google's API terms](https://developers.google.com/terms) require the documented route. The [official API](https://cloud.google.com/translate/pricing) covers 500,000 characters a month with a credit, and needs a Cloud billing account.

## Why not use something that exists

[QuickTranslate](https://github.com/sleax-dev/quicktranslate) (MIT) comes closest and already does both directions in Discord. Reading its source shows why it doesn't fit yet:

- One language for all of Discord, so replies to English-speaking friends are translated too.
- Its optional Discord mode sends before you see the translation.
- It empties the clipboard and doesn't restore it.
- Its default shortcut, Ctrl+Shift+T, is already taken on this PC.

It showed that Discord can be read this way. None of its code is used here. Others checked: DeepL (Ctrl+C+C shows a translation but doesn't replace text), PowerToys, QTranslate, Pot and Crow (archived), Easydict (Mac), Immersive Translate (browser only), Vencord (Discord bans client mods).

## Phones: don't build

[Gboard](https://support.google.com/gboard/answer/7421372) already translates while you type in any app. Discord apps such as PersonalTranslator, added to your account, translate a message from its menu, on phones too. A phone app can't offer the two-key experience across all apps.

## Tests

Speed and slang, on an i7-13700K and RTX 3070 Ti, using 12 invented chat messages (fewer where noted).

| Engine | Time per message | Slang |
| --- | --- | --- |
| ChatGPT plan, warm, through Codex (3 messages, 3 models) | 1.4–1.8 s after a first message of 4–5 s, one stall of 60 s | all good |
| Claude Haiku, through Claude Code | 1.5–3.0 s | good, one message misread |
| Google, no key | 0.1–0.9 s | "no mames wey" became "no moms wow" |
| Hy-MT3 on the graphics card | 0.1–1.2 s | "I'm afk" became "I'm free right now" |
| Hy-MT3 on the processor | 0.4–0.9 s | same |
| OPUS-MT on the processor (6 messages) | 0.3–1.7 s | dropped "brb grabbing food" |

The finished code, in Edge with a Slate text box, the kind Discord uses, on a hidden desktop:

- Reads the message under the pointer, without the author, time, buttons or the message it replies to.
- Swaps the draft in about 50 ms and puts the original back. The page would send exactly what is shown.
- Types nothing after more typing, a switch to another chat (even one with the same draft), or a move to another text box. Your draft survives a refusal at the last moment.
- Windows' "set value" call changed what was shown but not what the page would send, so the app types instead.

Discord itself: its layout was checked with the words hidden and nothing typed. Messages and the text box are where the app looks for them.

With real key presses, in a visible Edge window and with the model on this PC, it read a message, translated a draft, put it back, changed the language with the mouse, noticed typing during a translation, hid its bubble when another window came to the front and brought it back. Nothing was sent. The first run failed because the local model took over 12 seconds.

That was a real fault: with every processor thread busy, as with a game running, the local model needed over 20 seconds a message. It now runs at a slightly higher priority on half the processor, and needs about 0.4 seconds.

Text boxes in other apps, on a hidden desktop, each with a draft swapped for a translation:

| Made with | Used by | Result |
| --- | --- | --- |
| Quill, Lexical, ProseMirror, CKEditor, plain boxes, in Edge | Many web chats | Works, also with line breaks |
| Plain boxes, in Firefox | | Works, also with line breaks |
| Qt | Telegram, among others | Works, also with line breaks |
| WPF, and rich text in Windows Forms | Windows programs | Works |
| GTK 4 | Gajim | Hidden from Windows. Works over the clipboard, in about half a second |

Reading off the screen got Spanish exactly right and Japanese nearly so, from pictures of a Gajim-like chat in light and dark. It takes about 0.2 seconds.

Not tested: the apps Telegram, WhatsApp, Slack, Teams and Signal themselves, real chats in Gajim, typing in Discord, a real ChatGPT sign-in, a translation with a real DeepSeek, Claude or OpenCode key (a wrong key is reported correctly by all three), games, and Asian-language keyboards.

## Where the two of us disagreed

| Point | Astra | Claude | Decision |
| --- | --- | --- | --- |
| Keys | two | one | **Two.** You are often mid-reply when a message arrives, and one key would guess wrong |
| Putting text in | you paste | app replaces | **App replaces**, once interruption tests pass. Astra still objects: you could switch chats during the write |
| Language | pick per session | remembered per chat | **Per chat**, confirmed once and always visible. Astra still objects: two chats can share a title |
| Live captions | screen capture, then accessibility after review | accessibility | **Accessibility text**, second release |
| Engine | local first | ChatGPT first | **Offer both**, and API keys. ChatGPT recommended |
| Tech | .NET, then Tauri after review | Tauri | **Tauri and Rust** |

## Open risk

Discord's [terms](https://discord.com/terms) ban scraping without consent. Neither of us found a ruling on a tool that reads your own screen the way a screen reader does. Reading one message when you press a key is the low-risk end. Continuous captions are less clear, so they stay off by default and come second.

## Astra's review of the prototype

Astra read the code six times. It said "no" to real chats five times, and "yes" the sixth. What it found and what now holds:

- It could type into the wrong window, or into the wrong box of the right window. The focus is now checked right before selecting and right before typing.
- Undo could bring back an old draft. It now ends when the text is sent or edited, and survives a failed try.
- A bubble with private text could show over another window. It now stays with the chat window, also when that moves to another screen.
- Any page titled "Discord" got line breaks. Now only the Discord app does.

Two points stay as they are, and Astra agreed: any multi-line box in Discord counts, not just the one for messages, and if you click into another box in the few milliseconds before typing, the old draft stays selected. If another app already uses a shortcut, only the settings window says so.

## Next

1. A week of real use in Discord.
2. A signed installer.
3. Live captions.

## Files

[shortcuts.md](shortcuts.md) later proposal for one shortcut, with mock-ups of [the shortcut](shortcuts-mockup.html) and [its settings](shortcut-settings-mockup.html) · [mockup.html](mockup.html) final mock-up · [astra-mockup.html](astra-mockup.html) Astra's first mock-up · [astra-proposal.md](astra-proposal.md) · [claude-proposal.md](claude-proposal.md) · [astra-challenge.md](astra-challenge.md)
