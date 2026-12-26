<h1 align="center">
  <a href="https://github.com/Shilo/WordTaxi/releases/latest">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="public/brand/stacked.svg">
      <img src="public/brand/stacked-light.svg" width="224" alt="WordTaxi">
    </picture>
  </a>
</h1>

**Takes your words to any language.** Read messages in your language and reply in theirs, right in the chat.

**[Download for Windows](https://github.com/Shilo/WordTaxi/releases/latest)** · [Use it](#use-it) · [Shortcuts](#your-own-shortcuts) · [Other apps](#other-apps) · [Privacy](#what-it-does-with-your-messages) · [Brand assets](docs/brand.md)

Free and open source. A prototype, made for Discord first. It also works in [other apps](#other-apps).

| You do | It does |
| --- | --- |
| Point at a message, **double-tap Ctrl** | Shows it in your language |
| Type a message, **double-tap Ctrl** | Swaps your text for a translation, in the same box |
| **Double-tap Ctrl** again | Puts your own text back |

## Install

Get the installer from the [latest release](https://github.com/Shilo/WordTaxi/releases/latest) and run it. It needs no administrator rights.

The installer isn't signed yet, so Windows may show "Windows protected your PC". Choose **More info**, then **Run anyway**.

On the first start you pick your language and what translates for you. After that WordTaxi waits in the tray, where it needs [next to nothing](docs/performance.md).

## Use it

You press Enter yourself. The app never sends anything.

To have only a part of a message translated, or several at once, select the text first. Then point at it and double-tap Ctrl. If you select messages of several people in Discord or Gajim, you see who said what. The times are left out, and so are the names if it was only one person.

While it translates, the road moves past the taxi. Then the line at the bottom of the bubble says which language the message came from and which one it went to.

The first line in the bubble is what was translated, so you can check that it was the right thing. For someone else's text it also says where it comes from: the whole **message**, what you **selected**, or a picture of what is **on screen**. Click it to see all of it and to copy it.

The translation looks like the message: with its line breaks, **bold**, *italics*, headings, lists, quotes and code. Long texts get a wider bubble, and scroll if they don't fit on the screen.

With a message in the bubble, you can also:

- **Copy** the translation.
- Have a **reply** written in the language of the message. It goes to your clipboard, and the bubble says what it means. The model on this PC can't do this.
- **Correct the language** if it guessed wrong, by clicking on it. For short messages in the same chat, it goes by that from then on.
- **Change the language you read in**, also by clicking on it. This also changes **Your language** in the settings.

The gear in the corner of every bubble opens the settings, and so does the taxi. The bubble stays when you move the mouse away or type. It closes when you click or scroll somewhere else, press Esc, or double-tap Ctrl again. After your own text was translated, double-tapping Ctrl undoes it for as long as the bubble is there.

The first time you reply in a chat, it asks which language to use, and remembers it.

A small taxi sits beside what the next double-tap will translate: the message you point at, or your own text. You can also click it. You can turn it off in the settings.

**Your language** in the settings is what messages are translated into, and what WordTaxi itself speaks. It speaks all 40 languages that it translates into. **Automatic** follows the language of Windows.

WordTaxi stays in the background, with its icon beside the clock. If you want it there after every restart, turn on **Start with Windows** in the settings.

## Your own shortcuts

The top of the settings shows what to press and what it does. Under **Shortcuts** there, each of the two jobs has its own keys, and a way to use them: **double-tap**, **hold** or **press once**. You can also turn each one **off**.

- **Keys that work:** Ctrl or Shift alone (double-tap or hold), Ctrl or Alt with a letter or number, and the F keys except F12.
- **The same for both,** as at the start: it reads if you last moved the mouse, and translates your text if you last typed. If there is nothing to do there, it does the other one.
- **Different ones** never have to guess. For example, double-tap Ctrl for your text and hold Ctrl for a message.
- **Off** leaves the taxi for that job, so click it instead. Beside messages, it shows only in Discord. If the taxi is off too, the settings ask whether to show it. After your text was translated, the bubble has an **Undo** button.
- **Try it here** opens a sample chat in the settings.

If another program also uses a double-tap of Ctrl, like Find My Mouse in PowerToys, both will react. Change one of them.

## Other apps

Add them under **Works in** in the settings. You can pick any app that is open or installed.

| | Examples | How it works there |
| --- | --- | --- |
| Shows Windows its text | Chats in Edge, Chrome or Firefox, and most Windows programs | The same as in Discord |
| Hides its text | Gajim | It copies your draft and pastes the translation. For messages, it reads the picture on your screen |

Where the text is hidden:

- **Your clipboard** is used for a moment and then put back. The app copies your draft the normal way, so it shows up in the Windows clipboard history if you have that on.
- **A message read from a picture of your screen** can have a wrong letter, and shows no bold or italics. The bubble then says **On screen**, and the ⓘ tells you more. For the exact text, select it first, then ask for the message.
- **No taxi there,** because the app doesn't know where your text is.
- **The languages it can read** are the ones Windows has text recognition for. You add more in the Windows settings, under Language.
- **One language for the whole app,** because Gajim doesn't say which chat is open. You can change it on each message.

**All other apps:** you can also turn on the shortcuts everywhere. It is off at first, because WordTaxi then watches for your shortcuts in every app. There it does only what is safe in a program it doesn't know:

- No taxi, and nothing while the app is full screen, like a game.
- In an app that hides its text, it can only read the picture on your screen. It never copies or pastes there. For that, add the app to the list.

## Translate with

| | Cost | Your messages go to |
| --- | --- | --- |
| **This PC** | Free, 1.4 GB download, 1.5 GB of memory while you use it. Weaker with slang | Nobody |
| **ChatGPT** Plus or Pro plan | Counts toward your plan's usage | OpenAI |
| **API key** for DeepSeek, Claude or OpenCode | You pay for what you use | That service |

You can change it at any time. The one in use stays until the new one has passed a test.

A Claude subscription can't be used, because [Anthropic doesn't allow it in other apps](https://code.claude.com/docs/en/legal-and-compliance). OpenCode works with its pay-as-you-go credit, not with the Go subscription, which is [meant for coding agents](https://opencode.ai/docs/console/go).

## What it does with your messages

- It reads one message, what you selected or your draft, and only when you ask for it. Nothing else. Pictures of your screen are read on this PC and never saved.
- For Ctrl or Shift alone, it has to watch which keys go down and up, because Windows has no such shortcut. It does that only while one of your apps is in front, or the sample chat is open. If you turned on all other apps, it does it in those too. It looks for your shortcut and for whether you typed, and keeps no keys. With other keys, or with both shortcuts off, it only notices that you pressed something, not what. In both cases it also notices that you clicked or turned the wheel. If there is no app where you use it, or everything is off, it watches nothing at all. For the moment in which it pastes into an app that hides its text, like Gajim, it watches for any key or click, and stops if there is one.
- To know where to put the taxi, it looks where a message or your text box is. It also reads the text box to see whether it is empty, forgets the text at once, and sends it nowhere.
- Only that text goes to the service you picked. If there is no answer after three seconds, it goes there once more. There are no logs and no telemetry.
- Keys and sign-ins are encrypted for your Windows user. Chat names are stored only as hashes.
- It leaves your text alone if anything changed while it was translating, or if a mention, emoji or code would be lost. You get a Copy button instead.

Discord has no public rule about tools that read your own screen the way a screen reader does. Its terms ban scraping, so this app reads only what you point at.

## Build

Needs [Rust](https://rustup.rs) with the Visual Studio C++ tools, and Node 22 or later.

```
npm install
npx tauri build
```

The installer lands in `src-tauri/target/release/bundle/nsis`.

The website is in [site](site) and has its own texts in `site/locales`. `npm run site` shows it at http://localhost:4173, `npm run build:site` puts it into `site/dist`, and it works in any folder. The app's build doesn't contain it.

## Test

```
npm run check
npm test
npm run build:chat
cd src-tauri
cargo test
cargo test --test chat --test boxes --test window -- --ignored --test-threads=1
```

The last line needs Edge and `npx tauri build --no-bundle`. It uses a hidden desktop, so nothing shows up. `tests/live.rs` presses real keys and only starts when nobody has used the computer for four minutes. `cargo test --test presses -- --ignored` only taps Ctrl, and checks that Windows tells the app about it.

Two more, for apps that hide their text:

- `cargo test --test screen -- --ignored` reads messages from two pictures. Needs text recognition for English and Japanese.
- `cargo test --test gtk -- --ignored` swaps a draft in the kind of text box Gajim has. Needs `GTK_PYTHON`, a Python with GTK 4 and GtkSourceView.

`pwsh scripts/measure.ps1 -Name wordtaxi -Seconds 30` says what the running app costs: processor, memory, graphics and how often it wakes up, together with the web pages and the model that it started. [docs/performance.md](docs/performance.md) has the numbers and what keeps them low.

## Languages of the app

Every text is in `src/locales/en.json`. After changing one, update the other languages as [src/locales/TRANSLATING.md](src/locales/TRANSLATING.md) says. `npm run check` fails if one is missing or out of date. The translations were written by an AI model and not yet checked by people who speak the languages, so corrections are welcome.

## Credits

- [Hy-MT3 1.8B](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF) by Tencent (Apache-2.0) and [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT), downloaded when you pick **This PC**.
- [Whisper i18n](https://github.com/Shilo/whisper-i18n) (MIT) shows the app in the user's language.
- [QuickTranslate](https://github.com/sleax-dev/quicktranslate) (MIT) showed that Discord can be read this way.

How the design was chosen: [docs/research](docs/research/README.md). How it looks and sounds: [docs/brand.md](docs/brand.md#the-apps-look).

## License

[MIT](LICENSE) · [Terms & privacy](https://github.com/Shilo/Shilo/blob/main/TERMS.md)
