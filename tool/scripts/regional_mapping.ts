// Generate regional_mapping.json from SC/TC/HC/J/K font files, in that order.
//
// The mapping is a fallback chain, not a per-region comparison against SC:
// Shapes are rasterized at every TUMBLED target height, and regions count as
// different when any of those sizes differs. 16x16 alone is not enough: a
// glyph can rasterize identically at 16 but differ at 14, 24, 28 or 36.
//   TC same as SC                  -> no mapping (TC uses SC)
//   HC same as TC                  -> HC maps to TC
//   HC same as SC                  -> no mapping
//   J  compared with HC, then TC, then SC, ...
// The resulting target is always a region that has its own glyph file (or SC).
//
// Usage:
//   bun run ./tool/scripts/regional_mapping.ts SC.ttf TC.ttf HC.ttf J.ttf K.ttf
// For a face inside a TTC, append #index to the path: NotoSansCJK.ttc#2

import fs from "node:fs";
import freetype from "freetype2";

const REGIONS = ["SC", "TC", "HC", "J", "K"] as const;
// The actual pixel heights of the TUMBLED font projects. A regional mapping is
// needed if the source glyphs differ at any one of them.
const SAMPLE_SIZES = [14, 18, 24, 28, 36] as const;

interface FontSpec {
  file: string;
  index: number;
}

const parseSpec = (value: string): FontSpec => {
  const hash = value.lastIndexOf("#");
  if (hash < 0) return { file: value, index: 0 };
  const maybeIndex = value.slice(hash + 1);
  if (!/^[0-9]+$/.test(maybeIndex)) return { file: value, index: 0 };
  return { file: value.slice(0, hash), index: Number(maybeIndex) };
};

/**
 * Minimal glyph rasterizer for the regional mapping. It renders the same
 * MONO bitmap shape at each TUMBLED target height.
 */
class FontSampler {
  private readonly font: freetype.FontFace;

  constructor(spec: FontSpec) {
    this.font = freetype.NewFace(spec.file, spec.index);
  }

  shape(codepoint: number, size: number): string | null {
    const index = this.font.getCharIndex(codepoint);
    if (!index) return null;

    this.font.setTransform(undefined, undefined);
    this.font.setPixelSizes(size, size);
    const glyph = this.font.loadGlyph(index, {
      // Compare the actual outlines, not FreeType's hinting: two identical
      // outlines can still rasterize differently under hinting, which would
      // create false regional mappings.
      noHinting: true,
      forceAutohint: false,
      loadTarget: freetype.RenderMode.MONO,
      monochrome: true,
      render: true,
    });
    const bitmap = glyph.bitmap;
    if (!bitmap) return null;

    const getBit = (x: number, y: number) => {
      const byteIndex = Math.floor(x / 8) + y * bitmap.pitch;
      const bitIndex = 7 - (x % 8);
      return (bitmap.buffer[byteIndex]! & (1 << bitIndex)) !== 0;
    };

    let left = bitmap.width;
    let top = bitmap.height;
    let right = -1;
    let bottom = -1;
    for (let y = 0; y < bitmap.height; y++) {
      for (let x = 0; x < bitmap.width; x++) {
        if (getBit(x, y)) {
          if (x < left) left = x;
          if (x > right) right = x;
          if (y < top) top = y;
          if (y > bottom) bottom = y;
        }
      }
    }

    if (right === -1) {
      left = 0;
      top = 0;
      right = 0;
      bottom = 0;
    }

    const lines: string[] = [];
    for (let y = top; y <= bottom; y++) {
      let line = "";
      for (let x = left; x <= right; x++) {
        line += getBit(x, y) ? "#" : " ";
      }
      lines.push(line.trimEnd());
    }
    return lines.join("\n");
  }

  signature(codepoint: number): string | null {
    const parts: string[] = [];
    for (const size of SAMPLE_SIZES) {
      const shape = this.shape(codepoint, size);
      if (shape === null) return null;
      parts.push(shape);
    }
    return parts.join("\u001f");
  }
}

const args = process.argv.slice(2).filter((arg) => !arg.startsWith("--"));
if (args.length < REGIONS.length) {
  console.error(
    "Usage: bun run ./tool/scripts/regional_mapping.ts SC.ttf TC.ttf HC.ttf J.ttf K.ttf",
  );
  process.exit(1);
}

const pageFile = "./build/pages.txt";
if (!fs.existsSync(pageFile)) {
  console.error(pageFile + " not found; run bun run pages first");
  process.exit(1);
}

const characters = Array.from(
  new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(
    fs.readFileSync(pageFile, "utf8"),
  ),
).map((part) => part.segment);

const samplers = args
  .slice(0, REGIONS.length)
  .map((arg) => new FontSampler(parseSpec(arg)));

// shapes[region][codepoint] = normalized bitmap shapes at every target height
const shapes: Record<string, Map<number, string | null>> = {};
for (let i = 0; i < REGIONS.length; i++) {
  const region = REGIONS[i]!;
  const sampler = samplers[i]!;
  const map = new Map<number, string | null>();
  for (const character of characters) {
    const codepoint = character.codePointAt(0);
    if (!codepoint) continue;
    map.set(codepoint, sampler.signature(codepoint));
  }
  shapes[region] = map;
}

// Preserve weak '-' markers edited by hand in the GUI. A regeneration only
// changes the computed targets; it should not discard the review decisions.
const existing: { variants?: Record<string, Record<string, string>> } | null = (() => {
  try {
    return JSON.parse(fs.readFileSync("./regional_mapping.json", "utf8"));
  } catch {
    return null;
  }
})();
const weakTargets = new Map<string, string>();
for (const [codepoint, regions] of Object.entries(existing?.variants ?? {})) {
  for (const [region, target] of Object.entries(regions)) {
    if (target.endsWith("-")) {
      weakTargets.set(`${codepoint}:${region}`, target.slice(0, -1));
    }
  }
}

const result: { base: string; variants: Record<string, Record<string, string>> } = {
  base: "SC",
  variants: {},
};

const effectiveTarget = (
  region: string,
  targets: Record<string, string>,
): string => {
  let current = region;
  while (
    targets[current] !== undefined &&
    targets[current] !== current &&
    REGIONS.includes(targets[current] as (typeof REGIONS)[number])
  ) {
    current = targets[current]!;
  }
  return current;
};

for (const character of characters) {
  const codepoint = character.codePointAt(0);
  if (!codepoint) continue;
  const sc = shapes.SC!.get(codepoint);
  if (sc === null || sc === undefined) continue;

  const targets: Record<string, string> = {};
  for (let i = 1; i < REGIONS.length; i++) {
    const region = REGIONS[i]!;
    const shape = shapes[region]!.get(codepoint);
    if (shape === null || shape === undefined || shape === sc) {
      continue;
    }

    let target: string | undefined;
    // Compare against earlier regions nearest-first: HC -> TC, J -> HC, TC,
    // K -> J, HC, TC. A match inherits that region's resolved target.
    for (let j = i - 1; j >= 1; j--) {
      const candidateRegion = REGIONS[j]!;
      if (shapes[candidateRegion]!.get(codepoint) === shape) {
        target = effectiveTarget(candidateRegion, targets);
        break;
      }
    }

    targets[region] = target ?? region;
  }

  if (Object.keys(targets).length > 0) {
    const resolved: Record<string, string> = { ...targets };
    for (const region of Object.keys(resolved)) {
      if (weakTargets.has(`${codepoint}:${region}`)) {
        resolved[region] = `${resolved[region]!}-`;
      }
    }
    result.variants[codepoint] = resolved;
  }
}

// Keep manually reviewed weak entries even if the new comparison does not
// produce a mapping for that codepoint any more.
for (const [key, target] of weakTargets) {
  const [codepoint, region] = key.split(":") as [string, string];
  const variants = (result.variants[codepoint] ??= {});
  if (variants[region] === undefined) {
    variants[region] = `${target}-`;
  }
}

const output = JSON.stringify(result, null, 2) + "\n";
fs.writeFileSync("./regional_mapping.json", output);

const stats: Record<string, number> = {};
for (const regions of Object.values(result.variants)) {
  for (const region of Object.keys(regions)) {
    stats[region] = (stats[region] ?? 0) + 1;
  }
}
console.log(
  "Wrote " + Object.keys(result.variants).length + " mapped codepoints to regional_mapping.json",
);
console.log(stats);
