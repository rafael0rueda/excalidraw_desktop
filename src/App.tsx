import { useCallback, useEffect, useRef, useState } from "react";
import { Excalidraw } from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI, ExcalidrawProps } from "@excalidraw/excalidraw/types";
import { getCurrentWindow } from "@tauri-apps/api/window";
import TabBar from "./components/TabBar";
import ThemeEditor from "./components/ThemeEditor";
import { useDocument } from "./lib/document";
import {
  buildMenu,
  updateTabMarks,
  type ExportMenu,
  type MenuHandlers,
  type TabsMenu,
  type ThemeMenu,
} from "./lib/menu";
import { useTheme } from "./theme/useTheme";
import { copyToClipboard, exportPng, exportSvg } from "./lib/exportActions";
import type { ExportOptions } from "./lib/exports";
import { useExportPreferences } from "./lib/exportPreferences";
import { addErShapes, addKanagawaErdShapes, usePersistentLibrary } from "./lib/library";
import { openLink } from "./lib/links";
import { shortcutAction, shortcutKey, type ShortcutAction } from "./lib/shortcuts";

/**
 * Gives the keyboard back to the drawing. Excalidraw hears keys only while its
 * container has the focus, and a click on the tab bar takes that away: Ctrl+Z
 * and the tool letters then did nothing until the canvas was clicked.
 */
function focusCanvas() {
  document.querySelector<HTMLElement>(".excalidraw-container")?.focus({ preventScroll: true });
}

export default function App() {
  const [api, setApi] = useState<ExcalidrawImperativeAPI | null>(null);
  const [editingTheme, setEditingTheme] = useState(false);
  const theme = useTheme(api);
  const { state, actions } = useDocument(api, {
    viewBackgroundColor: theme.active.colors.canvas,
    currentItemStrokeColor: theme.active.colors.stroke,
    currentItemBackgroundColor: theme.active.colors.fill,
  });
  const exportPrefs = useExportPreferences();
  usePersistentLibrary(api);

  // The window starts hidden (`visible: false` in tauri.conf.json) and is shown
  // once the theme has been read and painted, so a dark theme does not open as
  // a white flash. lib.rs shows it anyway if this never runs.
  useEffect(() => {
    if (api && theme.ready) void getCurrentWindow().show().catch(() => {});
  }, [api, theme.ready]);

  // Read when an export runs rather than captured when the menu was built: a
  // tab switch changes the active path without rebuilding the menu.
  const activePath = useRef(state.path);
  activePath.current = state.path;
  const preferences = useRef(exportPrefs.preferences);
  preferences.current = exportPrefs.preferences;
  const exportOptions = (): ExportOptions => ({
    scale: preferences.current.scale,
    transparent: preferences.current.transparent,
    embedScene: preferences.current.embed_scene,
  });

  /**
   * One file operation at a time. Every handler below can raise a native
   * dialog, and a second Ctrl+S or Export while the first is still up stacked
   * a second dialog over it — two pickers then racing to set one tab's path.
   * Closing and quitting are not routed through here: they have guards of
   * their own (`prompting`, `quitting`), and the save a close prompt runs goes
   * straight to `actions`, so it never waits on this one.
   */
  const busy = useRef(false);
  const once = useCallback((run: () => Promise<unknown>) => {
    if (busy.current) return;
    busy.current = true;
    void run().finally(() => {
      busy.current = false;
    });
  }, []);

  const handlers: MenuHandlers = {
    newTab: () => void actions.newTab(),
    closeTab: () => void actions.closeTab(),
    open: () => once(() => actions.openDrawing()),
    openRecent: (path) => once(() => actions.openDrawing(path)),
    save: () => once(() => actions.save()),
    saveAs: () => once(() => actions.saveAs()),
    exportPng: () => api && once(() => exportPng(api, activePath.current, exportOptions())),
    exportPngSelection: () =>
      api &&
      once(() => exportPng(api, activePath.current, { ...exportOptions(), selectionOnly: true })),
    exportSvg: () => api && once(() => exportSvg(api, activePath.current, exportOptions())),
    copyImage: () => api && once(() => copyToClipboard(api, exportOptions())),
    addErShapes: () => api && void addErShapes(api),
    addKanagawaErdShapes: (variant) => api && void addKanagawaErdShapes(api, variant),
    quit: () => void closeWindow(),
  };

  const themeMenu: ThemeMenu = {
    themes: theme.themes,
    selection: theme.selection,
    systemLabel: `${theme.systemPair.light?.name ?? "—"} / ${theme.systemPair.dark?.name ?? "—"}`,
    select: theme.select,
    reload: () => void theme.reload(),
    edit: () => setEditingTheme(true),
  };

  const tabsMenu: TabsMenu = {
    tabs: state.tabs,
    activeId: state.activeId,
    select: (id) => void actions.selectTab(id),
    next: () => void actions.selectRelative(1),
    previous: () => void actions.selectRelative(-1),
  };

  const exportMenu: ExportMenu = {
    scale: exportPrefs.preferences.scale,
    transparent: exportPrefs.preferences.transparent,
    embedScene: exportPrefs.preferences.embed_scene,
    setScale: (scale) => exportPrefs.update({ scale }),
    setTransparent: (transparent) => exportPrefs.update({ transparent }),
    setEmbedScene: (embed_scene) => exportPrefs.update({ embed_scene }),
  };

  // Kept to one identity: Excalidraw compares its props shallowly, and a new
  // function here on every render of ours re-rendered it and had it report a
  // change each time — a tab switch included, before the new scene was up.
  const onLinkOpen = useCallback<NonNullable<ExcalidrawProps["onLinkOpen"]>>(
    (element, event) => {
      // Followed by us rather than in the webview; see `openLink`.
      event.preventDefault();
      if (api && element.link) openLink(api, element.link);
    },
    [api],
  );

  // One quit at a time: Ctrl+Q again, or the window's X while the first quit's
  // prompt is still up, would otherwise run a second one alongside it.
  const quitting = useRef(false);
  const closeWindow = useCallback(async () => {
    if (quitting.current) return;
    quitting.current = true;
    try {
      if (!(await actions.confirmDiscard())) return;
      await actions.endSession();
      try {
        await getCurrentWindow().destroy();
      } catch (err) {
        // Still open, then: without this autosave stayed off for the rest of
        // the run and the session file went on saying the exit was clean.
        actions.resumeSession();
        throw err;
      }
    } finally {
      quitting.current = false;
    }
  }, [actions]);

  // Rebuild the native menu when an item has to appear, go, be renamed or be
  // checked: a tab opened, closed or saved under a new name, the themes, or
  // the export choices changing.
  const tabShape = state.tabs.map((tab) => `${tab.id}:${tab.path ?? ""}`).join("\n");
  useEffect(() => {
    if (!api) return;
    void buildMenu(handlers, themeMenu, tabsMenu, exportMenu);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [
    api,
    tabShape,
    theme.selection,
    theme.themes,
    theme.systemPair.light?.id,
    theme.systemPair.dark?.id,
    exportPrefs.preferences,
  ]);

  // Unsaved marks and the active tab change far more often, and are updated in place.
  const tabMarks = `${state.activeId}:${state.tabs.map((tab) => (tab.dirty ? "1" : "0")).join("")}`;
  useEffect(() => {
    if (!api) return;
    void updateTabMarks(tabsMenu);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [api, tabMarks]);

  // Guard the window-manager close button (menu Quit routes here too).
  useEffect(() => {
    const pending = getCurrentWindow().onCloseRequested((event) => {
      event.preventDefault();
      void closeWindow();
    });
    return () => {
      void pending.then((unlisten) => unlisten());
    };
  }, [closeWindow]);

  // Read through a ref, so the listener below is added once rather than on every render.
  const keys = useRef({ handlers, actions, tabs: state.tabs });
  keys.current = { handlers, actions, tabs: state.tabs };

  // Excalidraw captures many keystrokes on the canvas, so mirror the menu
  // accelerators at the window level to keep them dependable.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey) return;
      // The editor's own inputs handle their keystrokes; the menu accelerators
      // would otherwise fire while the user is typing a colour.
      if ((e.target as HTMLElement | null)?.closest(".theme-editor")) return;
      const { handlers, actions, tabs } = keys.current;
      const key = shortcutKey(e.key, e.code);
      const shift = e.shiftKey;
      const fire = (fn: () => void) => {
        e.preventDefault();
        e.stopPropagation();
        fn();
      };
      const run: Record<ShortcutAction, () => void> = {
        newTab: handlers.newTab,
        closeTab: handlers.closeTab,
        nextTab: () => void actions.selectRelative(1),
        previousTab: () => void actions.selectRelative(-1),
        open: handlers.open,
        save: handlers.save,
        saveAs: handlers.saveAs,
        exportPng: handlers.exportPng,
        copyImage: handlers.copyImage,
        editTheme: () => setEditingTheme(true),
        quit: handlers.quit,
      };
      const action = shortcutAction(key, shift);
      if (action) fire(run[action]);
      else if (/^[1-9]$/.test(key) && !shift) {
        const tab = tabs[Number(key) - 1];
        if (tab) fire(() => void actions.selectTab(tab.id));
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  return (
    <div style={{ height: "100vh", width: "100vw", display: "flex", flexDirection: "column" }}>
      <TabBar
        tabs={state.tabs}
        activeId={state.activeId}
        theme={theme.active}
        onSelect={(id) => void actions.selectTab(id).finally(focusCanvas)}
        onClose={(id) => void actions.closeTab(id).finally(focusCanvas)}
        onNew={() => void actions.newTab().finally(focusCanvas)}
      />
      {/* minHeight lets the canvas shrink inside the column rather than
          overflowing it, which is what a flex item does by default. */}
      <div style={{ flex: 1, minHeight: 0, position: "relative" }}>
        <Excalidraw
          excalidrawAPI={setApi}
          // Always "light": Excalidraw's dark mode inverts the canvas, so dark
          // themes are built from dark colours on the light base instead.
          theme="light"
          onChange={actions.onSceneChange}
          // No drawing gets to put a web page inside the app. The CSP already
          // blocks the frame's load, which left an empty box; refusing here
          // draws Excalidraw's own placeholder naming the URL instead, and its
          // link still opens in the browser through `onLinkOpen`.
          validateEmbeddable={false}
          onLinkOpen={onLinkOpen}
          UIOptions={{
            canvasActions: {
              loadScene: false,
              saveToActiveFile: false,
              export: false,
              saveAsImage: false,
              // Excalidraw's own dark mode inverts the canvas, which is the
              // one thing every theme here is built to avoid.
              toggleTheme: false,
              clearCanvas: true,
              changeViewBackgroundColor: true,
            },
          }}
        />
      </div>
      {editingTheme && <ThemeEditor theme={theme} onClose={() => setEditingTheme(false)} />}
    </div>
  );
}
