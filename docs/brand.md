# WordTaxi's look

**Name:** WordTaxi, one word, capital W and T.

**Icon:** a talking taxi that is also a speech bubble: the tail hangs from the car. It has no letters and no checkerboard, because both turn to noise in the taskbar. `icon.svg` is for 28 px and more. For 16, 20 and 24 px, `src-tauri/icons/make.mjs` has drawings made pixel by pixel. After a change to any of them, `npm run icons` makes `icon.ico`, `icon.png` and `icon-small.svg` again. Windows blurs what it has to shrink, so `icon.ico` has a drawing for each size the app shows at 100% to 350%.

**Yellow means "press this".** It marks the keys of the two shortcuts while they work, and the one button to press next. It is always a filled area with dark text, never text, a line or a border: on white it has a contrast of only 1.6.

| Use | Light | Dark |
| --- | --- | --- |
| Window | `#f4f3f0` | `#171611` |
| Cards and the bubble | `#ffffff` | `#23211b` |
| Text | `#1f1b12` | `#f4f2ec` |
| Second line | `#625d52` | `#b5b0a3` |
| Edges of controls | `#8a8473` | `#8a8473` |
| Taxi yellow, with `#1f1b12` on it | `#ffc21a` | `#ffc21a` |
| Problems, always with an icon | `#b3261e` | `#ff9d94` |

The colours live in `src/base.css`. The font is the one Windows 11 uses, so all languages look right. "Continue with ChatGPT" stays black (white in the dark), to look like OpenAI's own button.

**Words:** short, plain and friendly. Say what happened first, then what to do. "You" is the user, and the app calls itself WordTaxi, never "I".

**Rules for the layout**

- One page once it works. Setting up a translator has its own view, behind "Change".
- The working translator stays in use until another one has passed a test. Looking never switches.
- A problem shows where it can be fixed, with the button that fixes it. Codes go under "Details".
- The bubble shows the translation first, then one quiet line with the taxi.
