const SVG = 'http://www.w3.org/2000/svg';
/** Between the road and what it leaves or reaches. */
const GAP = 16;
/** The size of its bends. */
const BEND = 34;
/** What it needs beside a text to turn round there. */
const ROOM = 58;

const part = (name: string, properties: Record<string, string>) => {
  const element = document.createElementNS(SVG, name);
  for (const [key, value] of Object.entries(properties)) element.setAttribute(key, value);
  return element;
};

type Point = readonly [x: number, y: number];
/** Straight from point to point, with a bend at each corner. */
function road(points: Point[]) {
  let d = `M${points[0]}`;
  for (let i = 1; i < points.length; i++) {
    const [at, from, to] = [points[i], points[i - 1], points[i + 1]];
    if (!to) return `${d}L${at}`;
    const near = ([x, y]: Point): Point => {
      const far = Math.hypot(x - at[0], y - at[1]) || 1;
      const bend = Math.min(BEND, far / 2) / far;
      return [at[0] + (x - at[0]) * bend, at[1] + (y - at[1]) * bend];
    };
    d += `L${near(from)}Q${at} ${near(to)}`;
  }
  return d;
}

let count = 0;

/** The road from the end of a message to its translation. It changes its color where the letters do: on the
 * border between their side and yours. The styles decide where that is, so this only looks. */
export function way(scene: HTMLElement) {
  const id = `border-${++count}`;
  const border = part('linearGradient', { id, gradientUnits: 'userSpaceOnUse' });
  border.append(part('stop', { class: 'on-blue' }), part('stop', { class: 'on-paper', offset: '1' }));
  const dashes = part('path', { class: 'dashes', stroke: `url(#${id})` });
  const tip = part('path', { class: 'tip', stroke: `url(#${id})` });
  const svg = part('svg', { class: 'way', 'aria-hidden': 'true' });
  svg.append(border, dashes, tip);
  scene.append(svg);

  const big = scene.querySelector<HTMLElement>('.big')!;
  const words = [...big.querySelectorAll('.line')].at(-1)!;
  const bubble = scene.querySelector<HTMLElement>('.read')!;

  function draw() {
    if (!scene.isConnected) return seen.disconnect();
    const page = scene.getBoundingClientRect();
    const inside = ({ left, right, top, bottom }: DOMRect) =>
      ({ left: left - page.left, right: right - page.left, top: top - page.top, bottom: bottom - page.top });
    const range = document.createRange();
    range.selectNodeContents(words);
    // Where the last word ends, without the empty room that the font has around its letters.
    const line = words.getBoundingClientRect();
    const last = [...range.getClientRects()].at(-1) ?? line;
    const [left, top] = [Math.max(last.left, line.left), Math.max(last.top, line.top)];
    const end = inside(new DOMRect(left, top, Math.min(last.right, line.right) - left, Math.min(last.bottom, line.bottom) - top));
    const side = inside(big.querySelector('.side')!.getBoundingClientRect());
    const to = inside(bubble.getBoundingClientRect());
    const look = getComputedStyle(scene);
    const right = page.width - parseFloat(look.paddingInlineEnd);
    const middle = (to.top + to.bottom) / 2;

    let points: Point[];
    if (getComputedStyle(big).writingMode === 'vertical-rl') {
      // It ends at the bottom. From there it goes round under the letters and up beside them, or straight down.
      const x = (end.left + end.right) / 2;
      const under = end.bottom + GAP + BEND;
      const beside = end.left - BEND;
      points = beside > to.right + BEND
        ? [[x, end.bottom + GAP], [x, under], [beside, under], [beside, middle], [to.right + GAP, middle]]
        : [[x, end.bottom + GAP], [x, to.top - GAP]];
    } else {
      const y = end.top + (end.bottom - end.top) * .38; // above the border
      const start = end.right + GAP;
      const turn = Math.min(right - 2, Math.max(end.right, to.right) + 2 * ROOM);
      const above = Math.min(start + BEND, to.right - BEND);
      if (turn >= Math.max(end.right, to.right) + ROOM) points = [[start, y], [turn, y], [turn, middle], [to.right + GAP, middle]];
      else if (above >= start + BEND / 2) points = [[start, y], [above, y], [above, to.top - GAP]];
      else points = [[to.right - 2 * BEND, end.bottom + GAP / 2], [to.right - 2 * BEND, to.top - GAP]];
    }
    dashes.setAttribute('d', road(points));
    const [[from], [x, y]] = points.slice(-2);
    tip.setAttribute('d', from === x ? `M${x - 9} ${y - 10}L${x} ${y}L${x + 9} ${y - 10}` : `M${x + 10} ${y - 9}L${x} ${y}L${x + 10} ${y + 9}`);

    // Where blue ends: under it, or to its left or right
    const [a, b]: Point[] = side.bottom < page.height
      ? [[0, side.bottom], [0, side.bottom + .5]]
      : side.left > 0 ? [[side.left, 0], [side.left - .5, 0]] : [[side.right, 0], [side.right + .5, 0]];
    for (const [name, value] of Object.entries({ x1: a[0], y1: a[1], x2: b[0], y2: b[1] })) border.setAttribute(name, String(value));
  }

  const seen = new ResizeObserver(draw);
  for (const element of [scene, big, bubble]) seen.observe(element);
  void document.fonts.ready.then(draw);
}
