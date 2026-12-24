# Tumbled Font Editor

A native bitmap-font editor for the TUMBLED fonts, written in Rust with
[egui](https://github.com/emilk/egui) and the wgpu renderer. It reads the font
projects in `../fonts/TUMBLED_*` directly and edits the self-contained glyph
txt files.

Glyph thumbnails are drawn with integer pixel scales and rectangles snapped to
the monitor's physical pixel grid (`pixels_per_point`, including 170% display
scaling), so they stay pixel-perfect. Use the **− / +** buttons in the page
header to change the thumbnail scale.

## Run

```bash
cd gui
cargo run --release
```

For development, `cargo run` is enough. The app finds the repository root by
looking for the `fonts/` directory from the current directory upward; set
`TUMBLED_ROOT=/path/to/tumbled` if needed.

Optional debugging arguments:

```bash
cargo run -- --project TUMBLED_14          # open a project directly
cargo run -- --project TUMBLED_14 --glyph 20013
cargo run -- --project TUMBLED_24 --script baogai --page 3
```

## Features

- **Home**: choose one of the font projects discovered under `fonts/`.
- **Project page**: lists every page from PebbleFontTool's `data/pages`, filtered
  to the codepoint set produced by `combine.ts` (`assets/pages.txt`), and shows
  its font coverage as `(exists / total)`. A synthetic `总页` at the top shows
  every character across all pages, deduplicated and sorted by codepoint.
  Click a character to open the bitmap editor; characters outside the combine
  set are omitted entirely. The last opened glyph is highlighted with a blue
  border/dot when returning from the editor; the page keeps its existing scroll
  position.
- **Go to character**: use the `跳转` field in the project header (or the
  editor header) to jump to a character by typing the character itself,
  `U+XXXX`, `0xXXXX`, or a decimal codepoint. `Ctrl+G` focuses the field;
  Enter or `Go` opens that glyph. If the character belongs to another page,
  the page list switches to that page so `← 返回页面` returns there.
- **Bookmarks**: use the editor's `☆ 加入书签` button to bookmark the current
  glyph. Bookmarked cells show a gold star; the page header's `只看书签`
  checkbox filters the current page to bookmarks (use `总页` to see all
  bookmarks in the project). Bookmarks live in the ignored
  `gui/.state.json`, keyed by font project.
- **Regions**: switch between `SC`, `TC`, `HC`, `J` and `K` in the project
  header or with the `1`–`5` keys on the project page or while editing. `SC`
  is the base glyph set.
  For mapped regional codepoints, a missing regional file falls back to the SC
  bitmap but is marked orange and counted as missing; unmapped codepoints
  simply use SC and are not counted as missing. A weak mapping ignored at
  24px and below is marked with a distinct pale blue-grey `~` weak-missing
  style instead. Regions sharing a mapping target share one editor and one
  file (for example `TC`/`HC` mapping to `TC`).
  Regional glyphs save as `fonts/<project>/glyphs/<codepoint>-<suffix>.txt`.
  Switching regions keeps the same canvas zoom and pan; those are shared by
  all regions of the current glyph. While editing a regional glyph, press `Z`
  to toggle its mapping between a normal target and the weak `target-` form
  (for example `J` ↔ `J-`; shared targets such as `TC`/`HC` toggle together).
  A weak mapping is ignored for fonts 24px and smaller, but remains active for
  28px and 36px.
- **Glyph editor**: draw/erase pixels with the mouse, adjust `advance`, `top`
  and `left`, and save the glyph back to
  `fonts/<project>/glyphs/<codepoint>.txt` or the selected regional variant.
  Canvas zoom: wheel steps 2 px, Ctrl/Cmd steps 1 px, Shift steps 12 px;
  middle-button drag pans. Zoom and pan are remembered per font while the app
  is running; leaving and reopening the editor restores them (they are not
  persisted to disk). `Ctrl+C` copies the whole current glyph and `Ctrl+V`
  replaces the whole current glyph, so a glyph can be pasted across regions.
  `Ctrl+Z` undoes and `Ctrl+Shift+Z` redoes glyph edits (pixel strokes,
  metrics, paste, candidate replacement, and `T` replacement); history is kept
  per regional variant while the editor is open.
- **Brushes**: when editing a glyph, use the `笔刷` section and click `管理…` to
  save a rectangular part of the current glyph as a named brush. In the brush
  manager, drag a selection on the reference bitmap and click
  `用选区更新当前笔刷` / `从选区新建`. The brush preview itself is editable:
  left-click draws a pixel and right-click erases it. Enable
  `笔刷模式 [B]` and left-click on the canvas to stamp the saved pattern; only
  inked brush pixels are painted, so blank cells remain transparent. Brushes are
  stored per project in the ignored `gui/.state.json`.
- **Candidate glyphs**: if `cands/<project>/<source>/<suffix>/<codepoint>.txt`
  exists, the right sidebar shows the current glyph and the candidate side by
  side. Press `C` to replace the current editing buffer with the selected
  candidate; the candidate itself is never modified. `cands/` is separate
  from `fonts/` and is git-ignored, so candidates never affect the build or
  font coverage.
- **Indicator scripts**: `.rhai` files under `script/` are loaded with the
  embedded [Rhai](https://rhai.rs/) engine. Select one in the project header
  to mark matching cells on the font page. The local `script/erdao.rhai`
  filter (183 codepoints in the current page set) lists characters containing
  the 耳刀旁 radical `阝`/`⻖`/`⻏`. The script entry point is
  `fn indicate(unicode, mapping, text) -> bool`; `unicode` is the codepoint,
  `mapping` is a Rhai map of region to target suffix for that character, and
  `text` is the self-contained text format of the glyph for the currently
  selected region (the base glyph in SC, else its regional variant with base
  fallback). A true result draws a
  purple marker/border. Use the `只看标记` checkbox to show only matching
  characters. `script/` is git-ignored; only indicate scripts are supported for
  now.
- **Replacement pairs**: the project header has a replacement-pair picker,
  `编辑替换对…` and `对全部替换…`. Open the editor to draw a match pattern and
  its replacement on two grids with three cell states: `?` undefined (ignore /
  keep), `#` present (must match / paint), and `-` absent (must be empty /
  erase). A match can start anywhere over the glyph bitmap, like the old
  `transform_unifont.ts` research script. `对全部替换…` scans every glyph in
  the project (optionally including regional variants) and shows the number of
  affected glyphs before writing anything. In the glyph editor, press `T` to
  apply the currently selected pair to the editing buffer; it becomes dirty and
  is saved with the normal save/close rules. The editor's `编辑…` button opens
  the same dialog with the current glyph shown above the patterns; drag a
  rectangle on that reference and use `匹配 ← 选区` / `替换 ← 选区` to copy
  the selected pixels into the pattern. This reads the current editing buffer,
  including unsaved changes. Pairs are saved in `gui/.state.json` (ignored by
  git), keyed by font project.
- **Git history**: the project header's `Git 历史…` button opens the repository
  history filtered to that font project; the editor header's button opens the
  history of the current glyph file. The modal shows the current branch/HEAD,
  working-tree changes for the scope, the commit list, and the files changed by
  the selected commit. For glyph files it previews the current working-tree
  bitmap and the selected commit's bitmap side by side, with a pixel-difference
  count. `恢复到编辑器` loads a historical version into the editing buffer
  (recorded in undo history, not saved until `Ctrl+S`/closing the editor); the
  project dialog can also restore any selected file directly to the working
  tree after a confirmation. This uses the system `git` executable, so no
  extra Rust dependency is required.
- **Source Han Sans phantom**: `assets/fonts/` bundles the SC/TC/HC/J/K
  variable Source Han Sans faces. Press `P` (or use the checkbox) to toggle a
  phantom glyph drawn at a fixed top-left screen position and fixed screen size
  with the selected region's font; pan/zoom the bitmap canvas underneath to
  compare. The
  toggle state is remembered in `gui/.state.json` (not in `font.json`);
  the same ignored file also stores replacement pairs.
- **Ref top**: stored as `refTop` in `fonts/<project>/font.json` and saved
  immediately when changed. The green guide line in the editor is drawn at
  that row; the red line is the font baseline.

## Pages data

The page files under `assets/pages` are copied from
`PebbleFontTool/data/pages`. `assets/pages.txt` is the final codepoint set
produced by `tool/scripts/combine.ts`; it defines the characters that the font
is intended to cover and therefore the only characters that can be opened in
the editor. After changing pages, run `bun run pages` from the repository root
to rebuild `build/pages.txt` and sync `gui/assets/pages/` + `gui/assets/pages.txt`,
then rebuild the editor with `cargo run --release`.

Regional mappings are read from the repository root `regional_mapping.json` at
startup. Generate it with `tool/scripts/regional_mapping.ts`; see
[tool/README.md](../tool/README.md#regional-mapping).
