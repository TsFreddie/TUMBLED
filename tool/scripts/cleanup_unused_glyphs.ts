// Clean up regional glyph files that are only referenced by weak mappings.
//
// A mapping value ending in '-' (for example "TC-") is a weak regional
// difference: suffix_for() ignores it for fonts 24px and smaller, so the
// <codepoint>-<suffix>.txt file for those sizes is never used. Remove those
// files so the low-resolution projects only contain real requirements.
//
// Usage: bun run ./tool/scripts/cleanup_unused_glyphs.ts [--dry-run]

import fs from "node:fs";
import path from "node:path";

const ROOT = path.resolve(import.meta.dir, "../..");
const WEAK_MAX_HEIGHT = 24;
const LOW_HEIGHTS = [14, 18, 24];

interface RegionalMappingFile {
  base?: string;
  variants: Record<string, Record<string, string>>;
}

const suffixFor = (
  regions: Record<string, string>,
  region: string,
  height: number,
  base: string,
): string | null => {
  const raw = regions[region];
  if (raw === undefined) return null;
  const target = raw.endsWith("-") ? raw.slice(0, -1) : raw;
  if (target === base) return null;
  if (raw.endsWith("-") && height <= WEAK_MAX_HEIGHT) return null;
  return target;
};

/** Return relative paths of all glyph files only used by weak mapping at <=24. */
export const findUnusedWeakGlyphs = (root = ROOT): string[] => {
  const mapping = JSON.parse(
    fs.readFileSync(path.join(root, "regional_mapping.json"), "utf8"),
  ) as RegionalMappingFile;
  const base = mapping.base ?? "SC";
  const unused = new Set<string>();

  for (const [codepoint, regions] of Object.entries(mapping.variants)) {
    for (const raw of Object.values(regions)) {
      if (!raw.endsWith("-")) continue;
      const suffix = raw.slice(0, -1);
      for (const height of LOW_HEIGHTS) {
        // Another (non-weak) region may still select the same suffix at this
        // height; in that case the file is not unused.
        const used = Object.keys(regions).some(
          (region) => suffixFor(regions, region, height, base) === suffix,
        );
        if (used) continue;
        const relative = `fonts/TUMBLED_${height}/glyphs/${codepoint}-${suffix}.txt`;
        if (fs.existsSync(path.join(root, relative))) unused.add(relative);
      }
    }
  }

  return [...unused].sort();
};

if (import.meta.main) {
  const dryRun = process.argv.includes("--dry-run");
  const files = findUnusedWeakGlyphs();
  for (const file of files) {
    console.log(`${dryRun ? "would remove" : "remove"} ${file}`);
    if (!dryRun) fs.unlinkSync(path.join(ROOT, file));
  }
  console.log(
    `${files.length} unused weak glyph file${files.length === 1 ? "" : "s"}` +
      (dryRun ? " found." : " removed."),
  );
}
