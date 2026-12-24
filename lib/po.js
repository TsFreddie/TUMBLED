// PO -> MO compiler for PebbleOS language packs.
// The translation sources live in coredevices/pebbleos-translations as .po
// files; a browser cannot run msgfmt, so this implements the subset of the
// gettext PO format those catalogs use and writes a standard little-endian
// gettext MO file with a valid GNU hash table (PebbleOS's reader needs one).

import { tumbledName, truncateUtf8 } from "./mo.js";

const encoder = new TextEncoder();

const PO_ESCAPES = {
  n: "\n",
  t: "\t",
  r: "\r",
  '"': '"',
  "\\": "\\",
  a: "\x07",
  b: "\b",
  f: "\f",
  v: "\v",
};

function parseQuoted(raw) {
  let out = "";
  let i = 0;
  while (i < raw.length) {
    while (i < raw.length && /\s/.test(raw[i])) i++;
    if (raw[i] !== '"') break;
    i++;
    while (i < raw.length && raw[i] !== '"') {
      const ch = raw[i++];
      if (ch !== "\\") {
        out += ch;
        continue;
      }
      const esc = raw[i++];
      if (esc in PO_ESCAPES) {
        out += PO_ESCAPES[esc];
      } else if (/[0-7]/.test(esc)) {
        let oct = esc;
        while (oct.length < 3 && i < raw.length && /[0-7]/.test(raw[i])) oct += raw[i++];
        out += String.fromCharCode(parseInt(oct, 8));
      } else if (esc === "x") {
        let hex = "";
        while (i < raw.length && /[0-9a-fA-F]/.test(raw[i])) hex += raw[i++];
        out += String.fromCharCode(parseInt(hex, 16));
      } else {
        out += esc;
      }
    }
    if (raw[i] === '"') i++;
  }
  return out;
}

/** Parse the simple, non-plural PO catalogs used by pebbleos-translations. */
export function parsePo(source) {
  if (source.charCodeAt(0) === 0xfeff) source = source.slice(1);
  const entries = [];
  let cur = null;
  let field = null;
  let fuzzy = false;

  const flush = () => {
    if (cur && cur.msgid !== undefined && !fuzzy) entries.push(cur);
    cur = null;
    field = null;
    fuzzy = false;
  };

  for (const rawLine of source.split("\n")) {
    const line = rawLine.trim();
    if (line === "") {
      flush();
      continue;
    }
    if (line.startsWith("#")) {
      if (line.startsWith("#,") && /\bfuzzy\b/.test(line)) fuzzy = true;
      continue;
    }
    if (line.startsWith('"')) {
      if (!cur || !field) throw new Error("PO continuation without a field");
      const value = parseQuoted(line);
      if (field.startsWith("msgstr[")) cur.msgstr_plural[field.slice(7, -1)] += value;
      else cur[field] = (cur[field] || "") + value;
      continue;
    }
    const match = /^(msgctxt|msgid_plural|msgid|msgstr(?:\[(\d+)\])?)\s+(.*)$/.exec(line);
    if (!match) continue;
    if (!cur) cur = { msgstr_plural: {} };
    field = match[1];
    if (field === "msgstr_plural") field = "msgstr_plural";
    if (field.startsWith("msgstr[")) {
      cur.msgstr_plural[match[2]] = parseQuoted(match[3]);
    } else if (field === "msgstr") {
      cur.msgstr = parseQuoted(match[3]);
    } else {
      cur[field] = parseQuoted(match[3]);
    }
  }
  flush();
  return entries;
}

function getHeaderField(header, name) {
  const line = header.split("\n").find((l) => l.startsWith(name + ":"));
  return line ? line.slice(name.length + 1).trim() : undefined;
}

function setHeaderField(header, name, value) {
  const lines = header.split("\n");
  const index = lines.findIndex((l) => l.startsWith(name + ":"));
  if (index >= 0) lines[index] = name + ": " + value;
  else lines.push(name + ": " + value);
  return lines.join("\n");
}

const FIRMWARE_LOCALES = { zh_Hans: "zh_CN", zh_Hant: "zh_TW" };

// The phone app's language pack auto-update matches installed packs by locale.
// Give packs a TUMBLED language subtag (`tb_XX`) so they never match an
// official pack.
export function tumbledLocale(language) {
  const region = (language.split("_")[1] || language).slice(0, 2).toUpperCase();
  return "tb_" + region;
}

// The same normalisation as tools/lang_commands.py firmware_catalog().
function normalizeHeader(header, locale) {
  let rawVersion = (getHeaderField(header, "Project-Id-Version") || "").trim();
  if (!/^[1-9][0-9]*(?:\.[0-9]+)?$/.test(rawVersion) || Number(rawVersion.split(".")[0]) > 65535 || rawVersion.length > 9) {
    rawVersion = "1";
  }
  header = setHeaderField(header, "Project-Id-Version", rawVersion);

  let language = getHeaderField(header, "Language") || locale;
  language = FIRMWARE_LOCALES[language] || language;
  header = setHeaderField(header, "Language", tumbledLocale(language));

  let name =
    getHeaderField(header, "Name") ||
    (getHeaderField(header, "Language-Team") || "").replace(/\s*<[^>]*>\s*$/, "").trim() ||
    language;
  name = name.split("\n")[0];
  name = truncateUtf8(name, 29);
  header = setHeaderField(header, "Name", tumbledName(name));
  return header;
}

/** The GNU gettext hash used by PebbleOS's i18n reader. Stops at NUL. */
function gettextHash(bytes) {
  let hash = 0;
  for (let i = 0; i < bytes.length; i++) {
    const code = bytes[i];
    if (code === 0) break;
    hash <<= 4;
    hash += code;
    const tmp = hash & 0xf0000000;
    if (tmp !== 0) {
      hash ^= tmp;
      hash ^= tmp >>> 24;
    }
    hash >>>= 0;
  }
  return hash >>> 0;
}

function nextPrime(n) {
  for (let x = Math.max(3, n); ; x++) {
    let prime = true;
    for (let d = 2; d * d <= x; d++) if (x % d === 0) { prime = false; break; }
    if (prime) return x;
  }
}

/** Compile a PO catalog to a little-endian gettext MO Uint8Array. */
export function compilePo(source, locale = "") {
  const parsed = parsePo(source);
  if (!parsed.length) throw new Error("PO catalog has no entries");

  // Header is the empty msgid without a context.
  const header = parsed.find((e) => e.msgid === "" && !e.msgctxt);
  if (!header) throw new Error("PO catalog has no header");
  header.msgstr = normalizeHeader(header.msgstr, locale);

  const pairs = [];
  for (const e of parsed) {
    if (e !== header) {
      const values = e.msgid_plural !== undefined ? Object.values(e.msgstr_plural) : [e.msgstr || ""];
      if (!values.some((value) => value.length > 0)) continue;
    }
    const ctx = e.msgctxt ? e.msgctxt + "\u0004" : "";
    let orig = ctx + e.msgid;
    let msgstr = e.msgstr || "";
    if (e.msgid_plural !== undefined) {
      orig += "\u0000" + e.msgid_plural;
      const nums = Object.keys(e.msgstr_plural).sort((a, b) => Number(a) - Number(b));
      msgstr = nums.map((n) => e.msgstr_plural[n]).join("\u0000");
    }
    pairs.push([orig, msgstr]);
  }

  const n = pairs.length;
  const hsize = nextPrime(Math.max(3, Math.floor(n * 1.5)));
  const hash = new Uint32Array(hsize);
  for (let i = 0; i < n; i++) {
    const h = gettextHash(encoder.encode(pairs[i][0]));
    let idx = h % hsize;
    const step = (h % (hsize - 2)) + 1;
    while (hash[idx] !== 0) idx = (idx + step) % hsize;
    hash[idx] = i + 1;
  }

  const b = pairs.map(([orig, msgstr]) => [encoder.encode(orig), encoder.encode(msgstr)]);
  const ot = 28;
  const tt = ot + n * 8;
  let cursor = tt + n * 8;
  const offsets = new Array(n);
  const lengths = new Array(n);
  for (let i = 0; i < n; i++) { lengths[i] = b[i][0].length; offsets[i] = cursor; cursor += lengths[i] + 1; }
  const toff = new Array(n); const tlen = new Array(n);
  for (let i = 0; i < n; i++) { tlen[i] = b[i][1].length; toff[i] = cursor; cursor += tlen[i] + 1; }
  const hoff = cursor; cursor += hsize * 4;
  const out = new Uint8Array(cursor);
  const view = new DataView(out.buffer);
  view.setUint32(0, 0x950412de, true); view.setUint32(4, 0, true); view.setUint32(8, n, true);
  view.setUint32(12, ot, true); view.setUint32(16, tt, true); view.setUint32(20, hsize, true); view.setUint32(24, hoff, true);
  let p = ot;
  for (let i = 0; i < n; i++) { view.setUint32(p, lengths[i], true); view.setUint32(p + 4, offsets[i], true); out.set(b[i][0], offsets[i]); out[offsets[i] + lengths[i]] = 0; p += 8; }
  p = tt;
  for (let i = 0; i < n; i++) { view.setUint32(p, tlen[i], true); view.setUint32(p + 4, toff[i], true); out.set(b[i][1], toff[i]); out[toff[i] + tlen[i]] = 0; p += 8; }
  for (let i = 0; i < hsize; i++) view.setUint32(hoff + i * 4, hash[i], true);
  return out;
}
