// Combine a translation's STRINGS catalog with a TUMBLED font pack.
//
// A PebbleOS language pack is 30 resources in a fixed order: STRINGS, then
// 29 font slots. All 29 font slots come from the TUMBLED pack; the translation
// pack's own font payloads are never copied into the result.

import { parsePbl, serializePbl } from "./pbl.js";
import { getMoName, withTumbledMoName } from "./mo.js";

export const LANGUAGE_PACK_RESOURCES = 30;

function packWithStrings(stringsBytes, fontBytes) {
  const font = parsePbl(fontBytes);
  if (font.resources.length !== LANGUAGE_PACK_RESOURCES) {
    throw new Error(
      "TUMBLED font pack has " +
        font.resources.length +
        " resources, expected " +
        LANGUAGE_PACK_RESOURCES,
    );
  }
  const resources = [stringsBytes, ...font.resources.slice(1)];
  return {
    bytes: serializePbl(resources),
    name: getMoName(stringsBytes),
    fontSlots: font.resources.slice(1).filter((r) => r.length > 0).length,
  };
}

/** Assemble from a compiled STRINGS .mo byte array (used by the PO source flow). */
export function assembleLanguagePackFromStrings(stringsBytes, fontBytes) {
  return packWithStrings(stringsBytes, fontBytes);
}

/** Assemble from a pebbleos-translations built .pbl (kept for compatibility). */
export function assembleLanguagePack(translationBytes, fontBytes) {
  const translation = parsePbl(translationBytes);
  if (translation.resources.length < 1) {
    throw new Error("Translation pack has no STRINGS resource");
  }
  const originalName = getMoName(translation.resources[0]);
  const strings = withTumbledMoName(translation.resources[0]);
  const result = packWithStrings(strings, fontBytes);
  return { ...result, originalName, translationFontSlots: translation.resources.slice(1).filter((r) => r.length > 0).length };
}
