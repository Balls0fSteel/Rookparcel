// Builds the peer-country flag strips (D82) from lipis/flag-icons' 4:3 SVGs (MIT, see
// LICENSE-flag-icons.txt): one horizontal strip per size, the flags in the order of
// `crates/frontend/src/geoip.rs`'s COUNTRIES (a country's index is its place in the strip).
//
//   npm pack flag-icons@7.5.0 --ignore-scripts && tar -xzf flag-icons-7.5.0.tgz
//   node build.cjs --svg <package/flags/4x3> --sharp <path to sharp>
//
// Each flag is drawn 4x larger and scaled down (cleaner small sizes), then gets a one-pixel
// outline at 28 % black so white flags stay visible on a white list. Writes flags-<w>x<h>.png
// and codes.txt (the order, for checking) beside this file.
const fs = require("fs");
const path = require("path");

const arg = (name) => {
  const i = process.argv.indexOf(name);
  if (i < 0 || !process.argv[i + 1]) throw new Error(`usage: node build.cjs --svg DIR --sharp PATH (missing ${name})`);
  return process.argv[i + 1];
};
const sharp = require(path.resolve(arg("--sharp")));
const svgDir = arg("--svg");

const SIZES = [
  [16, 12],
  [24, 18],
  [32, 24],
];

const geoip = fs.readFileSync(path.join(__dirname, "../../crates/frontend/src/geoip.rs"), "utf8");
const table = geoip.slice(geoip.indexOf("pub const COUNTRIES"));
const codes = [...table.matchAll(/^\s+\("([A-Z]{2})", "/gm)].map((m) => m[1]);
if (codes.length < 200) throw new Error(`only ${codes.length} codes found in geoip.rs`);

async function flag(code, w, h) {
  const svg = fs.readFileSync(path.join(svgDir, `${code.toLowerCase()}.svg`));
  const { data } = await sharp(svg, { density: 300 })
    .resize(w * 4, h * 4, { fit: "fill" })
    .resize(w, h, { fit: "fill", kernel: "lanczos3" })
    .ensureAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  // the outline: blend the edge pixels toward black
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (x !== 0 && y !== 0 && x !== w - 1 && y !== h - 1) continue;
      const i = (y * w + x) * 4;
      for (let c = 0; c < 3; c++) data[i + c] = Math.round(data[i + c] * 0.72);
      data[i + 3] = 255;
    }
  }
  return data;
}

(async () => {
  for (const [w, h] of SIZES) {
    const strip = Buffer.alloc(w * codes.length * h * 4);
    for (let n = 0; n < codes.length; n++) {
      const px = await flag(codes[n], w, h);
      for (let y = 0; y < h; y++) {
        px.copy(strip, (y * w * codes.length + n * w) * 4, y * w * 4, (y + 1) * w * 4);
      }
    }
    const out = path.join(__dirname, `flags-${w}x${h}.png`);
    await sharp(strip, { raw: { width: w * codes.length, height: h, channels: 4 } })
      // a palette of 256 colours: about 40 % of the RGBA size, and indistinguishable at these sizes
      .png({ palette: true, colours: 256, dither: 0.5, effort: 10, compressionLevel: 9 })
      .toFile(out);
    console.log(`${out}: ${codes.length} flags, ${fs.statSync(out).size} bytes`);
  }
  fs.writeFileSync(path.join(__dirname, "codes.txt"), codes.join("\n") + "\n");
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
