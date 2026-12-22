// Makes the icon files from icon.svg and the small drawings below: npm run icons
import { Resvg } from '@resvg/resvg-js';
import fs from 'node:fs';

// Shrunk to these sizes, icon.svg turns to mush, so each has its own drawing: one letter is one pixel.
// K is the dark outline, Y taxi yellow, W white.
const COLOURS = { K: '#1f1b12', Y: '#ffc21a', W: '#fff' };
const SMALL = {
  16: `
.....KKKKKK.....
.....KWWWWK.....
....KYYYYYYK....
...KYKKKKKKYK...
...KYKKKKKKYK...
.KKYKKKKKKKKYKK.
.KYYYYYYYYYYYYK.
KYKKYYYYYYYYKKYK
KKWWKYKKKKYKWWKK
KKWWKYKWWKYKWWKK
KYKKYYKKKKYYKKYK
KYYYYYYKKYYYYYYK
.KYYYYYYYYYYYYK.
..KYYYKKKKKKKK..
..KYYK..........
..KKK...........`,
  20: `
......KKKKKKKK......
......KWWWWWWK......
.....KKWWWWWWKK.....
....KYYYYYYYYYYK....
....KYKKKKKKKKYK....
.KKKYKKKKKKKKKKYKKK.
KYYKYKKKKKKKKKKYKYYK
KKKYKKKKKKKKKKKKYKKK
..KKKKKKKKKKKKKKKK..
.KYYYYYYYYYYYYYYYYK.
KYYKKYYYYYYYYYYKKYYK
KYKWWKYKKKKKKYKWWKYK
KYKWWKYKWWWWKYKWWKYK
KYYKKYYKKKKKKYYKKYYK
KYYYYYYYKKKKYYYYYYYK
.KYYYYYYYYYYYYYYYYK.
..KKYYYKKKKKKKKKKK..
...KYYK.............
...KYK..............
...KK...............`,
  24: `
........KKKKKKKK........
........KWWWWWWK........
........KWWWWWWK........
.......KKKKKKKKKK.......
......KYYYYYYYYYYK......
.....KYKKKKKKKKKKYK.....
KKKKKYKKKKKKKKKKKKYKKKKK
KYYKKYKKKKKKKKKKKKYKKYYK
KYYKYKKKKKKKKKKKKKKYKYYK
KKKKKKKKKKKKKKKKKKKKKKKK
.KYYYYYYYYYYYYYYYYYYYYK.
KYYYYYYYYYYYYYYYYYYYYYYK
KYYKKKYYYYYYYYYYYYKKKYYK
KYKWWWKYKKKKKKKKYKWWWKYK
KYKWWWKYKWWWWWWKYKWWWKYK
KYKWWWKYKKKKKKKKYKWWWKYK
KYYKKKYYKKKKKKKKYYKKKYYK
KYYYYYYYYKKKKKKYYYYYYYYK
KYYYYYYYYYYYYYYYYYYYYYYK
.KYYYYYYYYYYYYYYYYYYYYK.
..KKKYYYYKKKKKKKKKKKKK..
....KYYYK...............
....KYYK................
....KKK.................`,
};
// What Windows asks for at 100% to 350%: 16 (title bar, tray), 24 (taskbar), 32 and 48 (Start, desktop, Explorer).
const SIZES = [16, 20, 24, 28, 30, 32, 36, 40, 42, 48, 54, 56, 60, 64, 72, 80, 84, 96, 128, 256];

const file = (name) => new URL(name, import.meta.url);
const large = fs.readFileSync(file('icon.svg'), 'utf8');

function pixels(size) {
  const rows = SMALL[size].trim().split('\n');
  if (rows.length !== size || rows.some((row) => row.length !== size)) throw new Error(`The ${size} px drawing isn't ${size} by ${size}`);
  const runs = rows.flatMap((row, y) => [...row.matchAll(/([KYW])\1*/g)]
    .map(({ 0: run, 1: colour, index }) => `<path fill="${COLOURS[colour]}" d="M${index} ${y}h${run.length}v1h-${run.length}Z"/>`));
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size} ${size}" shape-rendering="crispEdges">${runs.join('')}</svg>\n`;
}

const png = (size) => new Resvg(size in SMALL ? pixels(size) : large, { fitTo: { mode: 'width', value: size } }).render().asPng();

const images = SIZES.map(png);
const head = Buffer.alloc(6 + 16 * SIZES.length);
head.writeUInt16LE(1, 2);
head.writeUInt16LE(SIZES.length, 4);
let start = head.length;
SIZES.forEach((size, i) => {
  const at = 6 + 16 * i;
  head[at] = head[at + 1] = size & 255; // 256 is written as 0
  head.writeUInt16LE(1, at + 4);
  head.writeUInt16LE(32, at + 6);
  head.writeUInt32LE(images[i].length, at + 8);
  head.writeUInt32LE(start, at + 12);
  start += images[i].length;
});
fs.writeFileSync(file('icon.ico'), Buffer.concat([head, ...images]));
fs.writeFileSync(file('icon.png'), png(512));
fs.writeFileSync(file('icon-small.svg'), pixels(20)); // the bubble shows it at 20 px
