---
name: WordTaxi
description: Airmail. Words travel from one language to another, and the app shows the way they go.
colors:
  page: "#dfe9f4"
  page-dark: "#0d1626"
  panel: "#fbfdff"
  panel-dark: "#17233a"
  panel-bubble: "#f1f6fc"
  hover: "#dfe9f5"
  hover-dark: "#24344f"
  line: "#c5d3e3"
  line-dark: "#2e405e"
  edge: "#677b95"
  edge-dark: "#7a8eac"
  ink: "#13233b"
  ink-dark: "#eef4fc"
  soft: "#4a5c75"
  soft-dark: "#abbbd2"
  band: "#123a72"
  band-dark: "#17427f"
  on-band: "#ffffff"
  soft-on-band: "#c9dbf3"
  chosen: "#123a72"
  chosen-dark: "#bcd4f7"
  on-chosen: "#ffffff"
  on-chosen-dark: "#0d1626"
  taxi: "#ffc21a"
  taxi-hover: "#ffd45c"
  on-taxi: "#1f1b12"
  bad: "#b3261e"
  bad-dark: "#ffa69e"
  good: "#1c6b45"
  good-dark: "#7fd6a4"
  link: "#1a52a3"
  link-dark: "#9cc3fa"
  openai: "#000000"
  openai-dark: "#ffffff"
typography:
  display:
    fontFamily: "'Segoe UI Variable Display', 'Segoe UI', system-ui, sans-serif"
    fontSize: "20px"
    fontWeight: 600
    lineHeight: "26px"
  headline:
    fontFamily: "'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 600
    lineHeight: "22px"
  title:
    fontFamily: "'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 600
    lineHeight: "20px"
  translation:
    fontFamily: "'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif"
    fontSize: "16px"
    fontWeight: 400
    lineHeight: "24px"
  body:
    fontFamily: "'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif"
    fontSize: "14px"
    fontWeight: 400
    lineHeight: "20px"
  small:
    fontFamily: "'Segoe UI Variable Text', 'Segoe UI', system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: "18px"
rounded:
  tag: "4px"
  key: "5px"
  control: "6px"
  key-large: "7px"
  area: "8px"
  floating: "10px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "12px"
  lg: "16px"
components:
  button-plain:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    padding: "5px 12px"
  button-plain-hover:
    backgroundColor: "{colors.hover}"
  button-main:
    backgroundColor: "{colors.taxi}"
    textColor: "{colors.on-taxi}"
    typography: "{typography.title}"
    rounded: "{rounded.control}"
    padding: "5px 12px"
  button-main-hover:
    backgroundColor: "{colors.taxi-hover}"
  button-black:
    backgroundColor: "{colors.openai}"
    textColor: "{colors.on-band}"
    typography: "{typography.title}"
    rounded: "{rounded.control}"
    padding: "5px 12px"
  key:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    rounded: "{rounded.key}"
    padding: "0 7px"
  key-large:
    backgroundColor: "{colors.taxi}"
    textColor: "{colors.on-taxi}"
    rounded: "{rounded.key-large}"
    padding: "5px 14px"
  group:
    backgroundColor: "{colors.panel}"
    textColor: "{colors.ink}"
    rounded: "{rounded.area}"
  row:
    padding: "12px 16px"
  segment-chosen:
    backgroundColor: "{colors.chosen}"
    textColor: "{colors.on-chosen}"
    rounded: "{rounded.key}"
    padding: "4px 12px"
  switch:
    width: "40px"
    height: "22px"
    rounded: "11px"
  bubble:
    backgroundColor: "{colors.panel-bubble}"
    textColor: "{colors.ink}"
    rounded: "{rounded.floating}"
    padding: "10px 14px"
  bubble-tool:
    textColor: "{colors.soft}"
    rounded: "{rounded.control}"
    height: "28px"
    padding: "0 6px"
---

# Design System: WordTaxi

## Overview

**Creative North Star: "Airmail"**

Words travel from one language to another, and the app shows that trip. It is pale letter blue by day and night blue in the dark. Deep airmail blue is for the header and for what is chosen. Taxi yellow shows what to press.

There are two windows. The bubble is small and lies on top of someone's chat. The settings window is opened rarely. Both are quiet: the translation, or the thing to do next, comes first.

The website in `site/` takes the same look further. What is different there is in [The website](#the-website). Everything else in this file is about the app.

The styles are in `src/base.css` (shared), `src/settings.css` and `src/bubble.css`. The small parts are in `src/dom.ts`. If this file and the CSS differ, the CSS is right, and this file needs a change.

**Key Characteristics:**

- Blue tones, with one yellow that means "press this".
- A dashed road that shows where words go.
- Areas are told apart by tone, not by outlines.
- Small corners, tight rows, and Windows' own typeface.
- Nothing moves while someone reads it or points at it.

## Colors

Use the CSS variables, never a new hex value. Most tokens have a value for light and one for dark, written with `light-dark()`. Here the dark one ends in `-dark`. In the CSS both have one name, such as `--page`.

### Primary

- **Airmail blue** (`--band`): the header, and the shortcut area while the shortcuts work. Text on it is `--on-band`, and second lines and roads are `--soft-on-band`.
- **Chosen** (`--chosen`, with `--on-chosen` on it): the picked option, a switch that is on, the "In use" tag, an open language button, the finished part of a download. In the dark it is a pale blue.
- **Taxi yellow** (`--taxi`, with `--on-taxi` on it): what to press. `--taxi-hover` is for the mouse over a yellow button.

### Neutral

- **Page** (`--page`): the ground of the settings window, and the inside of text boxes.
- **Panel** (`--panel`): groups, controls and keys. The bubble has its own, slightly bluer panel in light, because a white one would be lost in a white chat.
- **Hover** (`--hover`): a control under the mouse. It is also the second tone in an area: the foot of the bubble, a reply, an app in the list.
- **Line** (`--line`): the hairline between rows. It is also the hover color for something that already lies on `--hover`.
- **Edge** (`--edge`): the border of controls and of what floats, and the road.
- **Ink** and **soft** (`--ink`, `--soft`): text, and second lines.

### States

- **Bad** (`--bad`): problems, always with the alert icon. Also the button that removes something.
- **Good** (`--good`): the tick after something worked.
- **Link** (`--link`): links.

### Named Rules

**The Yellow Rule.** Yellow means "press this": the shortcut keys while they work, and the one button to press next. It is always a filled area with dark text, never text, a line or a border. If a problem already has the yellow button, nothing else gets one.

**The Contrast Rule.** Text has a contrast of at least 4.5:1 and the edge of a control at least 3:1, in both themes. In light, do not put `--soft` text on `--line` (4.48:1). Use `--ink` there. A color never says something alone: add an icon or words.

## Typography

**Body Font:** 'Segoe UI Variable Text', then 'Segoe UI', system-ui, sans-serif

**Display Font:** 'Segoe UI Variable Display', then the same

This is Windows' own typeface, because the app has 40 languages and Windows has fitting letters for all of them. Do not add a font. Only code in a message uses Consolas.

### Hierarchy

- **Display** (600, 20px/26px): the title of a settings view.
- **Headline** (600, 16px/22px): the title above a list. A dialog has 18px/24px. A translator and the two jobs of the shortcut have 15px.
- **Title** (600, 14px/20px): the name of a setting. Yellow and black buttons are also 600.
- **Translation** (400, 16px/24px): the translation and the reply in the bubble. It is the biggest text there.
- **Body** (400, 14px/20px): everything else.
- **Small** (400, 13px/18px): second lines, hints, details. In the bubble its lines are 20px high where they stand beside buttons. The "In use" tag has 12px, and nothing in the interface is smaller.

## Layout

The settings window is 560 × 720 at first and 400 × 420 at least. It has one column of up to 580px with at least 16px on each side. Only blue areas go from edge to edge. Areas are 12px apart. A row has 12px above and below and 16px at the sides: the name and its hint first, the control at the end. Inside a line, gaps are 8px and 12px.

There is one breakpoint, 480px. Below it a select goes under its name and takes the full width, and buttons in the translator list may wrap.

The bubble is as big as its text needs. It is up to 424px wide, 480px with a translation or tools, and 640px once the translation has more than 6 lines. Around it are 10px for the shadow.

Some languages need much more room than English. Let text wrap, and never give a button a fixed width.

For right to left, use logical properties (`margin-inline-start`, `inset-inline-end`). The layout and the arrows along the text turn around, and so does the road. The logo and the keys do not. The icons that turn are listed in `base.css`, so add a new arrow there. Text that someone wrote keeps its own direction (`unicode-bidi: plaintext`, `dir="auto"` or `apart()`).

### Named Rules

**The Stay Put Rule.** In the bubble, nothing that someone reads or points at moves. A longer reply gets more lines, not more width. A list opens above its button when there is no room under it, and the button stays where it is.

## Elevation & Depth

The settings window is flat. Depth comes from tone: page, panel, hover. The bubble has the only shadow, because it lies on top of another app: `0 3px 9px`, in `#0d162638` (light) or `#0009` (dark). A dialog has no shadow. It darkens the page behind it with `#0d1626a6`.

### Named Rules

**The Tone Rule.** Areas are told apart by tone, not by outlines. The only outlined area on the page is a problem. The bubble and dialogs have an edge because they float, and controls have one because they can be pressed.

## Shapes

Corners are small: 4px for tags, 5px for keys, 6px for controls, 8px for areas, 10px for what floats. Radio buttons and the knob of a switch are round. Borders are 1px. A key has a thicker lower edge (2px, or 3px for the large one).

Icons are drawn in a 16px box with 1.6px lines and round ends, in the color of the text. The alert icon is the exception: filled and 18px. Add new ones to `icons` in `src/dom.ts`.

The road has dashes of 7px in every 12px and is 2px high. The bend in the shortcut area is a dashed border with a 10px corner. The road of a download is 4px high.

## Components

### Buttons

All are at least 32px high, with 5px 12px inside, a 1px edge and 6px corners.

- **Plain** (`.plain`): the normal button. It turns `--hover` under the mouse.
- **Main** (`.main`): the yellow one. It has a dark edge in light, because yellow is too pale on paper.
- **Black** (`.black`): only for "Continue with ChatGPT". It is black (white in the dark), like OpenAI's own button. If it solves the problem, there is no yellow button beside it.
- **Quiet** (`.quiet`): on the blue area, with a clear background and an edge in `--soft-on-band`.
- **Danger** (`.plain.danger`): text and edge in `--bad`. For the second click that removes something.
- **Link** (`.link`): blue text, underlined under the mouse. Links to the browser end with the "out" arrow.

**States, for all controls.** Focus is a 2px outline in `--ink`, 2px away, or in `--on-band` on blue. A pressed button goes down 1px. Disabled is 55% opaque. Background colors change in .16s.

### Keys

`keys('Ctrl+V')` draws them with the names on the user's keyboard. They are `--panel` with an `--edge` border. Only the large ones in the shortcut area are yellow, and only while they work. If another program has taken a key, it is empty with a dashed edge.

### The road

The dashed line the words travel (`road()` in `src/dom.ts`).

- In the settings it splits from the key to its two jobs. If the jobs have different keys, each has its own road.
- In the bubble it lies between the two languages.
- Inside `.busy`, while something is being translated, its dashes move past the taxi (.45s for each dash, without end).
- During a download it fills up, and the taxi is as far as the download is.
- It also runs along the lower edge of the header, where the taxi stands.

**The Road Rule.** The road shows a way that words or a download take. Never use it only as decoration, for example to separate two areas. With less motion it stands still, and controls change at once.

### Header and shortcut area

Every settings view starts with the blue header. At home it has the logo and whether the app is ready. The shortcut area under it is just as blue while the shortcuts work. If they can't, it becomes a normal panel with plain keys.

### Groups and rows

Settings that belong together are in one `.group`, with a `.row` for each and a hairline between them. Use `row()` and `toggle()` in `src/settings.ts`. A group has a transparent 1px border, which Windows draws in high contrast. Do not remove it. The result of a change is shown in the row where it was made (`news()`).

### Problems

`.trouble` is a panel with a 1px edge in `--bad` and the alert icon. It says what happened, then what to do, and has the button that fixes it. In the bubble a problem has the icon and a bold first line.

### Inputs

- **Select**: like a plain button, with an arrow at the end, up to 230px wide.
- **Text box**: `--page` inside, so that it looks open to write in.
- **Switch**: 40px by 22px, with a 12px knob. On is `--chosen`. The whole row can be clicked.
- **Radio button**: 18px. The picked one has a 5px ring in `--chosen`.
- **Segments** (`.services`): two to four short options side by side, or four in two lines in a narrow window. The picked one is filled with `--chosen` and 600.

### The bubble

From top to bottom: what was translated (small, one line, opens with a click), the translation (big), and the foot in `--hover` with the taxi, the two languages and the tools. Settings and close are always in the upper corner. Tools are 28px high, without an edge, in `--soft`, and turn `--ink` under the mouse. A new tool needs a name for its tooltip and for screen readers.

While it translates, bars in `--line` stand where the text will be. They appear only after .3s, because most translations are faster.

### High contrast

Windows replaces all colors with its own. What is said only by a filled area must then use a system color: `Highlight` for chosen, `CanvasText` for the road and the alert icon, `ButtonText` for the knob. These rules are at the end of `base.css` and `settings.css`. Add one there if a new part loses its meaning.

## The website

**Creative North Star: "Two sides"**

Blue is their side, in their language. Paper is yours. Everything big on the page is what a friend wrote, and the border between the two colors runs through its last line. The letters change color there. The site uses `src/base.css`, so its colors, its keys and its road are the app's. Its own styles are in `site/src`: `page.css` for the page, `poster.css` for the two sides, `exchange.css` for a chat, `chooser.css` for "Who sees the text".

- **The two sides.** `.big` holds the letters and `.side` the blue behind them. Both are measured from the same box, so the border is always in the same place: `--over` is how much of the letters lies on paper. The border lies flat, except where the message is Japanese (it runs from the top down) or is about apps. In one column only the Japanese one stands.
- **The road** (`way.ts`) goes from the end of a message to its translation and changes color on the border. It is gone when the bubble is closed. The Road Rule holds here too.
- **The taxi** stands on the box or beside the message that Ctrl acts on, nowhere else. When you translate your reply it drives along the box once and leaves the words in their language behind it, white on blue. It never drives away with a reply, because WordTaxi never sends anything.
- **Yellow** is the Ctrl key and the button to press next. The taxi is the logo artwork.
- **Type.** Every friend writes in a voice of their own: Fredoka in several widths and weights, Dela for Japanese, Bagel for Korean, Huangyou for Chinese. Titles and replies are in Fredoka. The bubble and all facts are in Windows' own typeface, as in the app. The fonts are files of the site, never loaded from elsewhere.
- **Sizes.** Text is at least 15px and whatever can be pressed at least 44px high. From 1000px down it is one column, with the key and the button in a bar at the bottom.
- **Low windows.** The size of the letters depends on the height too, so that the first reply fits on the first screen.

## Do's and Don'ts

These are the app's.

### Do:

- **Do** use the tokens and the parts that are there before you make a new one.
- **Do** make at most one button yellow, the one to press next. If people have to choose between equal ways, none is.
- **Do** check a new part in light, dark, high contrast and right to left, with less motion, and at 400px wide with a long language such as German or Tamil.
- **Do** show a problem where it can be fixed, with the button that fixes it.
- **Do** keep the logo artwork as it is.

### Don't:

- **Don't** use yellow for text, lines, borders or decoration.
- **Don't** put an outline around an area, unless it is a problem or it floats.
- **Don't** move or resize what someone reads or points at in the bubble.
- **Don't** add decorative animation. Only the road moves by itself, and only while something is happening.
- **Don't** use gradients as decoration. The ones in the CSS only draw dashes and the bars of a coming text.
- **Don't** add images besides the logo artwork, or load a font or anything else from the internet.
