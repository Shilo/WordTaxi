# WordTaxi brand assets

Use these files to link to WordTaxi, feature it in a project, or write about it.

## Logos

All logos have transparent backgrounds. The previews follow your theme. Choose the `-light` file for a light background and the plain filename for a dark one.

| Preview | Best for | Download |
| --- | --- | --- |
| <picture><source media="(prefers-color-scheme: dark)" srcset="../public/brand/horizontal.svg"><img src="../public/brand/horizontal-light.svg" width="200" alt="WordTaxi horizontal logo"></picture> | Headers, footers, sponsor rows and text links | Dark background [SVG](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/horizontal.svg)<br>Light background [SVG](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/horizontal-light.svg) |
| <picture><source media="(prefers-color-scheme: dark)" srcset="../public/brand/stacked.svg"><img src="../public/brand/stacked-light.svg" width="140" alt="WordTaxi stacked logo"></picture> | Centered placements, cards and README headers | Dark background [SVG](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/stacked.svg)<br>Light background [SVG](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/stacked-light.svg) |

## Icons

The app icon has its own dark background. The taxi, called the mark, is transparent and works on light and dark backgrounds.

| Preview | Best for | Download |
| --- | --- | --- |
| <img src="../public/brand/icon.svg" width="80" alt="WordTaxi taxi on a dark tile"> | Avatars, app tiles and square links at 32 px and larger | [SVG](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/icon.svg) · [PNG 1024 px](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/icon.png) |
| <img src="../public/brand/mark.svg" width="64" alt="WordTaxi taxi"> | The taxi alone, where the name already appears nearby | [SVG](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/mark.svg) |
| <img src="../public/brand/favicon.svg" width="32" alt="WordTaxi favicon"> | Browser tabs and small links, with its own drawing at 16 px | [SVG](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/favicon.svg) · [ICO 16 to 48 px](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/favicon.ico) · [PNG 16 px](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/favicon-16.png) · [32 px](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/favicon-32.png) · [48 px](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/brand/favicon-48.png) |

## Social preview

Link previews and the GitHub repository share this 1280 × 640 image. [Download PNG](https://raw.githubusercontent.com/Shilo/WordTaxi/main/public/og.png).

<img src="../public/og.png" alt="The WordTaxi logo with greetings in many languages around it, above the line Takes your words to any language. Translate your chats with a double-tap of Ctrl." width="640">

## Colors

| Name | Hex | Use |
| --- | --- | --- |
| Taxi yellow | `#FFC21A` | Taxi, and the sign behind "Taxi" |
| Ink | `#1F1B12` | Outlines, "Taxi", and "Word" on light backgrounds |
| Ivory | `#F4F2EC` | "Word" on dark backgrounds |
| White | `#FFFFFF` | Roof sign, headlights and teeth |
| Night | `#171611` | Icon tile and social preview background |

## Link to WordTaxi

Save both horizontal SVGs in your site's `/brand/` folder. This link follows the reader's color preference. If your header stays dark in both themes, use `horizontal.svg` throughout.

```html
<a href="https://github.com/Shilo/WordTaxi">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="/brand/horizontal.svg">
    <img src="/brand/horizontal-light.svg" alt="WordTaxi" width="202" height="44">
  </picture>
</a>
```

For a square link, save `icon.svg` in the same folder.

```html
<a href="https://github.com/Shilo/WordTaxi">
  <img src="/brand/icon.svg" alt="WordTaxi" width="48" height="48">
</a>
```

## Usage guidelines

- Write **WordTaxi** as one word with a capital W and T.
- Leave at least the width of a headlight clear around the logo.
- Keep the proportions and colors intact. Don't stretch, rotate, recolor or add effects to the artwork.
- Use a plain background with enough contrast. Use the icon if the name would be too small.
- Don't use the artwork as your own mark or suggest that WordTaxi endorses or sponsors your project.

WordTaxi uses the [MIT license](../LICENSE). For questions about the artwork, [open an issue](https://github.com/Shilo/WordTaxi/issues/new).

---

## Maintaining the brand artwork

This section is for contributors.

The taxi is also a speech bubble: the tail hangs from the car. It has no letters and no checkerboard, because both turn to noise in the taskbar. In the logo, "Taxi" stands on a yellow sign, because yellow text is hard to read on white. The name is set in Fredoka and the greetings in other rounded typefaces, all under the Open Font License. The letters are outlined paths, so no font has to be installed.

### Masters

| File | What it is |
| --- | --- |
| [src-tauri/icons/icon.svg](../src-tauri/icons/icon.svg) | The taxi, for 28 px and more |
| [src-tauri/icons/make.mjs](../src-tauri/icons/make.mjs) | The drawings for 16, 20 and 24 px, made pixel by pixel |
| [scripts/brand/wordmark.svg](../scripts/brand/wordmark.svg) | The name |
| `scripts/brand/og-*.svg` | The greetings and the two lines of the social preview |

### Rebuild the exports

Run both from the repository root, and commit the results with the masters. The second needs [uv](https://docs.astral.sh/uv/).

```sh
npm run icons
uv run scripts/brand.py
```

`npm run icons` makes `icon.ico`, `icon.png` and `icon-small.svg` for the app. Windows blurs what it has to shrink, so `icon.ico` has a drawing for each size the app shows at 100% to 350%. The [brand script](../scripts/brand.py) makes everything in [public/](../public/).

### Update the social preview

[og.png](../public/og.png) is an opaque 1280 × 640 PNG under 1 MB. Keep the logo and the text at least 64 px from each side and 32 px from the top and bottom, with nothing behind them. [settings.html](../settings.html) names the image in its Open Graph tags. After a change, update the `og:image:alt` text there and the alt text above. Then upload the same file in the [repository settings](https://github.com/Shilo/WordTaxi/settings) under **General → Social preview → Edit**, because GitHub keeps its own copy.

### The app's look

**Airmail.** Words travel from one language to another, so the app is pale letter blue by day and night blue in the dark, with deep airmail blue for the header and for what is chosen. [DESIGN.md](../DESIGN.md) has every rule.

**The road** is the dashed line that the words travel along. It splits from the shortcut to its two jobs, lies between the two languages, moves past the taxi while it translates, and fills up during a download. It is never only decoration.

**Yellow means "press this".** It marks the keys of the shortcuts while they work, and the one button to press next. It is always a filled area with dark text, never text, a line or a border: on white it has a contrast of only 1.6.

| Use | Light | Dark |
| --- | --- | --- |
| Window | `#dfe9f4` | `#0d1626` |
| Cards | `#fbfdff` | `#17233a` |
| The bubble | `#f1f6fc` | `#17233a` |
| Header and shortcut | `#123a72` | `#17427f` |
| What is chosen or on | `#123a72` | `#bcd4f7` |
| Text | `#13233b` | `#eef4fc` |
| Second line | `#4a5c75` | `#abbbd2` |
| Edges of controls | `#677b95` | `#7a8eac` |
| Taxi yellow, with `#1f1b12` on it | `#ffc21a` | `#ffc21a` |
| Problems, always with an icon | `#b3261e` | `#ffa69e` |

The colors live in `src/base.css`. The font is the one Windows 11 uses, so all languages look right. "Continue with ChatGPT" stays black (white in the dark), to look like OpenAI's own button.

**Words:** short, plain and friendly. Say what happened first, then what to do. "You" is the user, and the app calls itself WordTaxi, never "I".

**Rules for the layout**

- One page once it works. Setting up a translator has its own view, behind "Change".
- The working translator stays in use until another one has passed a test. Looking never switches.
- A problem shows where it can be fixed, with the button that fixes it. Codes go under "Details".
- The shortcut comes first, drawn once if it does both jobs. Changing it is behind "Shortcuts".
- What a setting does is there before it is turned on. What can't be undone takes a second click.
- The bubble shows the translation big, what was translated small above it, and the way it went below.

### Product copy

Use this paragraph for the README, the GitHub About text, `package.json` and link previews (`og:description`). The first sentence is the catchphrase.

> Takes your words to any language. Read messages in your language and reply in theirs, right in the chat.
