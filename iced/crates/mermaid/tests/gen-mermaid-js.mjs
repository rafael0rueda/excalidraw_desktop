// Writes mermaid-js.json, sequence-js.json and other-js.json: what Mermaid (the version in
// node_modules, set up as Excalidraw does) makes of samples.json,
// sequences.json and others.json, for the tests named like them.
// It needs a browser, to measure text. From the repository's root:
//
//   node iced/crates/mermaid/tests/gen-mermaid-js.mjs [chromium]
import { createServer } from "node:http";
import { readFile, writeFile } from "node:fs/promises";
import { spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, extname } from "node:path";

const here = "iced/crates/mermaid/tests";
const page = `<!DOCTYPE html><meta charset="utf-8">
<script type="importmap">{"imports":{
  "mermaid":"/node_modules/mermaid/dist/mermaid.esm.min.mjs"  }}</script>
<body><script type="module">
import mermaid from "mermaid";
import { encodeEntities } from "/node_modules/@excalidraw/mermaid-to-excalidraw/dist/utils.js";
import { MERMAID_CONFIG } from "/node_modules/@excalidraw/mermaid-to-excalidraw/dist/constants.js";
mermaid.initialize({ ...MERMAID_CONFIG, fontSize: "20px" });
const samples = await (await fetch("/${here}/samples.json")).json();
const out = {};
for (const [name, text] of Object.entries(samples)) {
  try {
    const { db } = await mermaid.mermaidAPI.getDiagramFromText(encodeEntities(text));
    const vertices = [...db.getVertices().values()].map((v) => ({ id: v.id, text: v.text, type: v.type ?? null, labelType: v.labelType, styles: v.styles, classes: v.classes }));
    const classes = Object.fromEntries([...db.getClasses().values()].map((c) => [c.id, c.styles]));
    const edges = db.getEdges().map((e) => ({ id: e.id, start: e.start, end: e.end, type: e.type, stroke: e.stroke, length: e.length, text: e.text, labelType: e.labelType }));
    const subgraphs = db.getSubGraphs().map((g) => ({ id: g.id, title: g.title, nodes: g.nodes, dir: g.dir ?? null }));
    const direction = db.getDirection();
    const { svg } = await mermaid.render("s", text);
    const div = document.body.appendChild(document.createElement("div"));
    div.innerHTML = svg;
    const root = div.querySelector("svg > g").getScreenCTM().inverse();
    const at = (el, x, y) => { const p = new DOMPoint(x, y).matrixTransform(root.multiply(el.getScreenCTM())); return [p.x, p.y]; };
    // Middle and size.
    const box = (el) => { const b = el.getBBox(); return [...at(el, b.x + b.width / 2, b.y + b.height / 2), b.width, b.height]; };
    const size = (e) => { const b = e?.querySelector("foreignObject")?.getBBox() ?? { width: 0, height: 0 }; return [b.width, b.height]; };
    for (const v of vertices) {
      const el = [...div.querySelectorAll(".node")].find((n) => n.id.match(/flowchart-(.*)-\\d+$/)?.[1] === v.id);
      if (el) v.box = box(el.querySelector(".label-container, .outer-path") ?? el);
    }
    for (const g of subgraphs) {
      const el = [...div.querySelectorAll(".cluster")].find((n) => n.id === "s-" + g.id || n.id === g.id);
      if (el) g.box = box(el.querySelector("rect")), g.label = size(el.querySelector(".cluster-label"));
    }
    for (const e of edges) {
      const el = [...div.querySelectorAll("path")].find((p) => p.getAttribute("data-id") === e.id);
      e.label = size([...div.querySelectorAll(".edgeLabel .label")].find((l) => l.getAttribute("data-id") === e.id));
      if (el) {
        e.points = JSON.parse(atob(el.getAttribute("data-points"))).map((p) => at(el, p.x, p.y));
        e.drawn = [...el.getAttribute("d").matchAll(/[ML]([-\\d.e]+),([-\\d.e]+)/g)].map((m) => at(el, +m[1], +m[2]));
      }
    }
    div.remove();
    out[name] = { text, direction, vertices, classes, edges, subgraphs };
  } catch (e) {
    out[name] = { text, error: String(e) };
  }
}
// Classes, entities and states.
mermaid.initialize({ ...MERMAID_CONFIG, fontSize: 16 });
const others = {};
// Some ids are counted on, or made at random, each time it is read.
const same = (id) => id.replace(/^(s-)?(classId-.*)-\\d+$/, "$2").replace(/\\bid-[a-z0-9]{6,}-\\d+/, "last");
for (const [name, text] of Object.entries(await (await fetch("/${here}/others.json")).json())) {
  try {
    const { db } = await mermaid.mermaidAPI.getDiagramFromText(encodeEntities(text));
    const data = db.getData();
    const { svg } = await mermaid.render("s", text);
    const div = document.body.appendChild(document.createElement("div"));
    div.innerHTML = svg;
    const root = div.querySelector("svg > g").getScreenCTM().inverse();
    const at = (el, x, y) => { const p = new DOMPoint(x, y).matrixTransform(root.multiply(el.getScreenCTM())); return [p.x, p.y]; };
    const box = (el) => { const b = el.getBBox(); return [...at(el, b.x + b.width / 2, b.y + b.height / 2), b.width, b.height]; };
    const size = (e) => { const b = e?.querySelector("foreignObject")?.getBBox() ?? { width: 0, height: 0 }; return [b.width, b.height]; };
    const nodes = data.nodes.map((n) => {
      const ids = [n.domId, n.id].filter(Boolean).flatMap((i) => [i, "s-" + i]);
      const el = [...div.querySelectorAll(".node, .cluster, .statediagram-cluster, .noteGroup, .note-cluster")].find((e) => ids.map(same).includes(same(e.id)));
      const o = { id: n.id, shape: n.shape, label: n.shape === "classBox" ? n.text : n.label, group: !!n.isGroup, parent: n.parentId ?? null, dir: n.dir ?? null, description: n.description, annotations: n.annotations, members: n.members?.map((m) => m.getDisplayDetails()), methods: n.methods?.map((m) => m.getDisplayDetails()), attributes: n.attributes };
      if (el) {
        o.box = box(n.isGroup ? el.querySelector("rect") : el.querySelector(".label-container, .outer-path, .basic") ?? el);
        if (n.isGroup) o.size = size(el.querySelector(".cluster-label"));
      }
      return o;
    });
    const edges = data.edges.map((e) => {
      const o = { start: e.start, end: e.end, from: e.arrowTypeStart, to: e.arrowTypeEnd, pattern: e.pattern, label: e.label, near: e.startLabelRight, far: e.endLabelLeft };
      const el = [...div.querySelectorAll("path")].find((p) => p.getAttribute("data-id") === e.id);
      o.size = size([...div.querySelectorAll(".edgeLabel .label")].find((l) => l.getAttribute("data-id") === e.id));
      if (el) {
        o.points = JSON.parse(atob(el.getAttribute("data-points"))).map((p) => at(el, p.x, p.y));
        o.drawn = [...el.getAttribute("d").matchAll(/[ML]([-\\d.e]+),([-\\d.e]+)/g)].map((m) => at(el, +m[1], +m[2]));
      }
      return o;
    });
    div.remove();
    others[name] = { text, direction: data.direction, nodes, edges };
  } catch (e) {
    others[name] = { text, error: String(e.stack) };
  }
}
// Here a text's size is what it is said to be, so that the tests can too.
const real = SVGElement.prototype.getBBox ?? SVGGraphicsElement.prototype.getBBox;
SVGTextElement.prototype.getBBox = function () {
  const n = [...this.textContent].length;
  const b = real.call(this);
  return { x: b.x, y: b.y, width: n * 4, height: n ? 20 : 0 };
};
mermaid.initialize({ ...MERMAID_CONFIG, fontSize: 16 });
const sequences = {};
for (const [name, text] of Object.entries(await (await fetch("/${here}/sequences.json")).json())) {
  try {
    const { db } = await mermaid.mermaidAPI.getDiagramFromText(encodeEntities(text));
    const actors = [...db.getActors().values()].map((a) => ({ id: a.name, text: a.description, type: a.type }));
    const messages = db.getMessages().map((m) => ({ type: m.type, from: m.from, to: m.to, text: m.message }));
    const { svg } = await mermaid.render("s", text);
    const div = document.body.appendChild(document.createElement("div"));
    div.innerHTML = svg;
    const of = (el, ...names) => names.map((n) => +el.getAttribute(n));
    const all = (q) => [...div.querySelectorAll(q)];
    const rects = (q) => all(q).map((r) => of(r, "x", "y", "width", "height"));
    for (const a of actors) {
      const line = all(".actor-line").find((l) => l.getAttribute("name") === a.id);
      a.line = of(line, "x1", "y1", "y2");
      const [top] = all("rect.actor-top").filter((r) => r.getAttribute("name") === a.id);
      if (top) a.top = of(top, "x", "y", "width", "height");
    }
    sequences[name] = {
      text, actors, messages,
      lines: all('[class^="messageLine"]').map((l) => (l.tagName === "line" ? of(l, "x1", "y1", "x2", "y2") : [...l.getAttribute("d").matchAll(/-?[\\d.]+/g)].map((m) => +m[0]))),
      numbers: all(".sequenceNumber").map((t) => t.textContent),
      notes: rects(".note"),
      bars: rects('[class^="activation"]'),
      // Four sides each, then the lines between its parts.
      frames: all(".loopLine").map((l) => of(l, "x1", "y1", "x2", "y2")),
      behind: rects("svg > rect.rect"),
      boxes: rects("g > rect.rect"),
    };
    div.remove();
  } catch (e) {
    sequences[name] = { text, error: String(e) };
  }
}
await fetch("/done", { method: "POST", body: JSON.stringify({ "mermaid-js": out, "sequence-js": sequences, "other-js": others }) });
</script>`;

const types = { ".js": "text/javascript", ".mjs": "text/javascript", ".json": "application/json" };
const profile = mkdtempSync(join(tmpdir(), "mermaid-js-"));
let browser;
const server = createServer(async (req, res) => {
  if (req.url === "/done") {
    let body = "";
    for await (const c of req) body += c;
    res.end();
    // Rounded: the last bits differ from one machine to another.
    for (const [name, all] of Object.entries(JSON.parse(body))) {
      const json = JSON.stringify(all, (_, v) => (typeof v === "number" ? +v.toFixed(4) : v), 1);
      await writeFile(`${here}/${name}.json`, json + "\n");
    }
    browser.kill();
    server.close();
    process.exit(0);
  }
  try {
    if (req.url === "/") return res.setHeader("content-type", "text/html"), res.end(page);
    const path = decodeURIComponent(req.url.split("?")[0]).replaceAll("..", "");
    const body = await readFile("." + path);
    res.setHeader("content-type", types[extname(path)] ?? "application/octet-stream");
    res.end(body);
  } catch {
    res.statusCode = 404;
    res.end();
  }
});
server.listen(0, "127.0.0.1", () => {
  browser = spawn(process.argv[2] ?? "chromium-browser", ["--headless", "--disable-gpu", "--user-data-dir=" + profile, "--enable-logging=stderr", `http://127.0.0.1:${server.address().port}/`], { stdio: ["ignore", "ignore", "pipe"] });
  browser.stderr.on("data", (d) => /CONSOLE/.test(d) && process.stderr.write(d));
});
setTimeout(() => (console.error("timed out"), browser?.kill(), process.exit(1)), 30000);
