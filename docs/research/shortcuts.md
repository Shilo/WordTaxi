# Shortcuts: replace Alt+W and Alt+T with a double-tap of Ctrl

Proposal, 22 December 2026, changed after a review the same day. Not built. Try it in [shortcuts-mockup.html](shortcuts-mockup.html).

## Recommendation

| You do | It does |
| --- | --- |
| Point at a message, **double-tap Ctrl** | Shows it in your language |
| Type a reply, **double-tap Ctrl** | Swaps your text for a translation |
| **Double-tap Ctrl** again | Puts your own text back |

A small taxi sits on whatever the next double-tap will act on: the message you point at, or your text. Clicking the taxi does the same as the double-tap, so nobody has to know the shortcut.

## Settings

Try it in [shortcut-settings-mockup.html](shortcut-settings-mockup.html). The user asked for a separate setting for each direction. Two Claude Opus 5.6 threads worked on it without seeing each other's idea, and came to the same design.

| | How | Key |
| --- | --- | --- |
| **Read a message** | Double-tap, Hold or Press once | Ctrl |
| **Translate what you typed** | Double-tap, Hold or Press once | Ctrl |

- **One row for each job, always in view.** Pick the way with one click. Click the key and press another one.
- **Both start as double-tap Ctrl.** While they are the same, a line under them says what decides: the mouse or the keyboard, whichever came last. Different shortcuts never have to guess.
- **"Try it here"** has a sample message and reply, so people see what their shortcut does before they go back to the chat. It must use the real detector in Rust, or it proves nothing.
- **Nothing changes until the new key fits.** Esc cancels. "Reset" brings back double-tap Ctrl.

Which keys fit:

| Keys | Double-tap | Hold | Press once |
| --- | --- | --- | --- |
| Ctrl or Shift alone | yes | yes | no, it is part of other shortcuts |
| Ctrl or Alt with a letter or number | yes | yes | yes |
| An F key, except F12 | yes | yes | yes |

- **Refused:** Ctrl+A, C, V, X and Z (needed in the chat, and WordTaxi uses some of them in Gajim), Ctrl+Alt with a letter (types special letters), Alt alone (opens menus), the Windows key, F12 (kept by Windows), and keys that type.
- **One clash:** the same keys can't be pressed once for one job and double-tapped or held for the other, because the first press already acts. WordTaxi says so and offers a button that solves it. It never changes the other row by itself.
- **Later:** mouse side buttons, because the chat would also go back a page.
- **Left out:** timing sliders, left and right Ctrl as two keys, longer sequences, shortcuts per app, presets.
- **Considered:** one button per job that records whatever you do, as in [Superwhisper](https://superwhisper.com/docs/get-started/settings-shortcuts). It is less to read, but nobody sees that Hold exists. [VoiceInk](https://tryvoiceink.com/docs/shortcuts) lists the ways, as here.

## Why Alt+W and Alt+T don't work well

- **They twist one hand.** Harvard's RSI group names pressing key combinations with one contorted hand as [one of the most common mistakes](https://rsi.deas.harvard.edu/preventing.html), Ctrl and Alt included. Its advice is to use both hands. Here the other hand is on the mouse, pointing at the message, so any "hold this, press that" shortcut has the same fault. Moving to Ctrl+something wouldn't fix it.
- **The letters mean nothing.** Recognizing beats [recalling](https://www.nngroup.com/articles/recognition-and-recall/), and nothing on screen says W or T.
- **Printing the shortcut on screen isn't enough.** In a [CHI 2007 study](https://www.dgp.toronto.edu/~ravin/papers/chi2007_learninghotkeys.pdf), 7 of 14 people who saw shortcuts next to menu items never used one.

## Why double-tap Ctrl

- **Translators already use it on Windows:** [DGTranslate](https://github.com/Blush/DGTranslate), QTranslate ([mentioned here](https://discussion.listary.com/t/change-twice-ctrl-tu-custom-value/5228)) and [MacLinguist](https://www.producthunt.com/posts/maclinguist).
- **Microsoft uses it too.** PowerToys' Find My Mouse starts with a double left Ctrl by default.
- **It types nothing** and needs no second finger.

## The hard part: one key, two jobs

The first review chose two keys, because you are often mid-reply when a message arrives and one key would guess wrong. Its condition for one key was that people can predict what it will do. Three rules meet that:

1. **It acts on what you touched last.** Moved the mouse onto a message: it reads. Typed: it translates your text. A nudge of the mouse doesn't count.
2. **While it is translating, another double-tap does nothing.** People tap again when they have to wait.
3. **While a message is open, a double-tap only closes it.** After that, or when you type or point elsewhere, it is about your reply again.

The first version went back to your reply as soon as the message opened. The review showed that an impatient second double-tap then sent a half-written draft to the translation service.

One wrong guess is left: you typed last, a new message slides under a resting pointer, and you double-tap to read it. That translates your draft. The taxi on your text is the warning, one more double-tap puts the text back, and WordTaxi never posts anything. But the draft did go to the translation service.

## What can go wrong

| Risk | Answer |
| --- | --- |
| Windows shortcuts can't be "Ctrl twice", so WordTaxi must watch key presses | Only while an app you switched on is in front. Look only for the double-tap, store nothing, and say so in the README |
| An antivirus may distrust an app that watches keys | Use raw input, which [Microsoft recommends](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc) over a keyboard hook. PowerToys does this |
| Ctrl+C, then Ctrl+V, looks like two taps | Any other key or click cancels it, as in [PowerToys](https://raw.githubusercontent.com/microsoft/PowerToys/main/src/modules/MouseUtils/FindMyMouse/FindMyMouse.cpp). So does the wheel, because Ctrl+wheel zooms. A long press doesn't count |
| Someone doesn't want WordTaxi to watch keys | Combinations and F keys work through Windows' own shortcuts, in all three ways. Only Ctrl or Shift alone needs watching |
| Another program uses double Ctrl too: Find My Mouse, [Listary](https://discussion.listary.com/t/how-to-disable-ctrl-ctrl/3282) | Another key in settings. Windows can't tell us about this clash |
| Push-to-talk on Ctrl | The same setting. Games aren't affected, because it only works in apps you switched on |
| The taxi gets in the way | It appears after the pointer rests 0.3 s. NN/g advises [0.3 to 0.5 s](https://www.nngroup.com/articles/timing-exposing-content) before showing content on hover. It can be switched off |
| The taxi would have to read every message you pass | It needs only the message's position. The text is read when you double-tap or click |
| Looking for messages slows Discord down | Look up the one point under a resting pointer, never the whole window. Hide the taxi while scrolling |
| Gajim shows Windows nothing: no text box, no messages | There, use only rule 1 and show no taxi. Read the screen around the pointer on a double-tap, never on hover. Being built on `t3/expand-app-textbox-support` |

## What else was considered

| Option | Why not |
| --- | --- |
| **Double-tap for your text, hold Ctrl for their message** (the reviewer's idea) | It never guesses, so the case above can't happen, and it suits Gajim. But it is two things to remember, and a pause before Ctrl+C can open a bubble. In the mock-up to compare. The best second choice |
| **No keys:** rest the pointer to read, three spaces to translate, as in [Immersive Translate](https://immersivetranslate.com/en/docs/usage/) | Bubbles open when you only pause, and each sends that message to your translator |
| Three spaces for replies only | A second gesture to remember. Good addition later |
| Translate every message by itself | Discord's scraping rule is unclear for this. Still planned second, as live captions |
| Ctrl+Space | Switches the keyboard language on many Asian-language PCs |
| Double Shift | Taps happen while typing capitals. Five in a row open Sticky Keys |
| Double Alt | Opens menus |
| Right Alt | Types special characters on many European keyboards |
| F keys | Need Fn on many laptops |
| Mouse side button | Not on every mouse, and a popular push-to-talk button |
| Ctrl+Shift+T, as in [QuickTranslate](https://github.com/sleax-dev/quicktranslate) | Three keys, and it reopens a tab in browsers |

## Building it

1. The three ways, the rules, the settings, and the taxi on your own text.
2. The taxi on messages.

Notes from the review:

- Tauri's window library already [registers for raw input](https://docs.rs/crate/tao/0.38.0/source/src/platform_impl/windows/raw_input.rs), and Windows allows [one window per device class in a program](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerrawinputdevices): the last to ask. So register after Tauri starts, with a hidden window on the desktop thread, and test it with the settings window opened and closed.
- That thread can wait 1 to 2 seconds for a chat app. Measure taps by the time in the message, not by when it is handled, and drop taps made while typing a translation.
- Act when the second tap is let go. For a hold, start after 0.5 s and type only after the key is up. Today WordTaxi gives up after 2 s of waiting for that, which is too soon for a hold.
- Keep waiting until all keys are up before typing.
- Mark WordTaxi's own key presses and ignore only those, so key remappers and remote desktops still work.
- `desktop.rs`, `uia.rs` and `keys.rs` are also being changed for Gajim. Start after that is merged.

## Checked and not checked

- On this PC, double Ctrl is free: Find My Mouse is off, and so is Windows' "show pointer with Ctrl".
- Discord's [own list](https://discord.com/blog/how-to-use-keyboard-shortcuts-on-discord-create-custom-keybinds) has no double-tap. Its two help pages couldn't be opened.
- The review came from another Claude Opus 5.6 thread that is adding Gajim. Its two claims about raw input were checked again: both are right.
- No study was found that compares double-taps with key combinations. The case for it rests on the points above.
- The mock-up's rules were tested with simulated keys: read, translate, put back, mid-reply, impatient taps, Ctrl+C then Ctrl+V, zooming with the wheel, a long press. Not tested: the same in Discord, or with an antivirus.
