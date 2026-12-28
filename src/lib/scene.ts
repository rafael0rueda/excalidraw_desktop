import { hashElementsVersion, serializeAsJSON, loadFromBlob } from "@excalidraw/excalidraw";
import type { AppState, ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import type { ExcalidrawElement } from "@excalidraw/excalidraw/element/types";
import { embeddedFiles } from "./documentState";
import type { TabView } from "./tabs";

/**
 * A mark that moves whenever any element changes, which is what the unsaved
 * dot compares against the mark taken at save time.
 *
 * Not `getSceneVersion`: that is a plain *sum* of element versions, and edits
 * can cancel out in a sum. Delete an element at version 2, then change two
 * others once each, and the sum is back where it was at save time. The tab
 * would then show as saved and be closed without a prompt (review 2026-11-04,
 * FE-1). `hashElementsVersion` hashes `versionNonce`, which Excalidraw
 * re-randomises on every bump and `restoreElement` keeps through a load. Its
 * result is never negative, so the `NEVER_SAVED`/`UNPARSED` sentinels still
 * match nothing.
 */
export function sceneVersion(elements: readonly ExcalidrawElement[]): number {
  return hashElementsVersion(elements);
}

/**
 * The mark of a drawing with nothing in it. Not 0: the hash starts from a seed,
 * so a new tab whose saved mark was 0 counted as changed before anything was
 * drawn in it, and closing or quitting asked about an empty drawing.
 */
export const EMPTY_VERSION = sceneVersion([]);

export function serializeScene(api: ExcalidrawImperativeAPI): string {
  // The same filter `parseScene` applies on the way in. Pasting is a way in
  // that bypasses it (review 2026-11-04, SEC-1), so it is applied on every
  // way out too: Save, Save As and the session snapshot all come through here.
  return serializeAsJSON(
    api.getSceneElements(),
    api.getAppState(),
    embeddedFiles(api.getFiles()),
    "local",
  );
}

/**
 * A drawing with nothing in it, in the same format as everything else a tab
 * holds. `appState` carries the theme's defaults so a new tab starts painted.
 */
export function emptyScene(appState: Partial<AppState>): string {
  return serializeAsJSON([], appState, {}, "local");
}

/**
 * The viewport, which `.excalidraw` JSON deliberately does not carry: scroll and
 * zoom are flagged `export: false`, so a tab has to remember its own.
 */
export function currentView(api: ExcalidrawImperativeAPI): TabView {
  const { scrollX, scrollY, zoom } = api.getAppState();
  return { scrollX, scrollY, zoom: zoom.value };
}

/** Parses `.excalidraw` JSON text back into a scene Excalidraw can consume. */
export async function parseScene(text: string) {
  const blob = new Blob([text], { type: "application/json" });
  const scene = await loadFromBlob(blob, null, null);
  return { ...scene, files: embeddedFiles(scene.files) };
}
