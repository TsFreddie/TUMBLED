import { $ } from "bun";
import fs from "fs";
import path from "path";

// Written into every pack's translation header. Keep it under 10 bytes: the
// firmware parses Project-Id-Version into a 10-byte buffer and rejects the
// whole catalog metadata when the value is longer.
const VERSION = "2.00a2";

// Font sizes in the TUMBLED family. Each one lives in fonts/TUMBLED_<size>.
const SIZES = [14, 18, 24, 28, 36];

// The 36 bold is the auto bold grown on both axes (right and up), which
// thickens horizontal strokes too and keeps the weight even unlike the
// one-axis version. The other sizes come out even from the extraction alone.
const BOLD_FLAGS = { 36: ["--bold-height", "1"] };

// Regional glyph sets. SC is the base drawn in fonts/TUMBLED_<size>/glyphs;
// the others are overlays in the same directory named <codepoint>-<region>.txt
// (for example 20013-J.txt). Every region gets its own font build and its own
// font-only pack. Translations are separate files now, so each pack carries
// only a placeholder catalog named after its region: TUMBLED_SC, TUMBLED_TC,
// TUMBLED_HC, TUMBLED_J and TUMBLED_K.
const REGIONS = ["SC", "TC", "HC", "J", "K"];

// Font slots of each watch, in resource order. The built-in display fonts
// (BITHAM_*, ROBOTO_*, DROID_SERIF_28_BOLD, LECO_*) get the closest existing CJK
// font so Chinese renders there at the right size; the pack dedupes the
// bytes, so pointing a slot at a font the pack already carries adds nothing
// to the file. The base/extension pair is only aligned when the two PBF
// heights match, so the closest size is picked per slot:
//   BITHAM_18_LIGHT_SUBSET (18) -> 18
//   BITHAM_30_BLACK        (30) -> 28_BOLD
//   BITHAM_34_*            (34) -> 36 / 28, MEDIUM_NUMBERS 28_BOLD
//   BITHAM_42_*            (42) -> 36 / 28, BOLD 36_BOLD / 28_BOLD
//   ROBOTO_CONDENSED_21    (21) -> 18_BOLD
//   ROBOTO_BOLD_SUBSET_49  (49) -> 36_BOLD / 28_BOLD
//   DROID_SERIF_28_BOLD    (28) -> 28_BOLD
//   LECO_20_BOLD_NUMBERS   (20) -> 18_BOLD
//   LECO_26_BOLD_NUMBERS_AM_PM (26) -> 24_BOLD
//   LECO_32_BOLD_NUMBERS   (32) -> 28_BOLD
//   LECO_36_BOLD_NUMBERS   (36) -> 36_BOLD
//   LECO_38_BOLD_NUMBERS   (38) -> 36_BOLD
//   LECO_42_NUMBERS        (42) -> 36
//   LECO_28_LIGHT_NUMBERS  (28) -> 28
//   LECO_60_NUMBERS_AM_PM  (60) -> 36
//   LECO_60_BOLD_NUMBERS_AM_PM (60) -> 36_BOLD
// (36/36_BOLD exist on PT2 only; P2D tops out at 28. P2D uses 28/28_BOLD for
// every LECO slot above 28.)
//
// The pack's resources are addressed by position: the firmware's `lang` file is
// STRINGS followed by twenty-nine font slots, in the order of
// `pebble/apps/normal/resources/base/resource_map.json` (which gained
// GOTHIC_36_EXTENDED/GOTHIC_36_BOLD_EXTENDED in PebbleOS e61256bb6, 36 px
// non-Latin text for the notification card's Larger size, and nine
// LECO_*_EXTENDED slots in PebbleOS 498650bfbafe). Both lists below must
// therefore stay twenty-nine entries long.
const P2D_SLOTS = [
  "TUMBLED_14",            // GOTHIC_14_EXTENDED
  "TUMBLED_14_BOLD",       // GOTHIC_14_BOLD_EXTENDED
  "TUMBLED_18",            // GOTHIC_18_EXTENDED
  "TUMBLED_18_BOLD",       // GOTHIC_18_BOLD_EXTENDED
  "TUMBLED_24",            // GOTHIC_24_EXTENDED
  "TUMBLED_24_BOLD",       // GOTHIC_24_BOLD_EXTENDED
  "TUMBLED_28",            // GOTHIC_28_EXTENDED
  "TUMBLED_28_BOLD",       // GOTHIC_28_BOLD_EXTENDED
  "TUMBLED_28",            // GOTHIC_36_EXTENDED (no 36 px font here: use the largest)
  "TUMBLED_28_BOLD",       // GOTHIC_36_BOLD_EXTENDED
  "TUMBLED_18",            // BITHAM_18_LIGHT_SUBSET (18)
  "TUMBLED_28_BOLD",       // BITHAM_30_BLACK (30)
  "TUMBLED_28",            // BITHAM_34_LIGHT_SUBSET (34)
  "TUMBLED_28_BOLD",       // BITHAM_34_MEDIUM_NUMBERS (34)
  "TUMBLED_28_BOLD",       // BITHAM_42_BOLD (42)
  "TUMBLED_28",            // BITHAM_42_LIGHT (42)
  "TUMBLED_28_BOLD",       // BITHAM_42_MEDIUM_NUMBERS (42)
  "TUMBLED_18_BOLD",       // ROBOTO_CONDENSED_21 (21)
  "TUMBLED_28_BOLD",       // ROBOTO_BOLD_SUBSET_49 (49)
  "TUMBLED_28_BOLD",       // DROID_SERIF_28_BOLD (28)
  "TUMBLED_18_BOLD",       // LECO_20_BOLD_NUMBERS (20)
  "TUMBLED_24_BOLD",       // LECO_26_BOLD_NUMBERS_AM_PM (26)
  "TUMBLED_28_BOLD",       // LECO_32_BOLD_NUMBERS (32)
  "TUMBLED_28_BOLD",       // LECO_36_BOLD_NUMBERS (36)
  "TUMBLED_28_BOLD",       // LECO_38_BOLD_NUMBERS (38)
  "TUMBLED_28",            // LECO_42_NUMBERS (42)
  "TUMBLED_28",            // LECO_28_LIGHT_NUMBERS (28)
  "TUMBLED_28",            // LECO_60_NUMBERS_AM_PM (60)
  "TUMBLED_28_BOLD",       // LECO_60_BOLD_NUMBERS_AM_PM (60)
];

const PT2_SLOTS = [
  "TUMBLED_14",            // GOTHIC_14_EXTENDED
  "TUMBLED_14_BOLD",       // GOTHIC_14_BOLD_EXTENDED
  "TUMBLED_18",            // GOTHIC_18_EXTENDED
  "TUMBLED_18_BOLD",       // GOTHIC_18_BOLD_EXTENDED
  "TUMBLED_24",            // GOTHIC_24_EXTENDED
  "TUMBLED_24_BOLD",       // GOTHIC_24_BOLD_EXTENDED
  "TUMBLED_28",            // GOTHIC_28_EXTENDED
  "TUMBLED_28_BOLD",       // GOTHIC_28_BOLD_EXTENDED
  "TUMBLED_36",            // GOTHIC_36_EXTENDED
  "TUMBLED_36_BOLD",       // GOTHIC_36_BOLD_EXTENDED
  "TUMBLED_18",            // BITHAM_18_LIGHT_SUBSET (18)
  "TUMBLED_28_BOLD",       // BITHAM_30_BLACK (30)
  "TUMBLED_36",            // BITHAM_34_LIGHT_SUBSET (34)
  "TUMBLED_28_BOLD",       // BITHAM_34_MEDIUM_NUMBERS (34)
  "TUMBLED_36_BOLD",       // BITHAM_42_BOLD (42)
  "TUMBLED_36",            // BITHAM_42_LIGHT (42)
  "TUMBLED_36_BOLD",       // BITHAM_42_MEDIUM_NUMBERS (42)
  "TUMBLED_18_BOLD",       // ROBOTO_CONDENSED_21 (21)
  "TUMBLED_36_BOLD",       // ROBOTO_BOLD_SUBSET_49 (49)
  "TUMBLED_28_BOLD",       // DROID_SERIF_28_BOLD (28)
  "TUMBLED_18_BOLD",       // LECO_20_BOLD_NUMBERS (20)
  "TUMBLED_24_BOLD",       // LECO_26_BOLD_NUMBERS_AM_PM (26)
  "TUMBLED_28_BOLD",       // LECO_32_BOLD_NUMBERS (32)
  "TUMBLED_36_BOLD",       // LECO_36_BOLD_NUMBERS (36)
  "TUMBLED_36_BOLD",       // LECO_38_BOLD_NUMBERS (38)
  "TUMBLED_36",            // LECO_42_NUMBERS (42)
  "TUMBLED_28",            // LECO_28_LIGHT_NUMBERS (28)
  "TUMBLED_36",            // LECO_60_NUMBERS_AM_PM (60)
  "TUMBLED_36_BOLD",       // LECO_60_BOLD_NUMBERS_AM_PM (60)
];

// A silent off-by-one here shifts every font after it: the firmware maps the
// pack's resources to its slots by position.
const LANG_FONT_SLOTS = 29;
for (const [name, slots] of [["P2D", P2D_SLOTS], ["PT2", PT2_SLOTS]]) {
  if (slots.length !== LANG_FONT_SLOTS) {
    throw new Error(
      `${name} slot list has ${slots.length} fonts, expected ${LANG_FONT_SLOTS} ` +
        `(the firmware's lang resource list)`,
    );
  }
}
// Reduced packs point the bold-only slots at the font notifications actually
// reach, so every built-in text size stays a distinct design.
const ALIASES = {
  P2D_LITE: {
    TUMBLED_14_BOLD: "TUMBLED_14",
    TUMBLED_24: "TUMBLED_24_BOLD",
    TUMBLED_28_BOLD: "TUMBLED_28",
  },
  PT2_LITE: {
    TUMBLED_14_BOLD: "TUMBLED_14",
    TUMBLED_36_BOLD: "TUMBLED_36",
  },
};

// One pack per watch and reduction level, TUMBLED_<region>_<pack>.pbl.
const PACKS = [
  { name: "P2D", slots: P2D_SLOTS, aliases: null },
  { name: "P2D_LITE", slots: P2D_SLOTS, aliases: "P2D_LITE" },
  { name: "PT2", slots: PT2_SLOTS, aliases: null },
  { name: "PT2_LITE", slots: PT2_SLOTS, aliases: "PT2_LITE" },
];

const args = process.argv.slice(2);
// Preview images are checked in already; --skip-previews is a no-op kept so
// existing build invocations (including the CI job) keep working.
const hasArg = (name) => args.includes(name);
const getArg = (name) => {
  const prefix = `--${name}=`;
  const inline = args.find((arg) => arg.startsWith(prefix));
  if (inline) return inline.slice(prefix.length);
  const index = args.indexOf(`--${name}`);
  return index >= 0 ? args[index + 1] : undefined;
};

// Without --region, build only the regional sets that actually have variant
// glyphs. `--region TC` (comma separated) forces one or more sets;
// `--all-regions` builds every configured set.
const regionArg = getArg("region");
const forcedRegions = regionArg
  ? regionArg.split(",").map((region) => region.trim()).filter(Boolean)
  : null;

const hasRegionGlyphs = (region) => {
  for (const size of SIZES) {
    const root = `fonts/TUMBLED_${size}`;
    const dir = fs.existsSync(`${root}/glyphs`) ? `${root}/glyphs` : root;
    if (!fs.existsSync(dir)) continue;
    if (fs.readdirSync(dir).some((file) => file.endsWith(`-${region}.txt`))) {
      return true;
    }
  }
  return false;
};

const regionalCodes = REGIONS.filter((region) => region !== "SC");
let selectedRegions;
if (forcedRegions) {
  for (const region of forcedRegions) {
    if (!REGIONS.includes(region)) {
      throw new Error(`Unknown region ${region}; expected one of ${REGIONS.join(", ")}`);
    }
  }
  selectedRegions = [...new Set(forcedRegions)];
} else if (hasArg("--all-regions")) {
  selectedRegions = [...REGIONS];
} else {
  selectedRegions = ["SC", ...regionalCodes.filter(hasRegionGlyphs)];
}
const activeRegions = [...new Set(selectedRegions)];

fs.mkdirSync("build/", { recursive: true });

// Every pack is font-only now: the firmware keeps translations in separate
// files. Slot 0 still needs a gettext catalog, so write a placeholder one at
// runtime, named after the region: TUMBLED_SC, TUMBLED_TC, ...
function placeholderTranslation(region) {
  return `msgid ""
msgstr ""
"Project-Id-Version: ${VERSION}\\n"
"Language: ${region}\\n"
"Name: TUMBLED_${region}\\n"
"Content-Type: text/plain; charset=utf-8\\n"
"Content-Transfer-Encoding: 8bit\\n"
`;
}

const regionSuffix = (region) => (region === "SC" ? "" : `_${region}`);

// The fonts are language independent, so build each regional set once.
const buildFonts = async (region) => {
  const extra = region === "SC" ? [] : ["--region", region];
  const suffixPart = regionSuffix(region);
  for (const size of SIZES) {
    await $`bun run ./tool/bin/pbf.ts build ./fonts/TUMBLED_${size} -o build/TUMBLED_${size}${suffixPart}.pbf ${extra}`;
    await $`bun run ./tool/bin/pbf.ts buildbold ./fonts/TUMBLED_${size} -o build/TUMBLED_${size}_BOLD${suffixPart}.pbf ${BOLD_FLAGS[size] ?? []} ${extra}`;
  }
};

const buildPacks = async (region) => {
  const po = `build/TUMBLED_${region}.po`;
  fs.writeFileSync(po, placeholderTranslation(region));
  const suffixPart = regionSuffix(region);

  for (const pack of PACKS) {
    const dir = `build/pbl_${region}_${pack.name}`;
    const aliases = pack.aliases ? ALIASES[pack.aliases] : {};

    fs.rmSync(dir, { recursive: true, force: true });
    fs.mkdirSync(dir, { recursive: true });

    await $`msgfmt ${po} -o ${dir}/000`;

    pack.slots.forEach((slot, index) => {
      const file = path.join(dir, (index + 1).toString().padStart(3, "0"));
      const font = slot && (aliases[slot] ?? slot);
      if (!font) {
        fs.writeFileSync(file, "");
        return;
      }
      fs.copyFileSync(`build/${font}${suffixPart}.pbf`, file);
    });

    await $`bun run ./tool/bin/pbl.ts pack ${dir} -o build/TUMBLED_${region}_${pack.name}.pbl`;
  }
};

for (const region of activeRegions) {
  await buildFonts(region);
}

for (const region of activeRegions) {
  await buildPacks(region);
}