import { h } from './dom';

type Mark = 'b' | 'u' | 's' | 'i' | 'code';
export type Run = { text: string; marks?: Mark[]; link?: string };
export type Line = { kind: 'text' | 'h1' | 'h2' | 'h3' | 'quote' | 'small' | 'code' | 'name'; runs: Run[] };
/** Text with the look that its author gave it. */
export type Marked = Line[];

const words = (line: Line) => line.runs.map((run) => run.text).join('');
export const plain = (text: Marked) => text.map(words).join('\n');

/** A sign like "• " or "2. ", with the spaces before it. */
const POINT = /^\s*(?:[-*•◦‣▪▫■□●○·–]|\d{1,3}[.)])\s+/;

/** An element for each line. Only elements that may be in a button too. */
function lines(text: Marked, inside: (line: Line) => (Node | string)[]) {
  return text.map((line) => {
    const point = line.kind === 'code' ? null : POINT.exec(words(line));
    const element = h('span', {
      class: line.kind === 'text' ? 'line' : `line ${line.kind}`,
      dir: line.kind === 'code' ? 'ltr' : 'auto', // a line can be in Arabic, and the next one not
    }, ...(words(line) ? inside(line) : [h('br')]));
    // The app's rules for its pages don't allow a style attribute.
    if (point) element.style.setProperty('--point', `${point[0].length * 0.4}em`);
    return element;
  });
}

/** With all of its marks. Links only show where they go: the message may be from a stranger. */
export const formatted = (text: Marked) => lines(text, (line) => line.runs.map((run) => {
  const inner = (run.marks ?? []).reduceRight<Node | string>((inside, mark) => h(mark, {}, inside), run.text);
  return run.link ? h('span', { class: 'link', title: run.link }, inner) : inner;
}));

/** Gray lines that are as long. */
export const outlined = (text: Marked) => lines(text, (line) => [h('span', { class: 'bar' }, words(line))]);
