# Tumbled Bitmap Font 圆石点阵黑

This font is designed for PebbleOS, containing 8192 Chinese characters, as well as support for Japanese and Korean. Most of the variants are modified and adjusted from existing open-source fonts. However, the Chinese characters in TUMBLED_18 were designed from scratch due to the lack of alternative open-source fonts in similar sizes.

本字体是为 PebbleOS 设计的点阵字体，包含8192个简繁汉字，以及日语与韩语的支持。大部分大小的字体是使用现有的开放字体修改与加工调整而来。其中 TUMBLED_18 的汉字部分则因为没有现有的开放字体，所以是从头开始手工设计的。

## Download 下载

**[Download the latest release 下载最新版本](https://github.com/TsFreddie/TUMBLED/releases/latest)**

[Coverage Report 收字覆盖报告](https://github.com/TsFreddie/PebbleFontTool#document-coverage)

### Language pack assembler 语言包组装

[Open the TUMBLED language pack assembler 打开 TUMBLED 语言包组装工具](https://tsfreddie.github.io/TUMBLED/) to combine the latest TUMBLED fonts with the latest translation from [coredevices/pebbleos-translations](https://github.com/coredevices/pebbleos-translations): it drops the translation's own fonts, fills all 29 font slots from TUMBLED, and sets the language name to `<language name> (TUMBLED)` (for example `简体中文 (TUMBLED)`). Translation updates need no new TUMBLED release.

[打开 TUMBLED 语言包组装工具](https://tsfreddie.github.io/TUMBLED/)可以把最新的 TUMBLED 字体与 [coredevices/pebbleos-translations](https://github.com/coredevices/pebbleos-translations) 的最新翻译合并成语言包：去掉翻译包自带的字体，全部 29 个字体槽使用 TUMBLED 字体，并把语言名称改成 `<语言名> (TUMBLED)`（例如 `简体中文 (TUMBLED)`）。翻译更新不再需要发布新的 TUMBLED 版本。

### Packs 字体包

Packs are named `TUMBLED_<region>_<watch>[_LITE].pbl`. Each release ships the
full pack plus reduced ones. The full packs include every font; the reduced
packs leave out the fonts that notifications never use. Every pack exists once
per region.

字体包命名为 `TUMBLED_<区域>_<手表>[_LITE].pbl`。每次发布都会提供完整包和精简包。完整包包括所有字体，精简包不包括通知不使用的字体。每个区域的包都提供完整的一份。

| Pack                     | Watch         | Slots | Aliases                                        |
| ------------------------ | ------------- | ----- | ---------------------------------------------- |
| `TUMBLED_*_P2D.pbl`      | Pebble 2 Duo  | 30    | none (TUMBLED_14/18/24/28, regular and bold)   |
| `TUMBLED_*_P2D_LITE.pbl` | Pebble 2 Duo  | 30    | `14_BOLD`→`14`, `24`→`24_BOLD`, `28_BOLD`→`28` |
| `TUMBLED_*_PT2.pbl`      | Pebble Time 2 | 30    | none (adds TUMBLED_36, regular and bold)       |
| `TUMBLED_*_PT2_LITE.pbl` | Pebble Time 2 | 30    | `14_BOLD`→`14`, `36_BOLD`→`36`                 |

All packs are font-only: the firmware now keeps translations in separate files.
Pick the pack for your region: `TUMBLED_SC_*` (Simplified Chinese), `TUMBLED_TC_*`
(Traditional Chinese), `TUMBLED_HC_*` (Hong Kong), `TUMBLED_J_*` (Japanese) or
`TUMBLED_K_*` (Korean). Anything the TUMBLED fonts do not cover, such as Latin
text and emoji, falls back to the system fonts.

全部字体包只包含字体，固件现在使用独立的翻译文件。请按区域选择字体包：
`TUMBLED_SC_*`（简体中文）、`TUMBLED_TC_*`（繁体中文）、`TUMBLED_HC_*`（香港）、
`TUMBLED_J_*`（日语）、`TUMBLED_K_*`（韩语）。点阵字体没有覆盖到的字符
（如拉丁字母、emoji 等）会回退到系统字体。

## Regional variants 区域字形

The base font is the Simplified Chinese (SC) design. A glyph may carry regional
overrides named `<codepoint>-<region>.txt` next to the base glyph, for example
`20013-J.txt`. The supported region codes are `TC` (Traditional Chinese),
`HC` (Hong Kong), `J` (Japanese) and `K` (Korean). `regional_mapping.json`
records which codepoints are expected to carry regional variants.

`bun run build.js --region TC` builds the full `TUMBLED_*_TC.pbf` set (and
the corresponding `TUMBLED_TC_*` packs). `--region TC,HC,J,K` or
`--all-regions` builds several; without a flag, only regions that actually
contain variant glyphs are built. The base builds are always written without a
region suffix.

A mapping value ending in `-` is a weak regional difference: it is ignored for
fonts 24px and smaller (the font page marks it with a distinct weak-missing
style instead of the regular missing state), while 28px and 36px fonts still
use the regional glyph. In the editor, pressing `Z` toggles the current
codepoint's mapping between the normal and weak forms.

## Variants

TUMBLED_14

- Directly generated from [Fusion Pixel Font](https://github.com/TakWolf/fusion-pixel-font) for its readability, added missing glyphs to reach our target.

TUMBLED_18

- Designed from scratch, and used [Galmuri](https://github.com/quiple/galmuri) for hiraganas, katakanas and hanguls.

TUMBLED_24

- Used [Unifont](https://unifoundry.com/unifont/index.html) as a reference and adjusted strokes to be more aesthetically similar to Pebble's Gothic, with redesigned hiraganas, katakanas and bopomofos.

TUMBLED_28

- Generated from [Source Han Sans](https://github.com/adobe-fonts/source-han-sans), then run through the custom stem scripts in [PebbleFontTool](https://github.com/TsFreddie/PebbleFontTool) to adjust the stroke width to be more consistent.

TUMBLED_36

- Generated from [Source Han Sans](https://github.com/adobe-fonts/source-han-sans) for the Pebble Time 2 `GOTHIC_36_EXTENDED` slots, then run through the same custom stem scripts to adjust the stroke width to be more consistent.

## Bold Conversion

Bold font can be generated by copying the glyph 1px to the right

![Bold Conversion](./images/bold.png)

This conversion can cut the design work in half by not having to worry about making dedicated BOLD variants.

TUMBLED_36 is the exception: its bold grows 1px up as well as 1px to the right, because a right-only copy leaves the horizontal strokes as thin as the regular ones.

## Preview

| Font Variant | Regular                                        | Bold                                                     |
| ------------ | ---------------------------------------------- | -------------------------------------------------------- |
| TUMBLED_14   | ![TUMBLED_14 Preview](./images/TUMBLED_14.png) | ![TUMBLED_14_BOLD Preview](./images/TUMBLED_14_BOLD.png) |
| TUMBLED_18   | ![TUMBLED_18 Preview](./images/TUMBLED_18.png) | ![TUMBLED_18_BOLD Preview](./images/TUMBLED_18_BOLD.png) |
| TUMBLED_24   | ![TUMBLED_24 Preview](./images/TUMBLED_24.png) | ![TUMBLED_24_BOLD Preview](./images/TUMBLED_24_BOLD.png) |
| TUMBLED_28   | ![TUMBLED_28 Preview](./images/TUMBLED_28.png) | ![TUMBLED_28_BOLD Preview](./images/TUMBLED_28_BOLD.png) |
| TUMBLED_36   | ![TUMBLED_36 Preview](./images/TUMBLED_36.png) | ![TUMBLED_36_BOLD Preview](./images/TUMBLED_36_BOLD.png) |

Comparison between the current official language pack `en_CN` and `TUMBLED_24_BOLD` in `Default` text size:

| Pebble (en_CN)                               | TUMBLED_24_BOLD                                  |
| -------------------------------------------- | ------------------------------------------------ |
| ![Compare_en_CN](./images/Compare_en_CN.png) | ![Compare_TUMBLED](./images/Compare_TUMBLED.png) |

## Project layout

```
fonts/TUMBLED_<size>/
  font.json          # { "name": "...", "height": 14, "wildcardCodepoint": 9647 }
  glyphs/
    12288.txt        # one self-contained glyph per file
    20013-J.txt      # optional regional variant (Japanese in this example)
tool/                # font generation tool (PBF / PBL)
build.js             # the build pipeline
cands/               # local editor candidate glyphs (git-ignored)
script/              # local Rhai indicator scripts (git-ignored)
```

A glyph file starts with a header line `<advance> <top> <left>` followed by
the bitmap rows. `#` is an inked pixel and a space is empty:

```
12 4 0
     #
     #
###########
#    #    #
...
```

There is no separate shape file: each glyph is complete on its own, so one file
can be read, edited and diffed without following references.

## Build

The build needs [Bun](https://bun.sh/) and `msgfmt` from gettext.

```bash
bun run build.js
```

The build compiles every `fonts/TUMBLED_<size>` project into `build/*.pbf`
and packs every region in `build.js` (SC, TC, HC, J and K) into
`build/TUMBLED_<region>_<watch>.pbl`.

To regenerate the page character set after editing `tool/data/pages`:

```bash
cd tool && bun install   # once, for freetype2
cd ..
bun run pages            # writes build/pages.txt and gui/assets/pages.txt
```

To regenerate the regional mapping from SC/TC/HC/J/K font files:

```bash
bun run regional -- SC.ttf TC.ttf HC.ttf J.ttf K.ttf
```

Useful flags:

- `--region TC` / `--region TC,HC,J,K` builds specific regional glyph variants.
- `--all-regions` builds every configured regional set.
- `--skip-previews` is accepted for compatibility; previews are static in this repo.

## GUI Editor

A native bitmap-font editor lives in [gui/](./gui/). It is written in Rust
with egui on the wgpu renderer, browses the font projects under `fonts/`, shows
each PebbleFontTool page with its coverage (`exists / total`), switches between
the regional sets `SC`/`TC`/`HC`/`J`/`K`, and edits glyph bitmaps directly.
Thumbnails use integer pixel scaling with −/+ controls; the `refTop` guide is
stored in each `font.json`. Source Han Sans regional fonts are bundled under
`gui/assets/fonts/` for the fixed-screen phantom glyph in the editor (toggle
with `P`; its state is kept in `gui/.state.json`). Replacement pairs are drawn
in a modal with three-state pixel patterns, can copy a selected region of the
current glyph as a starting pattern, and can be applied to every glyph in a
project or to the current editor buffer with `T`; they are stored in the
ignored `gui/.state.json`, not in the font files. Glyph edits support
`Ctrl+Z` / `Ctrl+Shift+Z` undo and redo; bookmarks are also kept in
`gui/.state.json` and can be filtered with `只看书签`. The editor also has
reusable bitmap brushes: save a selected part of a glyph as a named stamp, then
turn on brush mode and left-click to paint it onto other glyphs. Brushes live in
`gui/.state.json`. The project and glyph editor headers expose `Git 历史…`,
which shows the working-tree status and
project/glyph commit history, previews current versus historical glyph bitmaps,
and can restore a version into the editor or (from the project dialog) back to
the working tree.

```bash
cd gui
cargo run --release
```

See [gui/README.md](./gui/README.md) for details.

## Licenses

This repository and packaged fonts are licensed under OFL 1.1. The build tool
in `tool/` is MIT.

## Acknowledgements

[Unifont](https://unifoundry.com/unifont/index.html) ([OFL 1.1](https://unifoundry.com/OFL-1.1.txt) Licensed) is used both as a design reference for TUMBLED_24 and TUMBLED_18, and as a glyph availability reference for other fonts.

[Ark Pixel Font](https://github.com/TakWolf/ark-pixel-font) ([OFL 1.1](https://github.com/TakWolf/ark-pixel-font/blob/master/LICENSE-OFL) Licensed) is used directly
for generating TUMBLED_14.

[Source Han Sans](https://github.com/adobe-fonts/source-han-sans) ([OFL 1.1](https://github.com/adobe-fonts/source-han-sans/blob/master/LICENSE.txt) licensed) is used directly for generating TUMBLED_28 and TUMBLED_36.

[Galmuri](https://github.com/quiple/galmuri) ([OFL 1.1](https://github.com/quiple/galmuri/blob/main/ofl.md) licensed) is used as the design for hangul glyphs for several fonts.
