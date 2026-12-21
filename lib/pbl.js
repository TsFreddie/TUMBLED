// Pebble resource pack (.pbl) reader and writer.
// Mirrors tool/lib/pbl.ts in the TUMBLED repository.

import { crc32 } from "./crc32.js";

export const PBL_MANIFEST_SIZE = 12;
export const PBL_TABLE_SIZE = 256;
export const PBL_TABLE_ENTRY_SIZE = 16;
export const PBL_CONTENT_START =
  PBL_MANIFEST_SIZE + PBL_TABLE_SIZE * PBL_TABLE_ENTRY_SIZE;

const asBytes = (value) => {
  if (value instanceof Uint8Array) return value;
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  if (ArrayBuffer.isView(value)) {
    return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
  }
  throw new TypeError("Expected an ArrayBuffer or Uint8Array");
};

/**
 * Parse a non-system Pebble resource pack. Returns the resource payloads in
 * table order (resource 0 is the STRINGS catalog in a language pack).
 */
export function parsePbl(input) {
  const data = asBytes(input);
  if (data.length < PBL_CONTENT_START) {
    throw new Error("PBL file is too short");
  }
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const numFiles = view.getUint32(0, true);
  const crc = view.getUint32(4, true);
  const timestamp = view.getUint32(8, true);

  if (numFiles === 0 || numFiles > PBL_TABLE_SIZE) {
    throw new Error("PBL has an invalid resource count: " + numFiles);
  }

  const resources = new Array(numFiles);
  const entries = new Array(numFiles);
  const cache = new Map();

  for (let i = 0; i < numFiles; i++) {
    const p = PBL_MANIFEST_SIZE + i * PBL_TABLE_ENTRY_SIZE;
    const fileId = view.getUint32(p, true);
    const offset = view.getUint32(p + 4, true);
    const length = view.getUint32(p + 8, true);
    const entryCrc = view.getUint32(p + 12, true);
    if (fileId !== i + 1) {
      throw new Error(
        "PBL table entry " + i + " has file id " + fileId + ", expected " + (i + 1),
      );
    }
    if (offset + length > data.length - PBL_CONTENT_START) {
      throw new Error("PBL table entry " + i + " points outside the file");
    }
    const key = offset + ":" + length;
    let content = cache.get(key);
    if (!content) {
      content = data.slice(
        PBL_CONTENT_START + offset,
        PBL_CONTENT_START + offset + length,
      );
      const actual = crc32(content);
      if (actual !== entryCrc) {
        throw new Error(
          "PBL table entry " + i + " CRC mismatch (got " + actual + ", expected " + entryCrc + ")",
        );
      }
      cache.set(key, content);
    }
    resources[i] = content;
    entries[i] = { fileId, offset, length, crc: entryCrc };
  }

  return { numFiles, crc, timestamp, resources, entries };
}

/**
 * Serialize a non-system resource pack from an ordered list of resources.
 * Duplicate payloads are stored once, with the last occurrence owning the
 * bytes (the loader reads the total length from the final table entry).
 */
export function serializePbl(inputResources) {
  const resources = inputResources.map(asBytes);
  if (resources.length === 0 || resources.length > PBL_TABLE_SIZE) {
    throw new Error("A PBL must have 1 to " + PBL_TABLE_SIZE + " resources");
  }

  const keyOf = (content) => content.length + ":" + crc32(content);
  const seen = new Map();
  const uniqueReversed = [];
  for (let i = resources.length - 1; i >= 0; i--) {
    const key = keyOf(resources[i]);
    if (!seen.has(key)) {
      seen.set(key, true);
      uniqueReversed.push(resources[i]);
    }
  }
  const unique = uniqueReversed.reverse();

  const offsets = new Map();
  let total = 0;
  for (const content of unique) {
    offsets.set(keyOf(content), total);
    total += content.length;
  }

  const body = new Uint8Array(total);
  let cursor = 0;
  for (const content of unique) {
    body.set(content, cursor);
    cursor += content.length;
  }

  const table = new Uint8Array(PBL_TABLE_SIZE * PBL_TABLE_ENTRY_SIZE);
  const tview = new DataView(table.buffer);
  for (let i = 0; i < resources.length; i++) {
    const content = resources[i];
    const p = i * PBL_TABLE_ENTRY_SIZE;
    tview.setUint32(p, i + 1, true);
    tview.setUint32(p + 4, offsets.get(keyOf(content)), true);
    tview.setUint32(p + 8, content.length, true);
    tview.setUint32(p + 12, crc32(content), true);
  }

  const result = new Uint8Array(PBL_MANIFEST_SIZE + table.length + body.length);
  const rview = new DataView(result.buffer);
  rview.setUint32(0, resources.length, true);
  rview.setUint32(4, crc32(body), true);
  rview.setUint32(8, 0, true);
  result.set(table, PBL_MANIFEST_SIZE);
  result.set(body, PBL_MANIFEST_SIZE + table.length);
  return result;
}
