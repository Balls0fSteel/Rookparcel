// The toolbar's icons: candidate C of docs/art/toolbar-candidates-2026-12-02 (solid glyphs, one
// colour each), redrawn as vectors. Each icon has a drawing on a 16 px grid (exported at 16 and
// 32 px) and one on a 24 px grid (20, 24 and 48 px), so the sizes the toolbars use most land
// on whole pixels. Cut-outs (a page's fold, the gap round a badge, a badge's plus) are masks,
// so they show the toolbar behind them in either theme.
//
// node build.cjs --sharp <absolute path to sharp>
'use strict';
const fs = require('node:fs'), path = require('node:path');
const arg = process.argv.indexOf('--sharp');
const sharp = require(arg < 0 ? 'sharp' : path.resolve(process.argv[arg + 1]));
const root = __dirname;

const SIZES = [16, 20, 24, 32, 48];
const PALETTES = {
  light: { blue: '#1f6fd1', teal: '#0d8775', red: '#d43a2f', green: '#2e9a49', amber: '#d29a0c', grey: '#6b7280', orange: '#e8700a' },
  dark: { blue: '#6ea9ff', teal: '#3cc8b2', red: '#ff7468', green: '#5fc977', amber: '#f4bf3c', grey: '#aeb6c2', orange: '#ff9b45' },
};

// shapes: `fill` paints, `cut` (inside a mask) clears
const path_ = (d, extra = '') => `<path d="${d}"${extra}/>`;
const rect = (x, y, w, h, rx = 0) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${rx}"/>`;
const circle = (cx, cy, r) => `<circle cx="${cx}" cy="${cy}" r="${r}"/>`;
const stroke = (d, w) => `<path d="${d}" fill="none" stroke="currentColor" stroke-width="${w}" stroke-linecap="round" stroke-linejoin="round"/>`;

// A layer: `shapes` in the icon's colour with `cuts` taken out of them.
function layer(id, grid, shapes, cuts = []) {
  if (!cuts.length) return `<g fill="currentColor">${shapes.join('')}</g>`;
  return `<mask id="${id}" maskUnits="userSpaceOnUse" x="0" y="0" width="${grid}" height="${grid}">`
    + `<rect width="${grid}" height="${grid}" fill="#fff"/><g fill="#000" color="#000">${cuts.join('')}</g></mask>`
    + `<g mask="url(#${id})" fill="currentColor">${shapes.join('')}</g>`;
}

// A gear: `n` teeth between radii `root` and `outer`, a hole of radius `hole`.
function gear(c, outer, rootR, hole, n, toothOuter, toothRoot) {
  const pt = (r, a) => `${(c + r * Math.cos(a)).toFixed(3)} ${(c + r * Math.sin(a)).toFixed(3)}`;
  let d = '';
  for (let i = 0; i < n; i++) {
    const a = (i / n) * 2 * Math.PI - Math.PI / 2;
    const next = ((i + 1) / n) * 2 * Math.PI - Math.PI / 2;
    d += (i ? 'L' : 'M') + pt(rootR, a - toothRoot) + 'L' + pt(outer, a - toothOuter) + 'L' + pt(outer, a + toothOuter)
      + 'L' + pt(rootR, a + toothRoot) + `A${rootR} ${rootR} 0 0 1 ` + pt(rootR, next - toothRoot);
  }
  return { body: d + 'Z', hole: circle(c, c, hole) };
}

// A page with its top-right corner folded: the fold is a hole, as in candidate C.
const page24 = { body: 'M6 2h8l6 6v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2Z', fold: 'M13.5 3.6V8.5h4.9Z' };
const page16 = { body: 'M3.5 1H9.5l4 4v8.5a1.5 1.5 0 0 1-1.5 1.5H3.5A1.5 1.5 0 0 1 2 13.5v-11A1.5 1.5 0 0 1 3.5 1Z', fold: 'M9 2.2V5.5h3.3Z' };
// The round badge in the bottom-right corner and the gap round it.
const badge24 = { c: 18, r: 5.5, gap: 7 };
const badge16 = { c: 12, r: 4, gap: 5.2 };
const plus24 = [rect(17, 14.5, 2, 7, 0.5), rect(14.5, 17, 7, 2, 0.5)];
// at 32 px a thin plus, as in C; at 16 px a 2 px one, since a 1.5 px plus blurs into a dot there
const plus16 = ['__PLUS16__'];
const PLUS16 = {
  16: rect(11, 9.5, 2, 5, 0.4) + rect(9.5, 11, 5, 2, 0.4),
  32: rect(11.25, 9.5, 1.5, 5, 0.3) + rect(9.5, 11.25, 5, 1.5, 0.3),
};
const sparkle = (c, s) => path_(`M${c} ${c - s}Q${c + s * 0.2} ${c - s * 0.2} ${c + s} ${c}Q${c + s * 0.2} ${c + s * 0.2} ${c} ${c + s}`
  + `Q${c - s * 0.2} ${c + s * 0.2} ${c - s} ${c}Q${c - s * 0.2} ${c - s * 0.2} ${c} ${c - s}Z`);

function badged(id, grid, base, baseCuts, b, badgeCuts) {
  return layer(id + 'a', grid, base, [...baseCuts, circle(b.c, b.c, b.gap)])
    + layer(id + 'b', grid, [circle(b.c, b.c, b.r)], badgeCuts);
}

// A chain of two links along the rising diagonal: stadiums of `len` × `w`, outlined `sw` wide,
// their centres `2 * offset` apart. The upper link lies over the lower one: a gap of `gap` is
// cut from the lower link along it, so the two read as links, not one pill with three holes.
// `b` is the badge, whose gap is cut from both.
function chain(id, grid, cx, cy, offset, len, w, sw, gap, b, badgeCuts) {
  const one = (x, y, width) => {
    const h = len / 2 - w / 2, r = w / 2;
    // the stadium drawn horizontally about (x, y), then turned -45°
    const d = `M${x - h} ${y - r}H${x + h}A${r} ${r} 0 0 1 ${x + h} ${y + r}H${x - h}A${r} ${r} 0 0 1 ${x - h} ${y - r}Z`;
    return `<path d="${d}" fill="none" stroke="currentColor" stroke-width="${width}" transform="rotate(-45 ${x} ${y})"/>`;
  };
  const k = offset / Math.SQRT2;
  const lower = [cx - k, cy + k], upper = [cx + k, cy - k];
  const badgeGap = circle(b.c, b.c, b.gap);
  return layer(id + 'l', grid, [one(...lower, sw)], [one(...upper, sw + 2 * gap), badgeGap])
    + layer(id + 'u', grid, [one(...upper, sw)], [badgeGap])
    + layer(id + 'b', grid, [circle(b.c, b.c, b.r)], badgeCuts);
}

const gear24 = gear(12, 11, 8.3, 3.7, 8, 0.2, 0.3);
const gear16 = gear(8, 7.5, 5.6, 2.5, 8, 0.2, 0.31);
const rss = (dot, c, r1, r2, sw) => [circle(dot[0], dot[1], dot[2]),
  stroke(`M${c[0]} ${c[1] - r1}A${r1} ${r1} 0 0 1 ${c[0] + r1} ${c[1]}`, sw),
  stroke(`M${c[0]} ${c[1] - r2}A${r2} ${r2} 0 0 1 ${c[0] + r2} ${c[1]}`, sw)];

const ICONS = [
  { id: 'add-torrent', label: 'Add Torrent', color: 'blue',
    g24: badged('t', 24, [path_(page24.body)], [path_(page24.fold)], badge24, plus24),
    g16: badged('t', 16, [path_(page16.body)], [path_(page16.fold)], badge16, plus16) },
  { id: 'add-url', label: 'Add Torrent from URL', color: 'blue',
    g24: chain('u', 24, 9.5, 9.5, 4, 12, 6, 2.4, 1, badge24, plus24),
    g16: chain('u', 16, 6.5, 6.5, 2.7, 8.2, 4.2, 1.6, 0.7, badge16, plus16) },
  { id: 'create-torrent', label: 'Create New Torrent', color: 'teal',
    g24: badged('c', 24, [path_(page24.body)], [path_(page24.fold)], badge24, [sparkle(18, 3.6)]),
    g16: badged('c', 16, [path_(page16.body)], [path_(page16.fold)], badge16, [sparkle(12, 2.7)]) },
  { id: 'remove', label: 'Remove', color: 'red',
    g24: layer('r', 24, [rect(3, 4.5, 18, 2.5, 1.25), stroke('M9 4.5V3.2a1.2 1.2 0 0 1 1.2-1.2h3.6A1.2 1.2 0 0 1 15 3.2V4.5', 2),
      path_('M4.8 8.5h14.4l-1.3 11.7a2 2 0 0 1-2 1.8H8.1a2 2 0 0 1-2-1.8Z')], [rect(9, 11, 2, 8, 1), rect(13, 11, 2, 8, 1)]),
    g16: layer('r', 16, [rect(2, 3, 12, 2, 1), stroke('M6 3V2.2a.7.7 0 0 1 .7-.7h2.6a.7.7 0 0 1 .7.7V3', 1.4),
      path_('M3 6h10l-.9 7.8a1.4 1.4 0 0 1-1.4 1.2H5.3a1.4 1.4 0 0 1-1.4-1.2Z')], [rect(6, 8, 1.4, 5, 0.7), rect(8.6, 8, 1.4, 5, 0.7)]) },
  { id: 'start', label: 'Start', color: 'green',
    g24: layer('s', 24, [path_('M7 4.3v15.4a1.5 1.5 0 0 0 2.3 1.3l12-7.7a1.5 1.5 0 0 0 0-2.5L9.3 3A1.5 1.5 0 0 0 7 4.3Z')]),
    g16: layer('s', 16, [path_('M4 2.4v11.2a1 1 0 0 0 1.5.85l8.7-5.6a1 1 0 0 0 0-1.7L5.5 1.55A1 1 0 0 0 4 2.4Z')]) },
  { id: 'pause', label: 'Pause', color: 'amber',
    g24: layer('p', 24, [rect(5, 3, 5, 18, 1.6), rect(14, 3, 5, 18, 1.6)]),
    g16: layer('p', 16, [rect(3, 2, 4, 12, 1.2), rect(9, 2, 4, 12, 1.2)]) },
  { id: 'stop', label: 'Stop', color: 'grey',
    g24: layer('x', 24, [rect(4, 4, 16, 16, 3.2)]),
    g16: layer('x', 16, [rect(2.5, 2.5, 11, 11, 2.2)]) },
  { id: 'queue-up', label: 'Move Up Queue', color: 'blue',
    g24: layer('qu', 24, [stroke('M12 10V3M7.5 7.2 12 2.7l4.5 4.5', 2.6), rect(3, 12.5, 18, 2.5, 1.25), rect(3, 16.5, 18, 2.5, 1.25), rect(3, 20.5, 18, 2.5, 1.25)]),
    g16: layer('qu', 16, [stroke('M8 6.2V1.8M5 4.6 8 1.6l3 3', 1.8), rect(2, 8, 12, 2, 1), rect(2, 11, 12, 2, 1), rect(2, 14, 12, 2, 1)]) },
  { id: 'queue-down', label: 'Move Down Queue', color: 'blue',
    g24: layer('qd', 24, [stroke('M12 2v7M7.5 5.3 12 9.8l4.5-4.5', 2.6), rect(3, 12.5, 18, 2.5, 1.25), rect(3, 16.5, 18, 2.5, 1.25), rect(3, 20.5, 18, 2.5, 1.25)]),
    g16: layer('qd', 16, [stroke('M8 1.4v4.4M5 3.4l3 3 3-3', 1.8), rect(2, 8, 12, 2, 1), rect(2, 11, 12, 2, 1), rect(2, 14, 12, 2, 1)]) },
  { id: 'rss', label: 'RSS Downloader', color: 'orange',
    g24: layer('f', 24, rss([6, 18, 2.5], [4, 20], 8.5, 14.5, 3.2)),
    g16: layer('f', 16, rss([4, 12, 1.8], [2.5, 13.5], 5.8, 10, 2.2)) },
  { id: 'preferences', label: 'Preferences', color: 'grey',
    g24: layer('g', 24, [path_(gear24.body)], [gear24.hole]),
    g16: layer('g', 16, [path_(gear16.body)], [gear16.hole]) },
];

function svg(icon, size, theme) {
  const grid = size === 16 || size === 32 ? 16 : 24;
  const body = (grid === 16 ? icon.g16 : icon.g24).replaceAll('__PLUS16__', PLUS16[size] || '');
  const color = PALETTES[theme][icon.color];
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${size}" height="${size}" viewBox="0 0 ${grid} ${grid}" role="img" aria-label="${icon.label}">`
    + `<title>${icon.label}</title><g color="${color}">${body}</g></svg>`;
}

const write = (p, b) => {
  const file = path.join(root, p);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, b);
};

async function main() {
  let n = 0;
  for (const icon of ICONS) for (const theme of ['light', 'dark']) for (const size of SIZES) {
    const suffix = theme === 'light' ? '' : '-dark';
    const source = svg(icon, size, theme);
    write(`svg${suffix}/${size}/${icon.id}.svg`, source + '\n');
    const png = await sharp(Buffer.from(source)).png().toBuffer();
    const { data, info } = await sharp(png).ensureAlpha().raw().toBuffer({ resolveWithObject: true });
    let ink = 0;
    for (let j = 3; j < data.length; j += 4) if (data[j] > 128) ink++;
    if (info.width !== size || info.height !== size || ink < 10 || data[3] !== 0) throw Error(JSON.stringify({ id: icon.id, size, theme, ink }));
    write(`png${suffix}/${size}/${icon.id}.png`, png);
    n++;
  }
  write('manifest.json', JSON.stringify({ source: 'docs/art/toolbar-candidates-2026-12-02 (candidate C)', sizes: SIZES,
    themes: ['light', 'dark'], palettes: PALETTES, toolbar: ICONS.map(i => i.id),
    icons: ICONS.map(({ id, label, color }) => ({ id, label, color })) }, null, 2) + '\n');
  await preview();
  console.log(JSON.stringify({ icons: ICONS.length, png: n }));
}

// preview.png: each theme's icons at every size on its toolbar colour, then doubled
// (nearest neighbour) so single pixels show.
async function preview() {
  const backgrounds = { light: '#f3f3f3', dark: '#202020' };
  const cell = 56, rows = [];
  for (const theme of ['light', 'dark']) for (const size of SIZES) rows.push({ theme, size });
  const width = ICONS.length * cell + 8, height = rows.length * cell;
  const layers = [];
  for (const [r, { theme, size }] of rows.entries()) {
    layers.push({ input: { create: { width, height: cell, channels: 4, background: backgrounds[theme] } }, left: 0, top: r * cell });
    for (const [i, icon] of ICONS.entries()) {
      const png = fs.readFileSync(path.join(root, `png${theme === 'light' ? '' : '-dark'}/${size}/${icon.id}.png`));
      layers.push({ input: png, left: 4 + i * cell + Math.floor((cell - size) / 2), top: r * cell + Math.floor((cell - size) / 2) });
    }
  }
  const sheet = await sharp({ create: { width, height, channels: 4, background: '#ffffff' } }).composite(layers).png().toBuffer();
  write('preview-1x.png', sheet);
  write('preview-2x.png', await sharp(sheet).resize(width * 2, height * 2, { kernel: 'nearest' }).png().toBuffer());
}

main().catch(e => { console.error(e); process.exitCode = 1; });
