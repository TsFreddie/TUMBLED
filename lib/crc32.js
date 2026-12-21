// CRC-32/MPEG-2 over the pack's little-endian word layout.
// This is the exact CRC used by Pebble resource packs (see tool/lib/pbl.ts).

const CRC_POLY = 0x04c11db7;

const lookupTable = (() => {
  const table = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let rr = i << 24;
    for (let x = 0; x < 8; x++) {
      rr = (rr & 0x80000000) !== 0 ? (rr << 1) ^ CRC_POLY : rr << 1;
    }
    table[i] = rr >>> 0;
  }
  return table;
})();

const updateCrc = (crc, byte) =>
  ((crc << 8) ^ lookupTable[((crc >>> 24) ^ byte) & 0xff]) >>> 0;

export function crc32(data) {
  let crc = 0xffffffff;
  const length = data.length;
  let i = 0;
  while (i + 4 <= length) {
    // Each 4-byte word is processed little-endian, i.e. bytes reversed.
    crc = updateCrc(crc, data[i + 3]);
    crc = updateCrc(crc, data[i + 2]);
    crc = updateCrc(crc, data[i + 1]);
    crc = updateCrc(crc, data[i]);
    i += 4;
  }
  const remaining = length - i;
  if (remaining === 1) {
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, data[i]);
  } else if (remaining === 2) {
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, data[i]);
    crc = updateCrc(crc, data[i + 1]);
  } else if (remaining === 3) {
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, data[i]);
    crc = updateCrc(crc, data[i + 1]);
    crc = updateCrc(crc, data[i + 2]);
  }
  return crc >>> 0;
}
