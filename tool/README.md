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

This writes `build/pages.txt` and also updates `gui/assets/pages.txt` when the
GUI project is present. The `data/pages`, `data/FREQUENCY` and Unifont source
are kept under `tool/data/` so page changes can be rebuilt without external
checkouts.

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
bun run ./bin/pbl.ts pack   build/pbl_en_CN_P2D -o build/TUMBLED_en_CN_P2D.pbl
bun run ./bin/pbl.ts unpack build/TUMBLED_en_CN_P2D.pbl -o /tmp/pack

# language-pack manifests against a PebbleOS resource map
bun run ./bin/pbl.ts langmap --resource-map /path/to/resource_map.json -o build/lang_map.json
bun run ./bin/pbl.ts packlang build/lang_map.json -o build/TUMBLED.pbl
```

The tools only use Bun/Node built-ins; there are no dependencies to install.
