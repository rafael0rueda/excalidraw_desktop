/**
 * Assertions over what the app is built with besides Rust: the versions and
 * the bundled libraries.
 *
 *   node scripts/check.mjs
 */
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import * as erLibrary from "./build-er-library.mjs";
import * as kanagawaLibrary from "./build-kanagawa-erd-library.mjs";
import { versions } from "./version.mjs";

let checks = 0;
const check = (name, fn) => {
  fn();
  checks++;
  console.log(`  ok  ${name}`);
};

check("every place the version is written agrees", () => {
  const found = versions();
  const distinct = [...new Set(found.map(([, version]) => version))];
  assert.equal(
    distinct.length,
    1,
    `run \`npm run bump -- <version>\`:\n${found.map(([file, version]) => `  ${version}  ${file}`).join("\n")}`,
  );
});

check("the bundled libraries are exactly what their generators write", () => {
  // Excalidraw tells library items apart by element id and versionNonce. A
  // generator that drifts from its committed file hands everyone who already
  // has the shapes a second copy of each, so the bytes are held still here.
  const committed = readFileSync(erLibrary.OUT_PATH, "utf8");
  assert.equal(erLibrary.buildLibrary(committed), committed, "run: node scripts/build-er-library.mjs");
  for (const [name, text] of Object.entries(kanagawaLibrary.buildLibraries())) {
    assert.equal(
      text,
      readFileSync(join(kanagawaLibrary.OUT_DIR, name), "utf8"),
      `${name}: run node scripts/build-kanagawa-erd-library.mjs`,
    );
  }
});

check("every bundled library is one Excalidraw 0.18.1 can insert", () => {
  // Arrowheads and font ids as 0.18.1 defines them; restore quietly drops or
  // swaps anything else, so a shape would come out different from its design.
  const arrowheads = new Set([null, "arrow", "bar", "dot", "circle", "circle_outline", "triangle",
    "triangle_outline", "diamond", "diamond_outline", "crowfoot_one", "crowfoot_many", "crowfoot_one_or_many"]);
  const fonts = new Set([1, 2, 3, 5, 6, 7, 8, 9]);
  const dir = join(process.cwd(), "resources/libraries");
  const files = readdirSync(dir).filter((f) => f.endsWith(".excalidrawlib"));
  assert.ok(files.includes("kanagawa-erd-wave.excalidrawlib"));
  for (const file of files) {
    const lib = JSON.parse(readFileSync(join(dir, file), "utf8"));
    assert.equal(lib.type, "excalidrawlib", file);
    assert.equal(lib.version, 2, file);
    const itemIds = lib.libraryItems.map((item) => item.id);
    assert.equal(new Set(itemIds).size, itemIds.length, `${file}: item ids must be unique`);
    for (const item of lib.libraryItems) {
      const where = `${file} · ${item.name}`;
      assert.ok(item.elements.length > 0, `${where}: empty`);
      const ids = new Set(item.elements.map((e) => e.id));
      assert.equal(ids.size, item.elements.length, `${where}: element ids must be unique`);
      for (const e of item.elements) {
        for (const key of ["id", "type", "x", "y", "width", "height"]) {
          assert.ok(e[key] !== undefined, `${where}: ${e.id ?? "?"} has no ${key}`);
        }
        if (e.type === "text") assert.ok(fonts.has(e.fontFamily), `${where}: font ${e.fontFamily}`);
        if (e.type === "text" && e.containerId) {
          const container = item.elements.find((c) => c.id === e.containerId);
          assert.ok(container, `${where}: label bound to an element outside the item`);
          assert.ok(container.boundElements?.some((b) => b.id === e.id), `${where}: container does not list its label`);
        }
        if (e.type === "arrow") {
          assert.ok(arrowheads.has(e.startArrowhead) && arrowheads.has(e.endArrowhead), `${where}: arrowhead`);
          for (const b of [e.startBinding, e.endBinding]) {
            if (b) assert.ok(ids.has(b.elementId), `${where}: bound to an element outside the item`);
          }
        }
      }
      // A connector (an arrow and its label) is left ungrouped, so it can be
      // selected, reshaped and bound like an arrow drawn by hand.
      const connector = item.elements.every((e) => e.type === "arrow" || (e.type === "text" && e.containerId));
      if (connector) assert.ok(item.elements.every((e) => e.groupIds.length === 0), `${where}: connector is grouped`);
    }
  }
});

console.log(`\n${checks} checks passed`);
