# Shortcuts: replace Alt+W and Alt+T with a double-tap of Ctrl

Proposal, 22 December 2026. Not built. Try it in [shortcuts-mockup.html](shortcuts-mockup.html).

## Recommendation

| You do | It does |
| --- | --- |
| Point at a message, **double-tap Ctrl** | Shows it in your language |
| Type a reply, **double-tap Ctrl** | Swaps your text for a translation |
| **Double-tap Ctrl** again | Puts your own text back |

A small taxi sits on whatever the next double-tap will act on: the message you point at, or your text. Clicking the taxi does the same as the double-tap, so nobody has to know the shortcut.

Settings offer another key to double-tap, or two shortcuts of your own.

## Why Alt+W and Alt+T don't work well

- **They twist one hand.** Harvard's RSI group names pressing key combinations with one contorted hand as [one of the most common mistakes](https://rsi.deas.harvard.edu/preventing.html), Ctrl and Alt included. Its advice is to use both hands. Here the other hand is on the mouse, pointing at the message, so any "hold this, press that" shortcut has the same fault. Moving to Ctrl+something wouldn't fix it.
- **The letters mean nothing.** Recognizing beats [recalling](https://www.nngroup.com/articles/recognition-and-recall/), and nothing on screen says W or T.
- **Printing the shortcut on screen isn't enough.** In a [CHI 2007 study](https://www.dgp.toronto.edu/~ravin/papers/chi2007_learninghotkeys.pdf), 7 of 14 people who saw shortcuts next to menu items never used one.

## Why double-tap Ctrl

- **Translators already use it on Windows:** [DGTranslate](https://github.com/Blush/DGTranslate), QTranslate ([mentioned here](https://discussion.listary.com/t/change-twice-ctrl-tu-custom-value/5228)) and [MacLinguist](https://www.producthunt.com/posts/maclinguist).
- **Microsoft uses it too.** PowerToys' Find My Mouse starts with a double left Ctrl by default.
- **It types nothing** and needs no second finger.

## The hard part: one key, two jobs

The first review chose two keys, because you are often mid-reply when a message arrives and one key would guess wrong. Its condition for one key was that people can predict what it will do. Two rules meet that:

1. **It acts on what you touched last.** Moved the mouse onto a message: it reads. Typed: it translates your text. A nudge of the mouse doesn't count.
2. **After reading, it goes back to your reply** if you have one. Without this rule you couldn't translate while the pointer still rests on the message.

A wrong guess costs one more double-tap. Reading changes nothing, a translation can be put back, and WordTaxi never sends.

## What can go wrong

| Risk | Answer |
| --- | --- |
| Windows shortcuts can't be "Ctrl twice", so WordTaxi must watch key presses | Only while an app you switched on is in front. Look only for the double-tap, store nothing, and say so in the README |
| An antivirus may distrust an app that watches keys | Use raw input, which [Microsoft recommends](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelkeyboardproc) over a keyboard hook. PowerToys does this |
| Ctrl+C, then Ctrl+V, looks like two taps | Any other key or click in between cancels it, as in [PowerToys](https://raw.githubusercontent.com/microsoft/PowerToys/main/src/modules/MouseUtils/FindMyMouse/FindMyMouse.cpp). A long press doesn't count |
| Another program uses double Ctrl too: Find My Mouse, [Listary](https://discussion.listary.com/t/how-to-disable-ctrl-ctrl/3282) | Another key in settings. Windows can't tell us about this clash |
| Push-to-talk on Ctrl | The same setting. Games aren't affected, because it only works in apps you switched on |
| The taxi gets in the way | It appears after the pointer rests 0.3 s. NN/g advises [0.3 to 0.5 s](https://www.nngroup.com/articles/timing-exposing-content) before showing content on hover. It can be switched off |
| The taxi would have to read every message you pass | It needs only the message's position. The text is read when you double-tap or click |

## What else was considered

| Option | Why not |
| --- | --- |
| **No keys:** rest the pointer to read, three spaces to translate, as in [Immersive Translate](https://immersivetranslate.com/en/docs/usage/) | Bubbles open when you only pause, and each sends that message to your translator. In the mock-up to compare |
| Three spaces for replies only | A second gesture to remember. Good addition later |
| Translate every message by itself | Discord's scraping rule is unclear for this. Still planned second, as live captions |
| Ctrl+Space | Switches the keyboard language on many Asian-language PCs |
| Double Shift | Taps happen while typing capitals. Five in a row open Sticky Keys |
| Double Alt | Opens menus |
| Right Alt | Types special characters on many European keyboards |
| F keys | Need Fn on many laptops |
| Mouse side button | Not on every mouse, and a popular push-to-talk button |
| Ctrl+Shift+T, as in [QuickTranslate](https://github.com/sleax-dev/quicktranslate) | Three keys, and it reopens a tab in browsers |

## Checked and not checked

- On this PC, double Ctrl is free: Find My Mouse is off, and so is Windows' "show pointer with Ctrl".
- Discord's [own list](https://discord.com/blog/how-to-use-keyboard-shortcuts-on-discord-create-custom-keybinds) has no double-tap. Its two help pages couldn't be opened.
- No study was found that compares double-taps with key combinations. The case for it rests on the points above.
- The mock-up's rules were tested with simulated keys: read, translate, put back, mid-reply, Ctrl+C then Ctrl+V, a long press. Not tested: the same in Discord, or with an antivirus.
