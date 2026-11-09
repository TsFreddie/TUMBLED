const CRC_POLY = 0x04c11db7;

// CRC-32/MPEG-2 over the pack's little-endian word layout. Kept as plain
// 32-bit number arithmetic: the old BigInt version spent most of the build
// time here, and one lookup per byte is both exact and much faster.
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

const updateCrc = (crc: number, byte: number): number =>
  (((crc << 8) ^ lookupTable[((crc >>> 24) ^ byte) & 0xff]!) >>> 0);

export function crc32(data: Uint8Array): number {
  let crc = 0xffffffff;
  const length = data.length;
  let i = 0;
  while (i + 4 <= length) {
    // Each 4-byte word is processed little-endian, i.e. bytes reversed.
    crc = updateCrc(crc, data[i + 3]!);
    crc = updateCrc(crc, data[i + 2]!);
    crc = updateCrc(crc, data[i + 1]!);
    crc = updateCrc(crc, data[i]!);
    i += 4;
  }
  const remaining = length - i;
  if (remaining === 1) {
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, data[i]!);
  } else if (remaining === 2) {
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, data[i]!);
    crc = updateCrc(crc, data[i + 1]!);
  } else if (remaining === 3) {
    crc = updateCrc(crc, 0);
    crc = updateCrc(crc, data[i]!);
    crc = updateCrc(crc, data[i + 1]!);
    crc = updateCrc(crc, data[i + 2]!);
  }
  return crc >>> 0;
}

export class ResourcePackTableEntry {
  contentIndex: number;
  offset: number;
  length: number;
  crc: number;

  constructor(
    contentIndex: number,
    offset: number,
    length: number,
    crc: number,
  ) {
    this.contentIndex = contentIndex;
    this.offset = offset;
    this.length = length;
    this.crc = crc;
  }

  serialize(fileId: number): Uint8Array {
    const buffer = new ArrayBuffer(16);
    const view = new DataView(buffer);
    view.setUint32(0, fileId, true);
    view.setUint32(4, this.offset, true);
    view.setUint32(8, this.length, true);
    view.setUint32(12, this.crc, true);
    return new Uint8Array(buffer);
  }

  static deserialize(
    tableEntryData: Uint8Array,
  ): [number, ResourcePackTableEntry] {
    if (tableEntryData.length !== 16) {
      throw new Error("Invalid table entry data length");
    }
    const view = new DataView(tableEntryData.buffer, tableEntryData.byteOffset);
    const fileId = view.getUint32(0, true);
    const offset = view.getUint32(4, true);
    const length = view.getUint32(8, true);
    const crc = view.getUint32(12, true);

    const entry = new ResourcePackTableEntry(-1, offset, length, crc);
    return [fileId, entry];
  }

  toString(): string {
    return JSON.stringify(this);
  }
}

export class ResourcePack {
  static readonly TABLE_ENTRY_SIZE_BYTES = 16;
  static readonly MANIFEST_SIZE_BYTES = 12;

  tableSize: number;
  contentStart: number;
  timestamp: number;
  crc: number;
  contents: Uint8Array[];
  tableEntries: ResourcePackTableEntry[];
  finalized: boolean;
  numFiles?: number;
  /** length + CRC -> indices in contents, so dedup stays linear in pack size. */
  private contentIndexes = new Map<string, number[]>();

  constructor(isSystem: boolean) {
    this.tableSize = isSystem ? 512 : 256;
    this.contentStart =
      ResourcePack.MANIFEST_SIZE_BYTES +
      this.tableSize * ResourcePack.TABLE_ENTRY_SIZE_BYTES;
    this.timestamp = 0;

    this.crc = 0;

    this.contents = [];
    this.tableEntries = [];
    this.finalized = false;
  }

  getContentCrc(): number {
    const allContents = this.serializeContent();
    return crc32(allContents);
  }

  serializeManifest(crc?: number, timestamp?: number): Uint8Array {
    const buffer = new ArrayBuffer(12);
    const view = new DataView(buffer);
    view.setUint32(0, this.tableEntries.length, true);
    view.setUint32(4, crc ?? this.crc, true);
    view.setUint32(8, timestamp ?? this.timestamp, true);
    return new Uint8Array(buffer);
  }

  serializeTable(): Uint8Array {
    const tableData = new Uint8Array(
      this.tableSize * ResourcePack.TABLE_ENTRY_SIZE_BYTES,
    );
    for (let i = 0; i < this.tableEntries.length; i++) {
      tableData.set(
        this.tableEntries[i]!.serialize(i + 1),
        i * ResourcePack.TABLE_ENTRY_SIZE_BYTES,
      );
    }
    return tableData;
  }

  serializeContent(): Uint8Array {
    const serializedContentIndexes = new Set<number>();
    const serializedContent: Uint8Array[] = [];
    const sortedEntries = [...this.tableEntries].sort(
      (a, b) => a.offset - b.offset,
    );
    for (const entry of sortedEntries) {
      if (serializedContentIndexes.has(entry.contentIndex)) {
        continue;
      }

      serializedContentIndexes.add(entry.contentIndex);

      serializedContent.push(this.contents[entry.contentIndex]!);
    }

    const totalLength = serializedContent.reduce(
      (sum, arr) => sum + arr.length,
      0,
    );
    const result = new Uint8Array(totalLength);
    let offset = 0;
    for (const content of serializedContent) {
      result.set(content, offset);
      offset += content.length;
    }
    return result;
  }

  static deserialize(
    data: Uint8Array,
    isSystem: boolean = false,
  ): ResourcePack {
    const resourcePack = new ResourcePack(isSystem);

    if (data.length < ResourcePack.MANIFEST_SIZE_BYTES) {
      throw new Error("Data too short for manifest");
    }
    const manifestView = new DataView(data.buffer, data.byteOffset);
    const numFiles = manifestView.getUint32(0, true);
    const crc = manifestView.getUint32(4, true);
    const timestamp = manifestView.getUint32(8, true);
    resourcePack.numFiles = numFiles;
    resourcePack.crc = crc;
    resourcePack.timestamp = timestamp;

    let offset = ResourcePack.MANIFEST_SIZE_BYTES;

    resourcePack.tableEntries = [];
    for (let n = 0; n < numFiles; n++) {
      if (offset + ResourcePack.TABLE_ENTRY_SIZE_BYTES > data.length) {
        throw new Error("Data too short for table entry");
      }
      const tableEntryData = data.slice(
        offset,
        offset + ResourcePack.TABLE_ENTRY_SIZE_BYTES,
      );
      const [fileId, entry] =
        ResourcePackTableEntry.deserialize(tableEntryData);

      if (fileId === 0) {
        break;
      }

      if (fileId !== n + 1) {
        throw new Error(
          `File ID is expected to be ${n + 1}, but was ${fileId}`,
        );
      }

      resourcePack.tableEntries.push(entry);
      offset += ResourcePack.TABLE_ENTRY_SIZE_BYTES;
    }

    if (resourcePack.tableEntries.length !== numFiles) {
      throw new Error(
        `Number of files in manifest is ${numFiles}, but actual number is ${resourcePack.tableEntries.length}`,
      );
    }

    const uniqueOffsets = new Set<string>();
    for (const e of resourcePack.tableEntries) {
      uniqueOffsets.add(`${e.offset},${e.length}`);
    }
    const uniqueOffsetsList = Array.from(uniqueOffsets);

    for (const e of resourcePack.tableEntries) {
      e.contentIndex = uniqueOffsetsList.indexOf(`${e.offset},${e.length}`);
    }

    const loadedContentIndexes = new Set<number>();
    const sortedEntries = [...resourcePack.tableEntries].sort(
      (a, b) => a.contentIndex - b.contentIndex,
    );
    for (const entry of sortedEntries) {
      if (loadedContentIndexes.has(entry.contentIndex)) {
        continue;
      }

      loadedContentIndexes.add(entry.contentIndex);

      const contentOffset = entry.offset + resourcePack.contentStart;
      if (contentOffset + entry.length > data.length) {
        throw new Error("Content offset out of bounds");
      }
      const content = data.slice(contentOffset, contentOffset + entry.length);

      const calculatedCrc = crc32(content);

      if (calculatedCrc !== entry.crc) {
        throw new Error(
          `Entry ${entry} does not match CRC of content (${calculatedCrc}). Hint: try with${isSystem ? "out" : ""} the --system flag`,
        );
      }

      resourcePack.contents.push(content);
    }

    resourcePack.finalized = true;

    return resourcePack;
  }

  private finalize(): void {
    if (this.tableEntries.length > this.tableSize) {
      throw new Error(
        `Exceeded max number of resources. Must have ${this.tableSize} or fewer`,
      );
    }

    let currentOffset = this.contents.reduce((sum, c) => sum + c.length, 0);
    for (let i = this.tableEntries.length - 1; i >= 0; i--) {
      const tableEntry = this.tableEntries[i]!;
      if (tableEntry.offset === -1) {
        currentOffset -= tableEntry.length;

        for (const e of this.tableEntries) {
          if (e.contentIndex === tableEntry.contentIndex) {
            e.offset = currentOffset;
          }
        }
      }
    }

    this.crc = this.getContentCrc();

    this.finalized = true;
  }

  serialize(): Uint8Array {
    if (!this.finalized) {
      this.finalize();
    }

    const manifest = this.serializeManifest(this.crc);
    const table = this.serializeTable();
    const content = this.serializeContent();

    const totalLength = manifest.length + table.length + content.length;
    const result = new Uint8Array(totalLength);
    result.set(manifest, 0);
    result.set(table, manifest.length);
    result.set(content, manifest.length + table.length);
    return result;
  }

  addResource(content: Uint8Array): void {
    if (this.finalized) {
      throw new Error(
        "Cannot add additional resource, resource pack has already been finalized",
      );
    }

    const crc = crc32(content);
    const key = `${content.length}:${crc}`;
    const candidates = this.contentIndexes.get(key) ?? [];
    let contentIndex = -1;
    for (const candidate of candidates) {
      const existing = this.contents[candidate]!;
      let equal = true;
      for (let i = 0; i < existing.length; i++) {
        if (existing[i] !== content[i]) {
          equal = false;
          break;
        }
      }
      if (equal) {
        contentIndex = candidate;
        break;
      }
    }
    if (contentIndex === -1) {
      contentIndex = this.contents.length;
      this.contents.push(content);
      candidates.push(contentIndex);
      this.contentIndexes.set(key, candidates);
    }

    this.tableEntries.push(
      new ResourcePackTableEntry(contentIndex, -1, content.length, crc),
    );
  }

  dump(): void {
    console.log(`Manifest CRC: 0x${this.crc.toString(16)}`);
    console.log(`Calculated CRC: 0x${this.getContentCrc().toString(16)}`);
    console.log(`Num Items: ${this.tableEntries.length}`);
    for (let i = 0; i < this.tableEntries.length; i++) {
      const entry = this.tableEntries[i]!;
      console.log(
        `  ${i + 1}: Offset ${entry.offset} Length ${entry.length} CRC 0x${entry.crc.toString(16)}`,
      );
    }
  }
}
