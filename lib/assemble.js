// Combine a pebbleos-translations language pack with a TUMBLED font pack.
//
// A PebbleOS language pack is 30 resources in a fixed order: STRINGS, then
// 29 font slots. The translation pack supplies only the STRINGS catalog; all
// of its own font slots are dropped. Every font slot comes from TUMBLED.

import { parsePbl, serializePbl } from "./pbl.js";
import { getMoName, withTumbledMoName } from "./mo.js";

export const LANGUAGE_PACK_RESOURCES = 30;

export function assembleLanguagePack(translationBytes, fontBytes) {
  const translation = parsePbl(translationBytes);
  const font = parsePbl(fontBytes);

  if (font.resources.length !== LANGUAGE_PACK_RESOURCES) {
    throw new Error(
      "TUMBLED font pack has " +
        font.resources.length +
        " resources, expected " +
        LANGUAGE_PACK_RESOURCES,
    );
  }
  if (translation.resources.length < 1) {
    throw new Error("Translation pack has no STRINGS resource");
  }

  const originalName = getMoName(translation.resources[0]);
  const strings = withTumbledMoName(translation.resources[0]);
  const name = getMoName(strings);

  // STRINGS from the translation + every font slot from TUMBLED. The
  // translation pack's own font payloads are never copied into the result.
  const resources = [strings, ...font.resources.slice(1)];
  const bytes = serializePbl(resources);

  return {
    bytes,
    name,
    originalName,
    translationFontSlots: translation.resources.slice(1).filter((r) => r.length > 0).length,
    fontSlots: font.resources.slice(1).filter((r) => r.length > 0).length,
  };
}
