export interface Glyph {
  top: number;
  left: number;
  width: number;
  height: number;
  advance: number;
  data: number[];
}

export const compress = (bits: number[]): { units: number; buffer: Buffer } | null => {
  let rleLen = 1 << (4 - 1);
  let units: { bit: 0 | 1; length: number }[] = [];

  let currentUnit: { bit: 0 | 1; length: number } = { bit: 0, length: 0 };
  for (let i = 0; i < bits.length; i++) {
    const bit = bits[i]!;
    if (bit == currentUnit.bit && currentUnit.length < rleLen) {
      currentUnit.length++;
    } else {
      if (currentUnit.length) {
        units.push(currentUnit);
      }
      currentUnit = { bit: bit ? 1 : 0, length: 1 };
    }
  }

  if (currentUnit.length) {
    units.push(currentUnit);
  }

  while (units.length > 0 && units[units.length - 1]!.bit === 0) {
    units.pop();
  }

  const buffer = Buffer.alloc(Math.ceil(units.length / 2));
  for (let i = 0; i < buffer.length; i++) {
    const unitLSB = units[i * 2] ?? { bit: 0, length: 1 };
    const unitMSB = units[i * 2 + 1] ?? { bit: 0, length: 1 };
    buffer[i] =
      (unitMSB.bit << 7) |
      ((unitMSB.length - 1) << 4) |
      (unitLSB.bit << 3) |
      (unitLSB.length - 1);
  }

  if (units.length > 255) {
    return null;
  }

  return {
    units: units.length,
    buffer,
  };
};

export class Writer {
  #length: number = 0;
  #capacity: number;
  #buffer: Buffer;

  constructor(capacity: number = 128) {
    this.#capacity = capacity;
    this.#buffer = Buffer.alloc(capacity);
  }

  #grow(target: number) {
    while (this.#capacity < target) {
      this.#capacity *= 2;
    }
    const newBuffer = Buffer.alloc(this.#capacity);
    this.#buffer.copy(newBuffer);
    this.#buffer = newBuffer;
  }

  get length() {
    return this.#length;
  }

  writeUint8(value: number): void {
    const target = this.#length + 1;
    if (target > this.#capacity) {
      this.#grow(target);
    }
    this.#buffer.writeUint8(value, this.#length);
    this.#length += 1;
  }

  writeInt8(value: number): void {
    const target = this.#length + 1;
    if (target > this.#capacity) {
      this.#grow(target);
    }
    this.#buffer.writeInt8(value, this.#length);
    this.#length += 1;
  }

  writeUint16LE(value: number): void {
    const target = this.#length + 2;
    if (target > this.#capacity) {
      this.#grow(target);
    }
    this.#buffer.writeUint16LE(value, this.#length);
    this.#length += 2;
  }

  writeUint32LE(value: number): void {
    const target = this.#length + 4;
    if (target > this.#capacity) {
      this.#grow(target);
    }
    this.#buffer.writeUint32LE(value, this.#length);
    this.#length += 4;
  }

  concat(buffer: Buffer): void {
    const target = this.#length + buffer.length;
    if (target > this.#capacity) {
      this.#grow(target);
    }
    buffer.copy(this.#buffer, this.#length);
    this.#length += buffer.length;
  }

  toBuffer(): Buffer {
    return this.#buffer.subarray(0, this.#length);
  }
}

// FontMetaDataV3.hash_table_size is a uint8, so the bucket count is at most 255.
// A hash table entry stores its bucket's start offset in the offset tables as a
// uint16; the bucket's entries may extend past 65535, but the start offset must
// fit.
const MAX_HASH_TABLE_SIZE = 255;
const MAX_BUCKET_OFFSET = 0xffff;

// The firmware loads a whole hash bucket into a 1 KiB cache. The largest
// entry (4 byte codepoint + 4 byte offset = 8 bytes) means at most 128
// entries per bucket.
const MAX_OFFSET_TABLE_ENTRIES = 128;

export interface HashTablePlan {
  tableSize: number;
  counts: number[];
  maxBucketSize: number;
  offsetTableBytes: number;
  maxBucketOffset: number;
  offsetOverflow: boolean;
  capacityOverflow: boolean;
}

const betterHashTablePlan = (
  candidate: HashTablePlan,
  current: HashTablePlan,
) => {
  const rank = (plan: HashTablePlan) =>
    plan.capacityOverflow ? 2 : plan.offsetOverflow ? 1 : 0;
  const rankDelta = rank(candidate) - rank(current);
  if (rankDelta !== 0) return rankDelta < 0;
  if (candidate.maxBucketSize !== current.maxBucketSize) {
    return candidate.maxBucketSize < current.maxBucketSize;
  }
  const squares = (plan: HashTablePlan) =>
    plan.counts.reduce((sum, count) => sum + count * count, 0);
  const squaresDelta = squares(candidate) - squares(current);
  if (squaresDelta !== 0) return squaresDelta < 0;
  return candidate.tableSize < current.tableSize;
};

/**
 * Pick the hash bucket count that minimizes the number of entries the firmware
 * loads for a lookup (the fullest bucket, then the sum of squared bucket sizes),
 * while keeping every bucket within the 1 KiB cache and every bucket's offset
 * start inside the 16-bit hash table field.
 */
export const planHashTable = (
  codepoints: number[],
  entryBytes: number,
): HashTablePlan => {
  if (!Number.isInteger(entryBytes) || entryBytes <= 0) {
    throw new Error(`Invalid offset table entry size: ${entryBytes}`);
  }
  let best: HashTablePlan | undefined;
  for (
    let tableSize = 1;
    tableSize <= MAX_HASH_TABLE_SIZE;
    tableSize += 1
  ) {
    const counts = new Array<number>(tableSize).fill(0);
    for (const codepoint of codepoints) {
      const bucket = codepoint % tableSize;
      counts[bucket] = (counts[bucket] ?? 0) + 1;
    }
    let maxBucketSize = 0;
    let offsetTableBytes = 0;
    let maxBucketOffset = 0;
    for (const count of counts) {
      if (count > maxBucketSize) maxBucketSize = count;
      maxBucketOffset = offsetTableBytes;
      offsetTableBytes += count * entryBytes;
    }
    const plan: HashTablePlan = {
      tableSize,
      counts,
      maxBucketSize,
      offsetTableBytes,
      maxBucketOffset,
      offsetOverflow: maxBucketOffset > MAX_BUCKET_OFFSET,
      capacityOverflow: maxBucketSize > MAX_OFFSET_TABLE_ENTRIES,
    };
    if (!best || betterHashTablePlan(plan, best)) best = plan;
  }
  return best!;
};

// Glyph bitmaps are zero-padded to a 32-bit word boundary (fontgen does the
// same), and the firmware only ever loads whole glyphs so the padding is safe.
const align4 = (length: number) => (4 - (length % 4)) % 4;

export class PBFBuilder {
  private glyphs: Record<number, Glyph> = {};

  constructor(
    private fontHeight: number,
    private wildcardCodepoint: number = 9647,
  ) {}

  public addGlyph(codepoint: number, glyph: Glyph) {
    this.glyphs[codepoint] = glyph;
  }

  private buildTables(compressed: boolean) {
    let codePointByteWidth = 2;
    let offsetByteWidth = 2;

    const glyphTable = new Writer();
    // The glyph table starts with a zeroed 32-bit word so that an offset of 0
    // can mean "glyph not present". Without it the first glyph (the wildcard)
    // would be stored at offset 0 and treated as missing by the firmware.
    glyphTable.writeUint32LE(0);

    if (this.glyphs[this.wildcardCodepoint] == undefined) {
      throw new Error("Wildcard glyph not found");
    }

    // get glyph list and shift wildcard to the front
    const glyphs = Object.entries(this.glyphs)
      .map(([codepoint, glyph]) => ({
        codepoint: parseInt(codepoint),
        glyph,
      }))
      .filter((g) => g.codepoint !== this.wildcardCodepoint);

    glyphs.unshift({
      codepoint: this.wildcardCodepoint,
      glyph: this.glyphs[this.wildcardCodepoint]!,
    });

    const ignoredGlyphs: typeof glyphs = [];
    const entries: { codepoint: number; offset: number }[] = [];

    for (const g of glyphs) {
      if (compressed) {
        const compressedGlyph = compress(g.glyph.data);
        if (compressedGlyph == null) {
          ignoredGlyphs.push(g);
          continue;
        }

        const offset = glyphTable.length;
        if (offset > 0xffff) {
          offsetByteWidth = 4;
        }
        entries.push({ codepoint: g.codepoint, offset });

        glyphTable.writeUint8(g.glyph.width);
        glyphTable.writeUint8(compressedGlyph.units);
        glyphTable.writeInt8(g.glyph.left);
        glyphTable.writeInt8(g.glyph.top);
        glyphTable.writeInt8(g.glyph.advance);
        glyphTable.concat(compressedGlyph.buffer);
        glyphTable.concat(Buffer.alloc(align4(compressedGlyph.buffer.length)));
      } else {
        const offset = glyphTable.length;
        if (offset > 0xffff) {
          offsetByteWidth = 4;
        }
        entries.push({ codepoint: g.codepoint, offset });

        const dataBytes = Math.ceil((g.glyph.width * g.glyph.height) / 8);

        glyphTable.writeUint8(g.glyph.width);
        glyphTable.writeUint8(g.glyph.height);
        glyphTable.writeInt8(g.glyph.left);
        glyphTable.writeInt8(g.glyph.top);
        glyphTable.writeInt8(g.glyph.advance);

        const dataBuffer = Buffer.alloc(dataBytes);
        for (let i = 0; i < g.glyph.data.length; i++) {
          const bitMask = 1 << (i % 8);
          const bytePosition = Math.floor(i / 8);
          let byte = dataBuffer[bytePosition]!;
          byte |= g.glyph.data[i] ? bitMask : 0;
          dataBuffer[bytePosition] = byte;
        }
        glyphTable.concat(dataBuffer);
        glyphTable.concat(Buffer.alloc(align4(dataBytes)));
      }

      if (g.codepoint > 65535) {
        codePointByteWidth = 4;
      }
    }

    const plan = planHashTable(
      entries.map((entry) => entry.codepoint),
      codePointByteWidth + offsetByteWidth,
    );
    const hashTableSize = plan.tableSize;
    const offsetTables: { codepoint: number; offset: number }[][] = Array.from(
      { length: hashTableSize },
      () => [],
    );
    let glyphCount = 0;
    for (const entry of entries) {
      const offsetTable = offsetTables[entry.codepoint % hashTableSize]!;
      if (offsetTable.length >= MAX_OFFSET_TABLE_ENTRIES) {
        ignoredGlyphs.push({
          codepoint: entry.codepoint,
          glyph: this.glyphs[entry.codepoint]!,
        });
        continue;
      }
      offsetTable.push(entry);
      glyphCount += 1;
    }
    for (const offsetTable of offsetTables) {
      offsetTable.sort((a, b) => a.codepoint - b.codepoint);
    }

    // build offset table
    const hashTable: {
      hash: number;
      offsetTableSize: number;
      offset: number;
    }[] = new Array(hashTableSize);
    const offsetTableBuffer = new Writer();
    let maxBucketOffset = 0;
    for (let i = 0; i < hashTableSize; i++) {
      const offsetTable = offsetTables[i]!;
      hashTable[i] = {
        hash: i,
        offsetTableSize: offsetTable.length,
        offset: offsetTableBuffer.length,
      };
      if (offsetTableBuffer.length > maxBucketOffset) {
        maxBucketOffset = offsetTableBuffer.length;
      }

      for (const entry of offsetTable) {
        if (codePointByteWidth == 4) {
          offsetTableBuffer.writeUint32LE(entry.codepoint);
        } else {
          offsetTableBuffer.writeUint16LE(entry.codepoint);
        }

        if (offsetByteWidth == 4) {
          offsetTableBuffer.writeUint32LE(entry.offset);
        } else {
          offsetTableBuffer.writeUint16LE(entry.offset);
        }
      }
    }

    // build hash table
    // Each bucket stores the 16-bit start offset of its slice in the offset
    // tables. The slice can extend past 65535; only the start offset must fit.
    const offsetTableBytes = offsetTableBuffer.length;
    const offsetTableOverflow = maxBucketOffset > MAX_BUCKET_OFFSET;
    const hashTableBuffer = new Writer();
    for (const entry of hashTable) {
      hashTableBuffer.writeUint8(entry.hash);
      hashTableBuffer.writeUint8(entry.offsetTableSize);
      // An overflowing candidate is never emitted (build() discards it or
      // throws), so clamp instead of crashing while probing both variants.
      hashTableBuffer.writeUint16LE(Math.min(entry.offset, 0xffff));
    }

    return {
      ignoredGlyphs,
      codePointByteWidth,
      offsetByteWidth,
      glyphCount,
      hashTableSize,
      offsetTableBytes,
      maxBucketOffset,
      offsetTableOverflow,
      hashTable: hashTableBuffer.toBuffer(),
      offsetTable: offsetTableBuffer.toBuffer(),
      glyphTable: glyphTable.toBuffer(),
    };
  }

  public build(force: "compressed" | "uncompressed" | "" = "") {
    let result;
    let compressed = false;

    if (force === "compressed") {
      result = this.buildTables(true);
      compressed = true;
    } else if (force === "uncompressed") {
      result = this.buildTables(false);
      compressed = false;
    } else {
      const uncompressedData = this.buildTables(false);
      const compressedData = this.buildTables(true);
      // Prefer the variant that keeps every glyph, then one whose bucket
      // offsets do not overflow (compression changes the offset width and
      // can drop glyphs whose RLE runs exceed the 8-bit unit count), then
      // the smaller glyph table.
      const ordered = [
        { data: uncompressedData, compressed: false },
        { data: compressedData, compressed: true },
      ].sort(
        (a, b) =>
          Number(a.data.offsetTableOverflow) -
            Number(b.data.offsetTableOverflow) ||
          a.data.ignoredGlyphs.length - b.data.ignoredGlyphs.length ||
          a.data.glyphTable.length - b.data.glyphTable.length,
      );
      const chosen = ordered[0]!;
      result = chosen.data;
      compressed = chosen.compressed;
    }

    if (result.offsetTableOverflow) {
      throw new Error(
        `Font is too large for the PBF format: a hash bucket starts at ` +
          `${result.maxBucketOffset} bytes into the offset tables, but the ` +
          `16-bit bucket offset field allows only 65535`,
      );
    }

    // Build Header
    const header = new Writer();
    header.writeUint8(3); // version
    header.writeUint8(this.fontHeight); // max height
    header.writeUint16LE(result.glyphCount); // number of glyphs
    header.writeUint16LE(this.wildcardCodepoint); // wildcard codepoint
    header.writeUint8(result.hashTableSize); // hash table size
    header.writeUint8(result.codePointByteWidth); // codepoint byte width
    header.writeUint8(10); // header size

    let features = 0;
    if (result.offsetByteWidth === 2) {
      features |= 0x01;
    }
    if (compressed) {
      features |= 0x02;
    }
    header.writeUint8(features); // features

    const buffer = Buffer.concat([
      header.toBuffer(),
      result.hashTable,
      result.offsetTable,
      result.glyphTable,
    ]);

    return {
      ignoredGlyphs: result.ignoredGlyphs,
      compressed,
      buffer,
    };
  }
}