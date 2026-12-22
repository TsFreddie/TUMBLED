# Tumbled tool

Font-generation tooling for the TUMBLED bitmap fonts. This is the part of
[PebbleFontTool](https://github.com/TsFreddie/PebbleFontTool) needed to turn a
glyph project into Pebble font files and language packs; the editor and the
font-extraction scripts are intentionally not included.

## Glyph projects

```
fonts/TUMBLED_<size>/
  font.json        { "name": "...", "height": 14, "wildcardCodepoint": 9647 }
  glyphs/
    12288.txt      <advance> <top> <left> followed by the bitmap rows
    20013-J.txt    optional regional variant
```

Bitmap rows use `#` for ink and spaces for empty pixels. A glyph file is
self-contained; there is no separate shape file or shape reference.

## Pages / coverage set

The character coverage set is generated from `data/pages` with the same
combine logic as PebbleFontTool. Install the tool dependency once, then run
from the repository root:

```bash
cd tool && bun install && cd ..
bun run pages
```

This writes `build/pages.txt` and syncs `gui/assets/pages.txt` plus
`gui/assets/pages/` when the GUI project is present. The `data/pages`,
`data/FREQUENCY` and Unifont source are kept under `tool/data/` so page changes
can be rebuilt without external checkouts.

## Regional mapping

The regional mapping is generated from font files in the order SC, TC, HC, J,
K. It uses a fallback chain: TC is compared with SC; HC is compared with TC and
then SC; J with HC, TC and SC; K with J, HC, TC and SC. A region equal to an
earlier region maps to that region's resolved target, while equality with SC
means no mapping. Shapes are rasterized without hinting at every TUMBLED pixel
height (14, 18, 24, 28 and 36); a difference at any height produces a mapping.
This avoids missing glyphs such as `芋` (U+828B), whose SC/TC outlines differ
but happen to rasterize identically at 16x16.

Run from the repository root (it reads `./build/pages.txt` and writes the
root `./regional_mapping.json`):

```bash
bun run ./tool/scripts/regional_mapping.ts SC.ttf TC.ttf HC.ttf J.ttf K.ttf
```

For a face inside a TTC, append `#index` to the path (for example
`NotoSansCJK-VF.ttc#2`). The result is written to `./regional_mapping.json`.

## Weak regional glyph cleanup

A mapping value ending in `-` is a weak regional difference: it is ignored for
fonts 24px and smaller, so any `<codepoint>-<suffix>.txt` file that only serves
such a weak mapping at those sizes is unused. Remove them with:

```bash
bun run ./tool/scripts/cleanup_unused_glyphs.ts
```

Pass `--dry-run` to list files without deleting them.

## PBF commands

```bash
bun run ./bin/pbf.ts build    fonts/TUMBLED_14 -o build/TUMBLED_14.pbf
bun run ./bin/pbf.ts buildbold fonts/TUMBLED_14 -o build/TUMBLED_14_BOLD.pbf

# a regional glyph set; <codepoint>-J.txt overrides the base glyph
bun run ./bin/pbf.ts build fonts/TUMBLED_14 -o build/TUMBLED_14_J.pbf --region J
```

`buildbold` copies each glyph one pixel to the right; pass `--bold-height 1`
to grow it one pixel up as well (used by TUMBLED_36). `--bold-width N` targets
an absolute stem width.

`dump` and `readchar` inspect PBF files:

```bash
bun run ./bin/pbf.ts dump build/TUMBLED_14.pbf
bun run ./bin/pbf.ts readchar build/TUMBLED_14.pbf 20013
```

## PBL commands

```bash
# pack a directory of numbered resources
bun run ./bin/pbl.ts pack   build/pbl_SC_P2D -o build/TUMBLED_SC_P2D.pbl
bun run ./bin/pbl.ts unpack build/TUMBLED_SC_P2D.pbl -o /tmp/pack

# language-pack manifests against a PebbleOS resource map
bun run ./bin/pbl.ts langmap --resource-map /path/to/resource_map.json -o build/lang_map.json
bun run ./bin/pbl.ts packlang build/lang_map.json -o build/TUMBLED.pbl
```

The tools only use Bun/Node built-ins; there are no dependencies to install.
