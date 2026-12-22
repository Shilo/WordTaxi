# One key, and each chat remembers its language

Claude's proposal, 22 December 2026. Written before the joint review.

## Recommendation

Build a small Windows tray app with one shortcut, **Alt+T**.

- **Reading:** point at a message and press Alt+T. A bubble shows it in English. No selecting, no copying.
- **Writing:** type in English and press Alt+T. Your text turns into their language, in the same box. Look at it, then press Enter to send. Alt+T again brings your English back.
- **Language:** nothing to set up. Reading Mateo's Spanish message teaches the app that this chat is Spanish. The next reply there goes to Spanish. A chat with an English speaker stays English.
- **Live captions (Discord first):** a small strip beside the chat shows new foreign messages in English as they arrive. Off until you turn it on for a chat.

## Why build it when similar apps exist

[QuickTranslate](https://github.com/sleax-dev/quicktranslate) (MIT, Tauri and Rust, v1.7.5) is the closest match. It already translates on Enter in Discord and draws English over foreign messages. I read its source. Four gaps matter for this user:

1. It has one language for all of Discord. With its send mode on, messages to English-speaking friends are translated too.
2. It sends the translation before you see it.
3. It empties the clipboard and never restores it.
4. Its default engine is weak at slang (see the tests).

It is seven weeks old, by one author, unsigned, with about 100 downloads of the latest version. It proves the hard part works, and its MIT licence lets us reuse code with its copyright notice.

## Test results on this PC

Twelve invented chat messages. i7-13700K, RTX 3070 Ti.

| Engine | Typical time | "no mames wey" | "gg that was sick" to Korean | "я щас афк" (I'm afk) |
| --- | --- | --- | --- | --- |
| Claude Haiku (`claude -p`) | 1.5–3.0 s | no way dude | correct slang | correct |
| ChatGPT plan (warm Codex app-server) | 1.4–1.8 s | not tested | correct slang | not tested |
| Google, no key | 0.1–0.9 s | "no moms wow" | "that was painful" | correct |
| Hy-MT3 1.8B, local, CPU | 0.4–0.9 s | roughly right | "that was awful" | "I'm free right now" |
| Hy-MT3 1.8B, local, GPU | 0.1–0.5 s | roughly right | "that was awful" | "I'm free right now" |
| OPUS-MT, local, CPU | 0.3–1.7 s | untranslated | not tested | "I'm here" |

- ChatGPT's first message took 4–5 s, and one later call took 60 s. The app needs a warm connection, a time limit and a clear failure message.
- `codex exec` took 7–11 s per message. Too slow.
- Hy-MT3 needs a 1.35 GB download and 1.7–2 GB of memory while loaded.
- OPUS-MT dropped "brb grabbing food" completely.

## Translation engine

1. **Continue with ChatGPT (recommended).** OpenAI [officially supports](https://developers.openai.com/siwc/token-sharing-open-source) open-source, locally run apps using the person's own plan. No key, no approval step. It is a preview.
2. **On this PC.** [Hy-MT3 1.8B](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF), Apache-2.0, through llama.cpp. Free and private, weaker at slang.
3. **API key.** Anthropic, Gemini or any OpenAI-compatible service.

**Claude subscription: no.** [Anthropic's rules](https://code.claude.com/docs/en/legal-and-compliance) don't allow third-party apps to route requests through Free, Pro or Max credentials for their users.

**Free Google: not in the app.** The no-key address works, but it is undocumented and [Google's API terms](https://developers.google.com/terms) require the documented route. The official API gives [500,000 characters a month](https://cloud.google.com/translate/pricing) as a credit, and needs a Cloud billing account.

## Settings

My language. Shortcut. Replace my text, or keep both. Translate with.

## Cut from version 1

- **Right-click menu.** Windows has no way to add an item to every app's text menu.
- **Translating automatically on Enter.** It needs a system-wide keyboard hook, and Alt+T then Enter is one extra key.
- **Mobile.** [Gboard](https://support.google.com/gboard/answer/7421372) already translates while you type in any app. Account-installed Discord apps translate a message from its long-press menu.
- **macOS and Linux.** The stack leaves the door open. Wayland still limits typing into other apps.
- **Discord mods and self-bots.** Against Discord's rules.
- History, tone presets, glossaries, themes.

## How it works

Tauri and Rust. Windows UI Automation (what screen readers use) reads the message under the pointer and the text box. The app checks that the same window and text box are still active before it replaces anything. It types the replacement directly, so the clipboard stays as it was.

## Main risks

- Accessibility text can change when Discord updates. Selecting text is the fallback.
- The window title identifies the chat, and two people can share a name. The bubble always shows the language, and nothing is sent for you.
- Short messages such as "ok" give bad language guesses. The app learns only from confident, longer messages.

## What would change my mind

If ChatGPT sign-in is slow or withdrawn, the local model becomes the default. If a week with QuickTranslate feels good enough, contribute per-chat languages there instead of building.
