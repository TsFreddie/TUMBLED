# TUMBLED language pack assembler

Minimal GitHub Pages page (简体中文 / 繁體中文) that builds a TUMBLED language
pack from the latest TUMBLED font bundle and the current PebbleOS translation
source.

Open: https://tsfreddie.github.io/TUMBLED/

## Data flow

- Font bundle: zips/TUMBLED_<region>.zip in this branch (copies of the latest
  TUMBLED release zips). The page fetches them from jsDelivr:
  https://cdn.jsdelivr.net/gh/TsFreddie/TUMBLED@gh-pages/zips/TUMBLED_SC.zip
  with a same-origin ./zips/... fallback.
- Translation source: raw.githubusercontent.com/coredevices/pebbleos-translations/main/<locale>/tintin.po
  (the .po source, not the built .pbl). It is compiled to a gettext .mo in the
  browser by lib/po.js.

The page takes the translation's STRINGS catalog, all 29 font slots from
TUMBLED, and sets the header Name to "<language name> (TUMBLED)".
It sets the header Language to a TUMBLED language subtag `tb_XX` (e.g.
`zh_CN` -> `tb_CN`) instead of the translation's locale, so the phone app's
language pack auto-update does not match the pack to an official one.

## Files

- index.html - page (two selects and one download button)
- app.js - locale list, fetch, assemble, i18n
- lib/po.js - PO -> MO compiler (gettext hash table included)
- lib/pbl.js - Pebble resource pack reader/writer
- lib/mo.js - gettext MO header helpers
- lib/zip.js - ZIP reader for the zip bundle
- lib/assemble.js - STRINGS + TUMBLED font slots -> .pbl
- lib/crc32.js - Pebble resource pack CRC-32
- zips/ - latest TUMBLED region zips and version.json

## Update zips

Replace zips/TUMBLED_<region>.zip with the new release build, update
zips/version.json, commit and push this branch. jsDelivr caches branches for
up to 12 hours; purge or use the same-origin ./zips/ path if needed.
