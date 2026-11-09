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
```

## Features

- **Home**: choose one of the font projects discovered under `fonts/`.
- **Project page**: lists every page from PebbleFontTool's `data/pages`, filtered
  to the codepoint set produced by `combine.ts` (`assets/pages.txt`), and shows
  its font coverage as `(exists / total)`. Click a character to open the bitmap
  editor; characters outside the combine set are omitted entirely.
- **Glyph editor**: draw/erase pixels with the mouse, adjust `advance`, `top`
  and `left`, and save the glyph back to
  `fonts/<project>/glyphs/<codepoint>.txt`.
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
