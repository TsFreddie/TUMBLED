# TUMBLED language pack assembler

Static GitHub Pages tool for turning the latest TUMBLED fonts and the latest
PebbleOS translation into one ready language pack (.pbl).

Open: https://tsfreddie.github.io/TUMBLED/

## What it does

1. Reads https://api.github.com/repos/TsFreddie/TUMBLED/releases/latest and
   takes the TUMBLED_<region>.zip bundle for the chosen region.
2. Reads https://api.github.com/repos/coredevices/pebbleos-translations/releases/latest
   and takes the chosen <locale>.pbl.
3. Keeps only the translation pack's STRINGS catalog (resource 0). Every font
   slot from the translation pack is dropped.
4. Fills all 29 font slots from the TUMBLED pack for the chosen watch and
   region.
5. Rewrites the gettext header's Name: line to "<language name> (TUMBLED)",
   for example "简体中文 (TUMBLED)".
6. Downloads the assembled .pbl.

The result is a 30-resource PebbleOS language pack in the same layout the
firmware expects: STRINGS followed by 29 font slots.

This exists so a translation update does not need a new TUMBLED release.

## Files

- index.html - page
- app.js - release lookup and UI logic
- lib/pbl.js - Pebble resource pack (.pbl) reader and writer
- lib/mo.js - gettext MO Name: header edit
- lib/zip.js - small ZIP reader for the TUMBLED release bundle
- lib/assemble.js - merge a translation's STRINGS with a TUMBLED font pack
- lib/crc32.js - Pebble resource pack CRC-32
- worker/worker.js - optional Cloudflare Worker CORS relay
- worker/wrangler.toml - Worker deploy config
- worker/README.md - Worker deploy notes

## Run locally

    python3 -m http.server 8000

Then open http://localhost:8000/.

Browser note: GitHub's release download host does not send CORS headers, so
the direct in-page fetch of a release zip is blocked by browsers in normal
use. The page catches that and shows direct download links plus a local file
chooser; the assembly itself is entirely in the browser. Optionally deploy the
tiny Cloudflare Worker in worker/ (free plan) and paste its URL into the
page's CORS relay box for a one-click path.

## Deploy

This is the root of the gh-pages branch. GitHub Pages serves it as a project
site at https://tsfreddie.github.io/TUMBLED/.
