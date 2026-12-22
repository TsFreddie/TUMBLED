import { expect, test } from "bun:test";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

import { findUnusedWeakGlyphs } from "./cleanup_unused_glyphs";

test("finds only weak-only glyph files at 24px and below", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "tumbled-cleanup-"));
  try {
    fs.mkdirSync(path.join(root, "fonts/TUMBLED_14/glyphs"), { recursive: true });
    fs.mkdirSync(path.join(root, "fonts/TUMBLED_24/glyphs"), { recursive: true });
    fs.writeFileSync(
      path.join(root, "regional_mapping.json"),
      JSON.stringify({
        base: "SC",
        variants: {
          "1": { TC: "TC-", HC: "TC-" },
          "2": { TC: "TC-", HC: "TC" },
          "3": { J: "J-" },
        },
      }),
    );
    for (const f of [
      "fonts/TUMBLED_14/glyphs/1-TC.txt",
      "fonts/TUMBLED_24/glyphs/1-TC.txt",
      "fonts/TUMBLED_14/glyphs/2-TC.txt",
      "fonts/TUMBLED_24/glyphs/3-J.txt",
    ]) fs.writeFileSync(path.join(root, f), "");
    expect(findUnusedWeakGlyphs(root)).toEqual([
      "fonts/TUMBLED_14/glyphs/1-TC.txt",
      "fonts/TUMBLED_24/glyphs/1-TC.txt",
      "fonts/TUMBLED_24/glyphs/3-J.txt",
    ]);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});
