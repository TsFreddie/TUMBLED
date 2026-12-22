import { expect, test } from "bun:test";
import { PBFBuilder, planHashTable, type Glyph } from "./pbf_builder";

const tinyGlyph = (height = 1): Glyph => ({
  top: 0,
  left: 0,
  width: 1,
  height,
  advance: 1,
  data: Array.from({ length: height }, () => 1),
});

const parsePbf = (buffer: Buffer) => {
  expect(buffer.readUInt8(0)).toBe(3);
  const height = buffer.readUInt8(1);
  const count = buffer.readUInt16LE(2);
  const wildcard = buffer.readUInt16LE(4);
  const tableSize = buffer.readUInt8(6);
  const codePointBytes = buffer.readUInt8(7);
  const headerSize = buffer.readUInt8(8);
  const features = buffer.readUInt8(9);
  const offsetBytes = features & 0x01 ? 2 : 4;
  const entryBytes = codePointBytes + offsetBytes;
  const offsetTableStart = headerSize + tableSize * 4;
  const glyphTableStart = offsetTableStart + count * entryBytes;
  const buckets: {
    hash: number;
    count: number;
    offset: number;
    codepoints: number[];
  }[] = [];
  let cumulativeOffset = 0;
  for (let i = 0; i < tableSize; i += 1) {
    const base = headerSize + i * 4;
    const hash = buffer.readUInt8(base);
    const bucketCount = buffer.readUInt8(base + 1);
    const offset = buffer.readUInt16LE(base + 2);
    expect(hash).toBe(i);
    expect(offset).toBe(cumulativeOffset);
    expect(offset).toBeLessThanOrEqual(0xffff);
    expect(bucketCount).toBeLessThanOrEqual(128);
    const codepoints: number[] = [];
    for (let j = 0; j < bucketCount; j += 1) {
      const entry = offsetTableStart + offset + j * entryBytes;
      const codepoint =
        codePointBytes === 2
          ? buffer.readUInt16LE(entry)
          : buffer.readUInt32LE(entry);
      expect(codepoint % tableSize).toBe(i);
      codepoints.push(codepoint);
    }
    expect(codepoints).toEqual([...codepoints].sort((a, b) => a - b));
    cumulativeOffset += bucketCount * entryBytes;
    buckets.push({ hash, count: bucketCount, offset, codepoints });
  }
  expect(cumulativeOffset).toBe(count * entryBytes);
  expect(glyphTableStart).toBeLessThanOrEqual(buffer.length);
  return {
    height,
    count,
    wildcard,
    tableSize,
    codePointBytes,
    offsetBytes,
    buckets,
  };
};

test("small fonts use the smallest table with perfectly sized buckets", () => {
  const codepoints = Array.from({ length: 100 }, (_, index) => index);
  const plan = planHashTable(codepoints, 4);
  expect(plan.tableSize).toBe(100);
  expect(plan.maxBucketSize).toBe(1);
  expect(plan.offsetTableBytes).toBe(400);
  expect(plan.offsetOverflow).toBe(false);
  expect(plan.capacityOverflow).toBe(false);
});

test("large fonts fit bucket starts in 16 bits and keep buckets balanced", () => {
  const codepoints = Array.from({ length: 10_980 }, (_, index) => index + 1);
  const plan = planHashTable(codepoints, 6);
  expect(plan.offsetTableBytes).toBe(10_980 * 6);
  expect(plan.maxBucketOffset).toBeLessThanOrEqual(0xffff);
  expect(plan.offsetOverflow).toBe(false);
  expect(plan.capacityOverflow).toBe(false);
  expect(plan.tableSize).toBe(189);
  expect(plan.maxBucketSize).toBe(59);
});

test("PBFBuilder writes balanced buckets with fitting offsets", () => {
  const builder = new PBFBuilder(18);
  builder.addGlyph(9647, tinyGlyph());
  for (let codepoint = 0x41; codepoint < 0x41 + 200; codepoint += 1) {
    builder.addGlyph(codepoint, tinyGlyph());
  }
  const { buffer, ignoredGlyphs } = builder.build();
  expect(ignoredGlyphs).toEqual([]);
  const parsed = parsePbf(buffer);
  expect(parsed.count).toBe(201);
  const expected = planHashTable(
    [9647, ...Array.from({ length: 200 }, (_, i) => 0x41 + i)],
    4,
  );
  expect(parsed.tableSize).toBe(expected.tableSize);
  expect(parsed.buckets.reduce((sum, bucket) => sum + bucket.count, 0)).toBe(201);
});

test("PBFBuilder handles offset tables larger than 65535 bytes", () => {
  const builder = new PBFBuilder(40);
  const codepoints = Array.from({ length: 11_001 }, (_, index) => index + 1);
  for (const codepoint of codepoints) {
    builder.addGlyph(codepoint, tinyGlyph(40));
  }
  builder.addGlyph(9647, tinyGlyph(40));
  const { buffer, ignoredGlyphs } = builder.build();
  expect(ignoredGlyphs).toEqual([]);
  const parsed = parsePbf(buffer);
  expect(parsed.count).toBe(11_001);
  expect(
    parsed.count * (parsed.codePointBytes + parsed.offsetBytes),
  ).toBeGreaterThan(0xffff);
  expect(parsed.tableSize).toBeGreaterThan(0);
  expect(parsed.buckets.every((bucket) => bucket.offset <= 0xffff)).toBe(true);
});
