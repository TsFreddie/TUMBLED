// Tiny ZIP reader for the TUMBLED release bundles (deflate or stored entries).
// Uses the browser's built-in DecompressionStream for raw deflate data.

const zipCrc32 = (data) => {
  let crc = 0xffffffff;
  for (let i = 0; i < data.length; i++) {
    crc ^= data[i];
    for (let k = 0; k < 8; k++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  }
  return (crc ^ 0xffffffff) >>> 0;
};

const EOCD_SIG = 0x06054b50;
const CENTRAL_SIG = 0x02014b50;
const LOCAL_SIG = 0x04034b50;
const utf8 = new TextDecoder("utf-8");

async function inflateRaw(data) {
  if (typeof DecompressionStream === "undefined") {
    throw new Error("This browser cannot decompress ZIP data (no DecompressionStream)");
  }
  const stream = new Blob([data]).stream().pipeThrough(new DecompressionStream("deflate-raw"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

/** Read all entries from a ZIP archive into a Map<filename, Uint8Array>. */
export async function readZip(input) {
  const data = input instanceof Uint8Array ? input : new Uint8Array(input);
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);

  let eocd = -1;
  const stop = Math.max(0, data.length - 22 - 65535);
  for (let i = data.length - 22; i >= stop; i--) {
    if (view.getUint32(i, true) === EOCD_SIG) {
      eocd = i;
      break;
    }
  }
  if (eocd < 0) throw new Error("Not a ZIP archive (no end-of-central-directory record)");

  const total = view.getUint16(eocd + 10, true);
  const cdSize = view.getUint32(eocd + 12, true);
  const cdOffset = view.getUint32(eocd + 16, true);
  if (cdOffset + cdSize > data.length) throw new Error("ZIP central directory is out of range");

  const files = new Map();
  let p = cdOffset;
  for (let n = 0; n < total; n++) {
    if (view.getUint32(p, true) !== CENTRAL_SIG) throw new Error("Bad ZIP central directory entry");
    const flags = view.getUint16(p + 8, true);
    const method = view.getUint16(p + 10, true);
    const expectedCrc = view.getUint32(p + 16, true);
    const compressedSize = view.getUint32(p + 20, true);
    const uncompressedSize = view.getUint32(p + 24, true);
    const nameLen = view.getUint16(p + 28, true);
    const extraLen = view.getUint16(p + 30, true);
    const commentLen = view.getUint16(p + 32, true);
    const localOffset = view.getUint32(p + 42, true);
    const name = utf8.decode(data.subarray(p + 46, p + 46 + nameLen));

    if (view.getUint32(localOffset, true) !== LOCAL_SIG) throw new Error("Bad ZIP local header for " + name);
    const localNameLen = view.getUint16(localOffset + 26, true);
    const localExtraLen = view.getUint16(localOffset + 28, true);
    const start = localOffset + 30 + localNameLen + localExtraLen;
    const compressed = data.subarray(start, start + compressedSize);

    let bytes;
    if (method === 0) {
      bytes = compressed.slice();
    } else if (method === 8) {
      bytes = await inflateRaw(compressed);
    } else {
      throw new Error("Unsupported ZIP compression method " + method + " for " + name);
    }
    if (bytes.length !== uncompressedSize) {
      throw new Error("ZIP entry size mismatch for " + name);
    }
    if (zipCrc32(bytes) !== expectedCrc) {
      throw new Error("ZIP entry CRC mismatch for " + name);
    }
    files.set(name, bytes);
    p += 46 + nameLen + extraLen + commentLen;
  }
  return files;
}

/** Find and read a single file from a ZIP archive by filename. */
export async function readZipEntry(input, filename) {
  const files = await readZip(input);
  const bytes = files.get(filename);
  if (!bytes) throw new Error("ZIP has no entry named " + filename);
  return bytes;
}
