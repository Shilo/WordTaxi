# <img src="src-tauri/icons/icon.svg" width="40" alt=""> WordTaxi

Talk to anyone in your chat apps with two keys. Windows, free and open source. A prototype, made for Discord first. It also works in [other apps](#other-apps).

| You do | It does |
| --- | --- |
| Point at a message, press **Alt+W** | Shows it in your language |
| Type a message, press **Alt+T** | Swaps your text for a translation, in the same box |
| Press **Alt+T** again | Puts your own text back |

You press Enter yourself. The app never sends anything.

The first time you reply in a chat, it asks which language to use, and remembers it.

## Other apps

Add them under **Works in** in the settings. The app has to be open for that.

| | Examples | How it works there |
| --- | --- | --- |
| Shows Windows its text | Chats in Edge, Chrome or Firefox, and most Windows programs | The same as in Discord |
| Hides its text | Gajim | It copies your draft and pastes the translation. For messages, it reads the picture on your screen |

Where the text is hidden:

- **Your clipboard** is used for a moment and then put back. The app copies your draft the normal way, so it shows up in the Windows clipboard history if you have that on.
- **A message read off the screen** can have a wrong letter, and the bubble says so. For the exact text, select it first, then press Alt+W.
- **The languages it can read** are the ones Windows has text recognition for. You add more in the Windows settings, under Language.
- **One language for the whole app,** because Gajim doesn't say which chat is open. You can change it on each message.

## Translate with

| | Cost | Your messages go to |
| --- | --- | --- |
| **This PC** | Free, 1.4 GB download, 2 GB of memory. Weaker with slang | Nobody |
| **ChatGPT** Plus or Pro plan | Counts toward your plan's usage | OpenAI |
| **API key** for DeepSeek, Claude or OpenCode | You pay for what you use | That service |

You can change it at any time. The one in use stays until the new one has passed a test.

A Claude subscription can't be used, because [Anthropic doesn't allow it in other apps](https://code.claude.com/docs/en/legal-and-compliance). OpenCode works with its pay-as-you-go credit, not with the Go subscription, which is [meant for coding agents](https://opencode.ai/docs/console/go).

## What it does with your messages

- It reads one message when you press Alt+W, and your draft when you press Alt+T. Nothing else. Pictures of your screen are read on this PC and never saved.
- Only that text goes to the service you picked. There are no logs and no telemetry.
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

## Test

```
npm run check
npm test
npm run build:chat
cd src-tauri
cargo test
cargo test --test chat --test boxes --test window -- --ignored --test-threads=1
```

The last line needs Edge and `npx tauri build --no-bundle`. It uses a hidden desktop, so nothing shows up. `tests/live.rs` presses real keys and only starts when nobody has used the computer for four minutes.

Two more, for apps that hide their text:

- `cargo test --test screen -- --ignored` reads messages from two pictures. Needs text recognition for English and Japanese.
- `cargo test --test gtk -- --ignored` swaps a draft in the kind of text box Gajim has. Needs `GTK_PYTHON`, a Python with GTK 4 and GtkSourceView. It borrows your clipboard, so it waits until nobody uses the computer.

## Credits

- [Hy-MT3 1.8B](https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF) by Tencent (Apache-2.0) and [llama.cpp](https://github.com/ggml-org/llama.cpp) (MIT), downloaded when you pick **This PC**.
- [QuickTranslate](https://github.com/sleax-dev/quicktranslate) (MIT) showed that Discord can be read this way.

MIT license. How the design was chosen: [docs/research](docs/research/README.md). How it looks and sounds: [docs/brand.md](docs/brand.md).
