// Minimal gettext MO catalog helpers for PebbleOS language packs.
// The PebbleOS reader needs the original hash table untouched, so the edited
// header string is appended to the file and only its table entry is updated.

const MO_MAGIC_LE = 0x950412de;
const MO_MAGIC_BE = 0xde120495;
export const TUMBLED_SUFFIX = " (TUMBLED)";
// PebbleOS PBL_I18N_NAME_LEN is 30, including the terminating NUL.
export const PBL_I18N_NAME_BYTES = 29;

const decoder = new TextDecoder("utf-8");
const encoder = new TextEncoder();

export function utf8Length(text) {
  return encoder.encode(text).length;
}

/** Cut a string to at most maxBytes UTF-8 bytes without splitting a character. */
export function truncateUtf8(text, maxBytes) {
  let out = "";
  let used = 0;
  for (const ch of text) {
    const size = utf8Length(ch);
    if (used + size > maxBytes) break;
    out += ch;
    used += size;
  }
  return out;
}

/** The name written into the catalog header, e.g. "简体中文 (TUMBLED)". */
export function tumbledName(name, suffix = TUMBLED_SUFFIX) {
  const clean = name.replace(/[\r\n]+$/g, "").trim();
  const suffixSize = utf8Length(suffix);
  if (utf8Length(clean) + suffixSize <= PBL_I18N_NAME_BYTES) {
    return clean + suffix;
  }
  return truncateUtf8(clean, PBL_I18N_NAME_BYTES - suffixSize) + suffix;
}

const readU32 = (view, offset, little) =>
  view.getUint32(offset, little);
const writeU32 = (view, offset, value, little) =>
  view.setUint32(offset, value, little);

function moContext(mo) {
  if (mo.length < 28) throw new Error("MO file is too short");
  const view = new DataView(mo.buffer, mo.byteOffset, mo.byteLength);
  const le = view.getUint32(0, true) === MO_MAGIC_LE;
  const be = view.getUint32(0, false) === MO_MAGIC_LE;
  if (!le && !be) {
    throw new Error("Not a gettext MO file (bad magic)");
  }
  // A read of a big-endian MO as little endian is 0xde120495.
  const little = le;
  const get = (o) => readU32(view, o, little);
  const set = (o, v) => writeU32(view, o, v, little);
  const n = get(8);
  const ot = get(12);
  const tt = get(16);
  return { view, little, get, set, n, ot, tt };
}

function findHeaderIndex(mo, ctx) {
  for (let i = 0; i < ctx.n; i++) {
    const len = ctx.get(ctx.ot + i * 8);
    if (len === 0) return i;
  }
  throw new Error("MO file has no header entry (empty msgid)");
}

function headerText(mo, ctx) {
  const i = findHeaderIndex(mo, ctx);
  const tlen = ctx.get(ctx.tt + i * 8);
  const toff = ctx.get(ctx.tt + i * 8 + 4);
  return { index: i, text: decoder.decode(mo.subarray(toff, toff + tlen)) };
}

/** Read the Name: value from a catalogue's header entry. */
export function getMoName(moInput) {
  const mo = moInput instanceof Uint8Array ? moInput : new Uint8Array(moInput);
  const ctx = moContext(mo);
  const { text } = headerText(mo, ctx);
  const line = text.split("\n").find((l) => l.startsWith("Name: "));
  if (!line) return null;
  return line.slice("Name: ".length).replace(/\r$/, "");
}

/** Return a new MO byte array whose header Name: line has the TUMBLED suffix. */
export function withTumbledMoName(moInput) {
  const mo = moInput instanceof Uint8Array ? moInput : new Uint8Array(moInput);
  const ctx = moContext(mo);
  const { index, text } = headerText(mo, ctx);

  const lines = text.split("\n");
  let lineIndex = -1;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].startsWith("Name: ")) {
      lineIndex = i;
      break;
    }
  }
  if (lineIndex < 0) throw new Error("MO header has no Name: line");

  const original = lines[lineIndex].slice("Name: ".length).replace(/\r$/, "");
  const name = tumbledName(original);
  const changed = "Name: " + name;
  const newText = lines.map((line, i) => (i === lineIndex ? changed : line)).join("\n");
  const newBytes = encoder.encode(newText);

  // Append the edited header and repoint only its translation-table entry.
  // Every other offset, the hash table and all index values stay valid.
  const out = new Uint8Array(mo.length + newBytes.length + 1);
  out.set(mo, 0);
  out.set(newBytes, mo.length);
  out[out.length - 1] = 0;

  const view = new DataView(out.buffer);
  if (ctx.little) {
    view.setUint32(ctx.tt + index * 8, newBytes.length, true);
    view.setUint32(ctx.tt + index * 8 + 4, mo.length, true);
  } else {
    view.setUint32(ctx.tt + index * 8, newBytes.length, false);
    view.setUint32(ctx.tt + index * 8 + 4, mo.length, false);
  }
  return out;
}
