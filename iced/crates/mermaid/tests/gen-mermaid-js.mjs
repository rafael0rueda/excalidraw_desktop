// Writes mermaid-js.json: what Mermaid (the version in
// node_modules, set up as Excalidraw does) makes of samples.json, for tests/mermaid_js.rs.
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
await fetch("/done", { method: "POST", body: JSON.stringify(out) });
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
    const json = JSON.stringify(JSON.parse(body), (_, v) => (typeof v === "number" ? +v.toFixed(4) : v), 1);
    await writeFile(here + "/mermaid-js.json", json + "\n");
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
