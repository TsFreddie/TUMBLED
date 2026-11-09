import { readPbf } from "../lib/pbf_reader";
import { PBFBuilder, type Glyph } from "../lib/pbf_builder";
import { parseArgs } from "util";
import fs from "fs";
import path from "path";

/**
 * Build Pebble bitmap fonts from a glyph project.
 *
 * A font project is a directory with:
 *
 *   font.json        { "name": "...", "height": 14, "wildcardCodepoint": 9647 }
 *   glyphs/*.txt     one self-contained glyph per file
 *
 * A glyph file starts with `<advance> <top> <left>` and then the bitmap rows
 * (`#` is ink, a space is empty). There is no shape indirection: the file is
 * exactly the glyph the font builder stores in the PBF.
 *
 * Regional variants live next to the base glyph as `<codepoint>-<region>.txt`
 * (for example `20013-J.txt`). `build --region J` uses those files in place
 * of the base glyphs, falling back to `<codepoint>.txt` where a variant is
 * missing. Without `--region`, variant files are ignored.
 */

const { positionals, values } = parseArgs({
  args: process.argv,
  strict: false,
  allowPositionals: true,
  options: {
    out: {
      type: "string",
      short: "o",
    },
    "bold-width": {
      type: "string",
    },
    "bold-height": {
      type: "string",
    },
    region: {
      type: "string",
    },
  },
});

const operation = positionals[2];

interface GlyphRecord extends Glyph {
  codepoint: number;
}

/** Parse one self-contained glyph txt file. */
const readGlyphFile = (filePath: string): Omit<GlyphRecord, "codepoint"> => {
  const lines = fs.readFileSync(filePath, "utf8").split(/\r?\n/);
  const header = lines[0];
  if (!header) {
    throw new Error(`Empty glyph file: ${filePath}`);
  }

  const [advance, top, left] = header.trim().split(/\s+/).map(Number);
  if (advance === undefined || top === undefined || left === undefined) {
    throw new Error(`Invalid glyph header in ${filePath}: ${header}`);
  }

  const rows = lines.slice(1);
  while (rows.length > 0 && rows[rows.length - 1] === "") {
    rows.pop();
  }

  // The bitmap width is the longest row. Rows are right-trimmed on disk, so
  // trailing empty columns are not part of the glyph.
  const width = Math.max(0, ...rows.map((row) => row.length));
  const height = rows.length;
  const data: number[] = new Array(width * height).fill(0);
  for (let y = 0; y < height; y++) {
    const row = rows[y]!;
    for (let x = 0; x < width; x++) {
      if (row[x] === "#") {
        data[y * width + x] = 1;
      }
    }
  }

  return { advance, top, left, width, height, data };
};

/**
 * Read every glyph of a project. Base glyphs are `<codepoint>.txt`; when a
 * region is requested, `<codepoint>-<region>.txt` overrides the base.
 */
const loadGlyphs = (dirname: string, region: string | undefined): GlyphRecord[] => {
  // Standard projects keep glyphs under glyphs/. A directory produced by
  // `dump` puts font.json and the glyph txt files side by side, so accept both.
  const nested = path.join(dirname, "glyphs");
  const glyphDir = fs.existsSync(nested) && fs.statSync(nested).isDirectory() ? nested : dirname;
  const files = fs.readdirSync(glyphDir).filter((file) => file.endsWith(".txt"));

  const baseFiles = new Map<number, string>();
  const regionFiles = new Map<number, string>();

  for (const file of files) {
    const name = path.basename(file, ".txt");
    const [cpText, suffix, ...rest] = name.split("-");
    const codepoint = Number(cpText);
    if (!Number.isInteger(codepoint)) {
      console.warn(`Invalid codepoint in file name: ${file}`);
      continue;
    }
    if (suffix !== undefined && rest.length === 0) {
      if (region !== undefined && suffix === region) {
        regionFiles.set(codepoint, file);
      }
      continue;
    }
    if (suffix !== undefined) {
      console.warn(`Invalid glyph file name: ${file}`);
      continue;
    }
    baseFiles.set(codepoint, file);
  }

  const codepoints = [...new Set([...baseFiles.keys(), ...regionFiles.keys()])].sort(
    (a, b) => a - b,
  );

  const glyphs: GlyphRecord[] = [];
  for (const codepoint of codepoints) {
    const file = regionFiles.get(codepoint) ?? baseFiles.get(codepoint);
    if (!file) continue;
    const glyph = readGlyphFile(path.join(glyphDir, file));
    glyphs.push({ codepoint, ...glyph });
  }
  return glyphs;
};

/** Median width of vertical stems, used to hit a requested bold weight. */
const medianStemWidth = (glyphs: GlyphRecord[]): number => {
  const widths: number[] = [];
  for (const glyph of glyphs) {
    const { data, width, height } = glyph;
    for (let y = 0; y < height; y++) {
      let x = 0;
      while (x < width) {
        if (!data[y * width + x]) {
          x += 1;
          continue;
        }
        let x2 = x;
        while (x2 < width && data[y * width + x2]) x2 += 1;
        const run = x2 - x;
        const centerX = x + (run >> 1);
        let y2 = y;
        while (y2 < height && data[y2 * width + centerX]) y2 += 1;
        let y1 = y;
        while (y1 >= 0 && data[y1 * width + centerX]) y1 -= 1;
        if (run <= 6 && y2 - y1 - 1 >= 4) {
          widths.push(run);
        }
        x = x2;
      }
    }
  }
  if (widths.length === 0) return 2;
  widths.sort((a, b) => a - b);
  return widths[widths.length >> 1]!;
};

/** Grow a glyph by `growth` pixels to the right and `growthUp` upwards. */
const boldGlyph = (
  glyph: GlyphRecord,
  growth: number,
  growthUp: number,
): Glyph => {
  if (glyph.width === 0 || glyph.height === 0) {
    return {
      advance: glyph.advance + growth,
      top: 0,
      left: 0,
      width: 0,
      height: 0,
      data: [],
    };
  }

  // The old shape-based builder placed shapes in a buffer whose top-left was
  // the glyph cell; copies above row 0 were clipped. The cropped glyph only
  // retains its ink box, so the usable upward growth is limited by `top`.
  const up = Math.min(growthUp, Math.max(0, glyph.top));
  const width = glyph.width + growth;
  const height = glyph.height + up;
  const data: number[] = new Array(width * height).fill(0);

  for (let sy = 0; sy < glyph.height; sy++) {
    for (let sx = 0; sx < glyph.width; sx++) {
      if (!glyph.data[sy * glyph.width + sx]) continue;
      for (let step = 0; step <= growth; step++) {
        for (let shift = 0; shift <= up; shift++) {
          const x = sx + step;
          const y = sy + up - shift;
          if (x >= 0 && x < width && y >= 0 && y < height) {
            data[y * width + x] = 1;
          }
        }
      }
    }
  }

  return {
    advance: glyph.advance + growth,
    top: glyph.top - up,
    left: glyph.left,
    width,
    height,
    data,
  };
};

if (operation === "readchar") {
  const file = positionals[3];
  if (!file) {
    console.error("No file specified");
    process.exit(1);
  }

  const char = parseInt(positionals[4]!);
  if (isNaN(char)) {
    console.error("Invalid codepoint");
    process.exit(1);
  }

  const font = readPbf(fs.readFileSync(file));
  const glyph = font.read(char);
  console.log(`Width: ${glyph.width}`);
  console.log(`Height: ${glyph.height}`);
  console.log(`Advance: ${glyph.advance}`);
  console.log(`Top: ${glyph.top}`);
  console.log(`Left: ${glyph.left}`);
  console.log(glyph.data);
  process.exit(0);
}

if (operation === "dump") {
  const file = positionals[3];
  if (!file) {
    console.error("No file specified");
    process.exit(1);
  }

  const font = readPbf(fs.readFileSync(file));

  const dirname = file + "_dump";
  fs.mkdirSync(dirname, { recursive: true });

  fs.writeFileSync(
    path.join(dirname, "font.json"),
    JSON.stringify({
      height: font.maxHeight,
      wildcardCodepoint: font.wildcardCodepoint,
    }),
  );

  for (const key of Object.keys(font.offsetTables)) {
    const codepoint = parseInt(key);
    if (isNaN(codepoint)) {
      console.warn(`Invalid key ${key}`);
      continue;
    }
    const glyph = font.read(codepoint);
    const name = String.fromCodePoint(codepoint);
    if (!name) {
      console.warn(`Invalid codepoint ${codepoint}`);
    }

    const lines = [`${glyph.advance} ${glyph.top} ${glyph.left}`];
    lines.push(...glyph.data.split("\n").map((line) => line.trimEnd()));
    fs.writeFileSync(path.join(dirname, `${codepoint}.txt`), lines.join("\n"));
  }

  process.exit(0);
}

if (operation === "build" || operation === "buildbold") {
  const dirname = positionals[3];
  if (!dirname) {
    console.error("No directory specified");
    process.exit(1);
  }

  const font = JSON.parse(
    fs.readFileSync(path.join(dirname, "font.json"), "utf8"),
  );

  if (!font.height || !font.wildcardCodepoint) {
    console.error("Invalid font.json");
    process.exit(1);
  }

  const builder = new PBFBuilder(font.height, font.wildcardCodepoint);

  const region =
    typeof values.region === "string" && values.region !== ""
      ? values.region
      : undefined;
  const glyphs = loadGlyphs(dirname, region);

  const bold = operation === "buildbold";
  const boldTarget = values["bold-width"] ? Number(values["bold-width"]) : null;
  const growth = bold
    ? Math.max(1, boldTarget ? boldTarget - medianStemWidth(glyphs) : 1)
    : 0;
  const growthUp =
    bold && values["bold-height"] ? Number(values["bold-height"]) : 0;

  for (const glyph of glyphs) {
    if (bold) {
      builder.addGlyph(glyph.codepoint, boldGlyph(glyph, growth, growthUp));
    } else {
      builder.addGlyph(glyph.codepoint, {
        advance: glyph.advance,
        top: glyph.top,
        left: glyph.left,
        width: glyph.width,
        height: glyph.height,
        data: glyph.data,
      });
    }
  }

  const outfileName =
    typeof values.out === "string"
      ? values.out
      : dirname + (bold ? "_bold.pbf" : ".pbf");

  const build = builder.build();
  if (build.ignoredGlyphs.length > 0) {
    console.warn(
      `Ignored ${build.ignoredGlyphs.length} glyphs: ` +
        build.ignoredGlyphs
          .map((g) => `${String.fromCodePoint(g.codepoint)}(${g.codepoint})`)
          .join(", "),
    );
  }

  console.log(
    `Writing ${build.buffer.length} bytes to ${outfileName}. Compressed: ${build.compressed}`,
  );
  fs.writeFileSync(outfileName, build.buffer);
  process.exit(0);
}

console.error("Unknown operation: " + operation);
process.exit(1);
