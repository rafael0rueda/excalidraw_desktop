# Project state & how to resume

Last updated: 2026-12-28

## The Iced app (`iced/`, started 2026-11-11)

A native Iced rewrite, planned and tracked in `docs/iced-port/PLAN.md`.
**On `main` since 2026-12-28** (PR #11, from the branch `iced-port`). **Decided
2026-12-28 (Rafa): it replaces the Tauri app.** Phase 14, the switch, is on the
branch `iced-phase-14`: from 0.6.0 the package `excalidraw-desktop` is the Iced
app. `src/`, `src-tauri/` and the frontend's build files are deleted (Rafa's
decision, 2026-12-28); they are at the tag `v0.5.7`, and the sections below about
them are history. npm is left for the fonts, the scripts, the test references
and the WebKitGTK benchmark page.
Phase 0 moved the disk logic (`store`, `scope`, `files`, `recent`, `session`,
`settings`, `library`) into `iced/crates/core`, which `src-tauri` now depends
on; `src-tauri/src` keeps only thin `#[tauri::command]` wrappers.
Phase 1 (viewer + go/no-go gate) is done: **GO**, numbers in the plan.
Phase 2 (editing: draw, select, transform, undo, clipboard, save) is done.
Phase 3 (fonts, text, labels, arrow bindings, line editor) is done.
Phase 4 (tabs, open/save/save as, recent, unsaved guard, autosave and crash
recovery, CLI args, single instance) is done; it keeps its own config dir,
`~/.config/excalidraw-desktop-iced`.
Phase 5 (themes: ten presets, user themes, theme editor, follow system) is
done.
Phase 6 (Export menu: PNG, SVG, copy image, embedded drawing; the Library
panel with the ER and Kanagawa ERD sets, `.excalidrawlib` import/export) is
done.
Phase 7 (packaging: `iced/packaging/package.sh` builds an .rpm and a .deb in
a Debian 12 container, glibc floor 2.35, beside the Tauri package) is done.
Phase 8 (parity review) is done: everything the README lists around the
editor is there apart from a few shortcuts, links and window geometry, but the
editor is short of Excalidraw's, with no properties panel above all. The
benchmarks still clear the gate. Recommended: keep both, add phases 9–11
(properties panel, rest of the editor, desktop parity). Decided 2026-11-13:
keep both, do phases 9–11.
Phase 9 (the properties panel, toolbar icons) is done.
Phase 10 (images, eraser, links, arrange, right-click menu, zoom, grid,
frames, elbow arrows) is done.
Phase 11 (shortcuts on every layout, Ctrl+T and Ctrl+PageUp/Down, the
window size remembered, library items dragged onto the drawing, fuzzing,
cargo-deny) is done, except some by-hand checks. Checked on 2026-12-28 by
driving the 0.5.5 package's binary in a headless mutter (its RemoteDesktop and
ScreenCast interfaces, a stand-in settings portal): live light/dark switching,
dead keys (Spanish layout), library drag and cell hover, the remembered window
size. That found the caret in the text box never drawn (iced draws it in the
text's colour, which was transparent); fixed after 0.5.5. The installed RPM shows in
the launcher with its icon (Rafa, 2026-12-28). Not confirmed on the desktop:
IME (ibus), opening a drawing from the file manager, and the window size under
niri. The caret fix is merged (PR #16).
**The second parity review is done** (2026-12-28, end of
`docs/iced-port/PLAN.md`): close, not at parity.
**Phase 12 (everyday gestures) is done** (2026-12-28, branch `iced-phase-12`,
after PR #17, merged): lines by clicking, Alt+drag, entering groups, Ctrl+arrow
flowcharts, text in and out of shapes, the caret on centred text, the shortcut
list. It also fixes a crash on selecting a rounded line of three points, which
the 0.5.5 Iced package has. What still differs is at the end of the plan.
**Phase 13 (the rest of the tools) is done** (2026-12-28, branch
`iced-phase-13`): text wrapped by its side, cropping, snapping (Alt+S), search
(Ctrl+F), elbow arrow segments and ends, copy as SVG. Compared with the Tauri
app gesture by gesture; results at the end of the plan.
**Phase 14 (replacing the Tauri app) is done** (2026-12-28, branch
`iced-phase-14`): the first start copies the Tauri app's settings, themes,
library, recent files and open drawings (`core/src/import.rs`, once, marked by
`imported.json`; the old directory is only read); the package, binary, launcher
entry and MIME file are `excalidraw-desktop`'s; README and CI are the Iced
app's. The config directory stays `~/.config/excalidraw-desktop-iced`. A
version of 0.6.0 or later is needed for the package to upgrade the Tauri one:
`VERSION=0.6.0~rc1 iced/packaging/package.sh` makes one to try.
Fuzzing: `FUZZ_ROUNDS=20000 cargo test --release -p export --test
fuzz_smoke` (stable), or `iced/fuzz` with cargo-fuzz (nightly). Neither
nightly, cargo-fuzz nor cargo-deny is on this machine; they run in the
podman `rust:1-bookworm` container with the `excalidraw-cargo-home` volume.
Review 2026-11-15 of the branch (`docs/reviews/2026-11-15-iced-port.md`,
IR-1..IR-12) is fixed. IR-4 and IR-10 (library drag, cell hover) were
checked in the driven app on 2026-12-28.
Review 2026-12-28 (`docs/reviews/2026-12-28-iced-port.md`, IS-1..IS-10) is
fixed. IS-2 and IS-10 (a drag let go over a button, quick pen strokes) were
checked by hand on 2026-12-28, as were the file dialogs with `rfd` 0.17.2
(held below 0.18, which needs Rust 1.92).
**Phase 15 (the missing extras) is done** (2026-12-28, PR #25, released as
0.7.0): view and zen modes, resetting the canvas, the frame actions, the
eyedropper, selecting several library items, Alt+arrow between joined shapes.
What differs and what is still missing is at the end of the plan.
**Phase 16 (the command palette and the laser pointer) is done** (2026-12-29,
PR #26, released as 0.8.0): Ctrl+/ or Ctrl+Shift+P, and K.
**Phase 17 (stats: exact sizes and positions) is done** (2026-12-29, branch
`iced-phase-17`): Alt+/. Tried by Rafa as 0.9.0~rc1.
PR #27.
**Phase 18 (spreadsheet cells pasted as a bar or line chart) is done** (2026-12-29,
branch `iced-phase-18`). Tried by Rafa as 0.9.0~rc2;
both are released as **0.8.1** (Rafa's choice of number).
**Phase 19 (Mermaid flowcharts pasted as shapes) is done** (2026-12-29, branch
`iced-phase-19`). Tried by Rafa as 0.9.0~rc3; released as **0.9.0**. No JavaScript: `iced/crates/mermaid` reads
the text and is a port of dagre; `editor/src/diagram.rs` makes the shapes.
`node iced/crates/mermaid/tests/gen-mermaid-js.mjs` makes its reference again.
After 0.9.0, branch `iced-missing-glyphs`: emoji and symbols the drawing fonts
lack are drawn (`app/src/glyphs.rs`, `export/src/painter.rs`). Tried by Rafa as
0.9.1~rc1; released as **0.9.1**.
**Phase 20 (Mermaid sequence, class, entity and state diagrams, and emoji in the
app's labels) is done** (2026-12-29, branch `iced-phase-20`). Tried by Rafa as
0.10.0~rc1; released as **0.9.2** (Rafa's choice of number). `mermaid/src/{sequence,class,er,state}.rs` read them; all but sequences are
a `Chart`, laid out as flowcharts are. `editor/src/{sequence,inside}.rs` draw
what flowcharts do not have. Also: every CSS colour name is read, arrows with a
label are no longer drawn under filled shapes, and outline arrowheads are filled
with the theme's canvas.
Mermaid's other diagrams (mindmap, Gantt, pie and so on) are pasted as text, and the
status line says so (branch `iced-mermaid-kinds`, released as **0.9.3**); Rafa does not need
them. Messages were hidden under the properties panel: branch `iced-toasts` shows them
in a box at the bottom for 8 seconds, as Excalidraw's toasts. Tried by Rafa as
0.9.4~rc1; released as **0.9.4**. Excalidraw has no shapes for them either: it inserts them as a picture.

## Decisions already made (do not re-litigate)

Those about Tauri, WebKitGTK and its packages are the old app's.

- **Tauri v2, not Electron.** Chosen after empirically testing Excalidraw 0.18.1
  inside WebKitGTK 2.52.5 (the engine Tauri embeds). See "Engine findings".
- **Packaging: RPM and deb** via `tauri build`, plus `.desktop` entry and
  `.excalidraw` MIME association (phase 8). Supported on **Fedora 44** only: a
  package built here needs that machine's glibc or newer (decided 2026-10-07).
- **The theme owns the canvas colour.** "Reset the canvas" stays, and the theme
  is re-applied after it (decided 2026-10-07).
- **Theming: full editor + presets** (phases 5–6), themes as JSON in
  `~/.config/excalidraw-desktop/themes/`.
- Excalidraw pinned to **0.18.1**. Do not bump without re-running the engine test.

## Phase status

| # | Phase | Status |
|---|---|---|
| 1 | Foundation — Tauri+React+Excalidraw, offline fonts, window state | **Done** |
| 2 | Files — open/save/save-as, recent, dirty guard, CLI arg | **Done** |
| 3 | Export — PNG, SVG, clipboard | **Done** |
| 4 | Autosave + session restore | **Done** |
| 5 | Theme engine + presets | **Done** |
| 6 | Theme editor UI | **Done** |
| 7 | Tabs / multiple drawings | **Done** (switching checked by hand on 0.5.1) |
| 8 | RPM + .desktop + MIME association | **Done** (installed and launched on this machine) |

## Engine findings (verified by experiment, keep these)

Tested by rendering a real Excalidraw bundle in WebKitGTK 2.52.5 via the
`webkit2gtk-4.1` GObject typelib and screenshotting the result.

1. **WebKitGTK renders Excalidraw correctly.** Fonts (incl. CJK), rough.js
   strokes, hachure/cross-hatch fills, dark UI chrome, PNG export (34 KB blob),
   SVG export with embedded `@font-face`. 20k stroked béziers in 4 ms.
2. **`showOpenFilePicker` is absent** in WebKitGTK (present in Chromium).
   Irrelevant — we use native GTK dialogs via `tauri-plugin-dialog`.
3. **`navigator.clipboard.write()` is gated behind user activation** in
   WebKitGTK. This is why `clipboard.rs` copies images through the **GTK
   clipboard on the main thread**, not the web API.

## Theming findings — the basis of phase 5

Both were verified by experiment and both apply to Electron too; they are
Excalidraw quirks, not engine quirks.

1. **Custom dark themes must use `theme="light"` as the base.**
   Excalidraw's dark mode applies an *invert filter* to the canvas. Setting
   `theme="dark"` with a dark `viewBackgroundColor` (`#2e3440`) produced a
   **light grey-blue canvas** — the filter inverted it. Using `theme="light"`
   with genuinely dark colours gives a correct dark theme with no inversion.

2. **A `<style>` sheet cannot override Excalidraw's CSS custom properties.**
   `:root, .excalidraw { --island-bg-color: ... }` loses on specificity; the
   computed value stayed Excalidraw's own `#232329`. **Fix:** set the custom
   properties as *inline styles with `!important`* on the `.excalidraw` root
   element:

   ```ts
   const root = document.querySelector(".excalidraw") as HTMLElement;
   root.style.setProperty("--island-bg-color", "#3b4252", "important");
   ```

   Verified working — computed value read back `#3b4252` and a full Nord theme
   rendered correctly.

The variables that matter: `--color-primary`, `--color-primary-darker`,
`--color-primary-darkest`, `--color-primary-light`, `--island-bg-color`,
`--default-bg-color`, `--text-primary-color`, `--icon-fill-color`,
`--button-hover-bg`, `--default-border-color`, `--popup-bg-color`,
`--popup-text-color`, `--sidebar-bg-color`, `--sidebar-border-color`,
`--input-bg-color`, `--input-border-color`, `--color-on-surface`,
`--color-surface-low`, `--color-surface-mid`, `--color-surface-high`,
`--color-surface-primary-container`, `--select-highlight-color`,
`--focus-highlight-color`.

## Theme engine (phase 5, built)

**Schema.** Ten colours, deliberately hand-authorable — anything requiring a
look-up in Excalidraw's stylesheet is derived instead of asked for:

```jsonc
{ "id": "my-theme", "name": "My Theme", "dark": true,
  "colors": {
    "canvas": "#1F1F28", "surface": "#2A2A37", "surfaceAlt": "#363646",
    "text": "#DCD7BA", "textMuted": "#727169",
    "accent": "#7E9CD8", "accentText": "#1F1F28", "danger": "#E82424",
    "stroke": "#DCD7BA", "fill": "transparent" } }
```

`src/theme/variables.ts` expands that into 64 CSS custom properties. It sets
**base** variables wherever it can, because Excalidraw derives many properties
with `var()` (`--text-primary-color: var(--color-on-surface)`,
`--popup-bg-color: var(--island-bg-color)`, `--button-hover-bg:
var(--color-surface-high)`), and those resolve against the computed value on the
element — so overriding the base carries the whole chain.

**Shipped presets:** Light, Dark, Nord, Dracula, Gruvbox Dark, Solarized
Light/Dark, Catppuccin Mocha, Kanagawa Wave, Kanagawa Lotus. Kanagawa hexes come
straight from `~/.local/share/nvim/lazy/kanagawa.nvim/lua/kanagawa/colors.lua`
with surfaces mapped as that theme maps its own (`bg` / `bg_p1` / `bg_p2`) —
not eyeballed. Wave/Lotus is the pair this machine's desktop already uses.

**User themes:** `~/.config/excalidraw-desktop/themes/*.json`, read at startup
and on View → Theme → Reload user themes. A user theme reusing a preset's `id`
replaces it in place. Invalid files are skipped with a named reason on reload,
and silently at startup — a broken file should not greet the user with a dialog.

**Settings:** `~/.config/excalidraw-desktop/settings.json` —
`{ theme, light_theme, dark_theme }`. `theme` is a theme id or `"system"`;
`"system"` reads the desktop's `color-scheme` from the settings portal, with
`gsettings` as the fallback, and picks from the pair.
The pair is editable from the editor panel (phase 6) as well as in the file.
Re-checked on window focus, so a desktop-wide light/dark flip follows.

### The GTK chrome (added 2026-08-29)

The menu bar and the menus that drop out of it are GTK widgets, not part of the
page, so they kept the desktop's widget theme — a white strip above a dark
canvas. `src-tauri/src/chrome.rs` paints them with a `gtk::CssProvider` on the
default screen at `STYLE_PROVIDER_PRIORITY_APPLICATION` (600), which outranks
the widget theme's own provider (200). `applyTheme` calls it, so a preview in
the editor carries the menu bar with it.

- The provider is held in a **thread-local** on the GTK main thread, not in
  Tauri state: GTK types are `!Send`, and keeping it is what lets an update
  reload the same provider instead of stacking another one on the screen.
- Colours are **validated in Rust** before they reach the stylesheet
  (`css_color`): a theme is a local file the user wrote, but a value out of a
  file should not be able to write CSS rules.
- `:backdrop` is spelled out, or the widget theme greys the bar out whenever the
  window loses focus.
- The same rules target `menu`, which is also what WebKit puts up for a
  `<select>` — so the theme editor's dropdowns should follow too.

### Two things Excalidraw 0.18.1 will not let us theme

Both verified by reading the shipped bundle, not guessed:

0. **The swatch row cannot be themed, and inverting it is a trap.** The web
   app's dark mode shows light grey for the *same* stored `#1e1e1e`, via
   `--theme-filter: invert(93%) hue-rotate(180deg)`. That variable is settable
   and is applied to `.color-picker__button`, `.color-picker-swatch`,
   `.color-picker-label-swatch` and the eye-dropper — while the canvas filter is
   gated on the `.excalidraw.theme--dark canvas` *selector*, not the variable.
   So setting it would invert the swatches without inverting the canvas: every
   swatch would then display the opposite of what it draws. We keep it `none`
   and default to a genuinely light stroke instead, so what you see is what is
   stored. The cost is that the five fixed top picks stay literal — the first
   one is black.
1. **Grid colour.** Hardcoded as `{Bold:"#dddddd", Regular:"#e5e5e5"}` in a
   module-private object in `chunk-K2UTITRG.js`, read at draw time. Not in
   `appState` (which has only `gridSize`, `gridStep`, `gridModeEnabled`) and not
   a CSS variable. Unreachable, so the schema deliberately has no `grid` key.
2. **The colour-picker palette.** `UIOptions` exposes only
   `dockedSidebarBreakpoint`, `canvasActions`, `tools.image` and a deprecated
   `welcomeScreen`. No palette hook, so the schema has no `palette` key either.

Dead configuration is worse than a missing feature; if a later Excalidraw
exposes either, add the key then.

### Behaviour decisions

- The theme owns the canvas background and the default element colours, and
  they are merged into the *same* `updateScene` call that replaces a scene
  (`ThemedDefaults` in `document.ts`). Doing it afterwards does not work:
  Excalidraw commits a replaced scene on its own render pass, which lands after
  ours, so a repaint scheduled from an effect is silently overwritten. This was
  observed, not theorised — an element drawn 28 s after a restart still came out
  `#1e1e1e`.
- `currentItemStrokeColor` is flagged `export: false`, so it is never stored in
  a `.excalidraw` file; `loadFromBlob` fills it with Excalidraw's own `#1e1e1e`.
  Every scene load therefore has to re-assert the theme's stroke, or dark themes
  draw invisible black.
- **`api.getAppState()` does not reflect your own `updateScene` yet.** Probed
  directly: a mark taken immediately after `updateScene` still reported the old
  `#1e1e1e` / `#ffffff`, while a sample 100 ms later reported the theme's
  values. Any read-then-write of appState that spans a render boundary loses.
  Verified by writing samples to `/tmp` from the running app — the only way to
  observe this, since the webview console is not forwarded to `tauri dev`.
- Switching theme retints the *default* stroke/fill for new elements only while
  they still match the outgoing theme. A colour the user picked is theirs.
- Existing elements are never recoloured.

## Theme editor (phase 6, built)

`components/ThemeEditor.tsx` — a fixed side panel opened from **View → Theme →
Customise themes…** or `Ctrl+,`. Edits the ten colours with a live preview,
and holds the appearance controls (what the app uses, and the follow-system
pair, which previously only existed in `settings.json`).

Design decisions worth keeping:

- **The draft is painted through the controller, not written to disk.**
  `useTheme` gained `preview(theme | null)`; a draft outranks the chosen theme
  for as long as the panel is open and never reaches `settings.json`. Dropping
  the preview on unmount is what makes "close without saving" work.
- **Half-typed colours are repaired before painting** (`draft.paintable`).
  `color.ts` passes unparseable values straight through — that is deliberate, so
  `"transparent"` survives `mix` — which means `#12` would otherwise land in a
  CSS variable mid-keystroke.
- **Ids are validated in Rust, not only in the renderer.** An id arrives from
  the renderer and becomes a path, so `settings::theme_file` accepts only
  `[a-z0-9-]{1,64}`; `../` and absolute paths are rejected outright rather than
  merely being unlikely. Covered by a unit test.
- **Changing the appearance reloads the editor onto the result; saving does
  not.** Otherwise the panel and the screen could disagree about which theme is
  in play. The `adopt` ref is what distinguishes the two cases.
- **The renderer serialises the file, Rust just writes it.**
  `save_user_theme` takes the finished text plus an id, parses it only to check
  it, and writes the caller's bytes. Round-tripping through
  `serde_json::Value` sorted the keys alphabetically, which scatters colours
  that belong together and puts the whole `colors` block above the `id` naming
  it. `types.serializeTheme` emits schema order; `parseTheme` rebuilds `colors`
  from `THEME_COLOR_KEYS`, so a hand-written file in any order is normalised
  the first time it is saved from the editor. Enabling `serde_json`'s
  `preserve_order` would have been one line, but Cargo unifies features, so it
  would switch every map in the build — Tauri's included — to `IndexMap` for a
  cosmetic gain.
- **Save keeps the id, Save as new derives one from the name.** Saving over a
  preset id is a supported way to customise a built-in theme, since `merge()`
  already lets a user file replace a preset in place; the panel says so.
- The panel styles itself from the ten theme colours via its own `--ed-*`
  variables. It cannot use Excalidraw's: those are set inline on the
  `.excalidraw` element (see `apply.ts`) and do not reach a sibling.
- Keystrokes are stopped at the panel root, and the window-level accelerator
  listener in `App.tsx` skips events originating inside it. Excalidraw binds
  single-key tool shortcuts on the document.

`npm run check` (`scripts/check.mjs`) covers the pure parts: preset
validity, that preset ids satisfy the Rust id rule, `parseTheme` diagnostics,
well-formed CSS output for every preset, and the id/repair helpers. It uses
esbuild, which Vite already depends on, rather than adding a test runner.

**Verified by hand:** the editor saves a working user theme (see "Where things
stand"). The app cannot be driven in an ordinary browser — `App.tsx` calls
`getCurrentWindow()` on mount, so React never renders outside Tauri — so
anything about this panel needs a human looking at the window.

## Tabs (phase 7, built)

`lib/tabs.ts` is the model, `lib/document.ts` the controller, `components/
TabBar.tsx` the strip along the top. React state holds only what the bar and the
menu draw (`{id, path, dirty}` per tab); the scenes live in a ref-held `Map` so
drawing does not re-render the shell.

Design decisions worth keeping:

- **An inactive tab is `.excalidraw` text, not a live scene.** Excalidraw is one
  editor instance, so a switch is a scene load — the same path as open, save and
  snapshot, which already works. The alternative, holding several live scenes and
  swapping element arrays, means holding objects Excalidraw mutates in place.
- **Two things that text does not carry are kept beside it.** The viewport
  (`scrollX`/`scrollY`/`zoom` are flagged `export: false`, so a saved file has no
  viewport) and the scene version the tab was last saved at, which is what the
  dirty flag compares against.
- **A capture is refused while `committed` is false.** Excalidraw commits a
  replaced scene on its own render pass, which lands after ours (see the phase-5
  note on `getAppState`), so in that window `getSceneElements()` still reports the
  *outgoing* drawing. Capturing then would file one tab's scene under another
  tab's id — the one bug in this design that would silently destroy work. The
  flag is cleared when we hand Excalidraw a scene and set again in `onChange`.
- **Undo history belongs to the instance, not to a drawing.** So a switch calls
  `api.history.clear()`, and scene loads pass
  `captureUpdate: CaptureUpdateAction.NEVER`. Otherwise `Ctrl+Z` would rewind
  past the drawing now on screen, into another tab's edits.
- **Saved versions of inactive tabs are resolved lazily** (`UNPARSED`). Working
  one out means parsing the tab's text, which at startup would mean parsing every
  restored drawing at once; instead it is done the first time a tab is shown.
- **Autosave sends a scene only for tabs that have changed.** Each tab carries a
  `rev` that moves only when its text does, and `save_session` treats an omitted
  scene as "keep the file you have". Without it, drawing in one tab would rewrite
  every open tab's snapshot every 1.5 s.
- **Tab ids are validated in Rust**, by the same `store::safe_id` as theme ids —
  they arrive from the renderer and become file names.
- **A pre-tabs session is adopted rather than dropped.** `load_session` falls back
  to the legacy `path`/`dirty` fields and `scene.excalidraw`, under the tab id
  `restored`; the old file is pruned on the next save.
- **The tab bar is shown even with one tab open.** On GNOME/Wayland the titlebar
  never updates, so this row is the only place the filename and the unsaved
  marker actually appear.
- **Reopening a session does not touch the recent-files list.** Those files were
  added when they were opened; pushing all of them on every launch would order
  the list by tab position rather than by when the user last reached for
  something. (This is a deliberate change from the single-document version, which
  pushed the one restored file.)

`--ed-*` became `--ui-*` and moved to `theme/panel.ts`, since the tab bar and the
theme editor now style themselves from the same set.

**Verified by hand on 0.5.1** as far as switching goes: two drawings open,
each tab keeping its own scene and unsaved dot. Like the theme editor, it
cannot be driven headlessly. What was verified from outside when it was built: the app
starts, writes a `meta.json` in the new shape with one tab, and its snapshot
carries the theme's canvas colour — so startup, restore and autosave all ran.

## Where things stand

**0.7.0 (2026-12-28) carries phase 15:** view and zen modes, resetting the
canvas, frame actions, the eyedropper, several library items at once, and
Alt+arrow between joined shapes and groups. Tagged `v0.7.0`. Tried by Rafa on
the desktop as 0.7.0~rc1 and ~rc2.

**0.8.0 (2026-12-29) carries phase 16:** the command palette and the laser
pointer. Tagged `v0.8.0`. Tried by Rafa on the desktop as 0.8.0~rc1 and ~rc2.

**0.6.0 (2026-12-28) is the first release with the Iced app alone.** It carries
phase 14: the import from the Tauri app, the package name, and the Tauri code
deleted. Tagged `v0.6.0`. Installed over both 0.5.6 packages by Rafa:
everything came over.

**0.5.7 (2026-12-28) is a release for the Iced app.** It carries phase 13:
text wrapping, cropping, snapping, search, elbow arrow segments and copy as
SVG, tried by Rafa in the installed build. The Tauri app is 0.5.5's code with
the new version number. Tagged `v0.5.7`.

**0.5.6 (2026-12-28) is a release for the Iced app.** It carries phase 12, the
visible caret, the fix for the crash on rounded lines of three points, and
resizing from the sides as Excalidraw does it. The Tauri app is 0.5.5's code
with the new version number. Tagged `v0.5.6`.

**0.5.5 is built, installed and tagged (`v0.5.5`), 2026-12-28 (PR #15).** Rafa
went through the by-hand list on its first RPM; everything passed but undo
after closing another tab. Two causes, fixed in the RPM released:
- A new, empty tab counted as unsaved, since FE-1's hash of an empty drawing is
  not 0. Closing it asked, which showed it and cleared the other tab's undo.
- A click on the tab bar left the keyboard there, so Ctrl+Z and the tool
  letters did nothing until the canvas was clicked. `focusCanvas` in `App.tsx`.

Both were seen fixed on the installed RPM by driving the app with
`WebKitWebDriver` (it needs `TAURI_WEBVIEW_AUTOMATION=true`) under a headless
`mutter`. What is left is the known limitation: any switch of tabs clears undo,
so an edit made before leaving a tab cannot be undone after coming back, though
Excalidraw's undo button still looks enabled. Rafa ran into it and chose to
release (2026-12-28). Undo per tab would be work of its own: Excalidraw's API
can only clear its history.

It carries:
- Review 2026-11-04 (`docs/reviews/2026-11-04.md`), all of it: PRs #1 to #8,
  and ST-8 on 2026-12-28 (`src-tauri` and `iced/crates/core` are formatted,
  and CI checks it; the rest of `iced/` is not).
- Dependency updates past new advisories: PRs #9, #10 and #12.
- The disk logic moved into `iced/crates/core` (PR #11). The Tauri app built
  from that branch was checked by hand on 2026-12-28.

A release from here is `npm run bump -- <version>`,
`npm run bundle`, install the RPM, commit, and tag.

What a human has actually seen, and on which version:

| Seen working | On |
|---|---|
| Launch from the GNOME app grid with its icon; themed menu bar and menus | 0.4.0 |
| The theme editor saves a working user theme (a saved Dracula replaced the preset in place) | 0.4.x |
| Native file dialogs: lists and sidebars follow the theme | 0.4.4 |
| Crash recovery of one drawing after `kill -9` | 2026-08-27, again on 0.5.1 |
| Two tabs: each keeps its own scene and unsaved dot | 0.5.1 |
| Open, Save, Save As, Open Recent, PNG and SVG export | 0.5.1 |
| An SVG export carries its fonts inline | 0.5.1 |
| Two fast Ctrl+Shift+S raise one dialog | 0.5.1 |
| Embedded web content is refused; its link opens in the browser | 0.5.2 |
| The Kanagawa ERD shapes insert and their connectors behave as arrows | 0.5.2 |
| The by-hand lists of review 2026-10-07, phases 0 to 5 (one "Ok" per phase) | 0.5.4 |
| Review 2026-11-04: the unsaved dot, undo after a theme switch, the unsaved prompt, shortcuts and Ctrl+Q, the theme editor's hex fields, images through save and export | 0.5.5, first build |
| A drawing double-clicked in Files opens in the running window; one whose name is not UTF-8 does not stop the app from starting | 0.5.5, first build |
| Save and open, the theme, Open Recent; a clean quit brings the tabs back without a question; `kill -9` with two unsaved tabs offers both back | 2026-12-28, built from `iced-port` |

Open, and not ours to fix: as of 2026-12-28, `npm audit --omit=dev` reports
four *low* advisories, all one chain: `katex` 0.16 (GHSA-238p-pmpm-9mq7,
prototype pollution bypassing trust restrictions) through `mermaid` and the
Mermaid dialog. It matters only if prototype pollution already exists.
Clearing it means overriding `katex` past what `mermaid` asks for, which needs
the Mermaid dialog tried by hand. The earlier high advisories (`katex`, and
`braces` through `sass`) no longer appear. `.github/workflows/audit.yml` runs
the audit weekly.

Never checked by hand:
- The app's icon on `.excalidraw` files in Files, and opening several at once.
  (Checked from the command line only.)
- A drawing on a USB stick unplugged and plugged back in between two runs: its
  tab should keep the file name (review 2026-11-04, BE-7).
- The autosave warning, which needs a read-only `XDG_CONFIG_HOME` to provoke.
- Whether the theme editor's `<select>` pop-ups follow the theme.
- Whether a shortcut can fire twice, once from the GTK accelerator and once
  from the listener in `App.tsx`. Save As and Export are where it would show.
- The header-bar buttons of native dialogs (the 0.4.6 fix was never recorded
  as seen).
- The `.deb`, which has never been installed anywhere.

## Packaging (phase 8, built)

`npm run bundle` produces **both** an `.rpm` and a `.deb` under
`src-tauri/target/release/bundle/` — package name `excalidraw-desktop`, ~17 MB
each. Everything they install beyond the binary lives in `packaging/`, and the
two formats share the desktop template and the maintainer scripts, because
nothing in them is format-specific.

Neither bundler shells out to `rpmbuild` or `dpkg-deb` — both are Rust, and
neither name appears in the Tauri CLI binary — so this Fedora machine builds the
`.deb` as readily as the `.rpm`. Only the `.rpm` has ever been installed.

What a working file association actually needs, in order:

1. **A MIME type must exist.** `packaging/excalidraw-desktop.xml` goes to
   `/usr/share/mime/packages/` and defines
   `application/vnd.excalidraw+json` — Excalidraw's own type string. Without it
   there is nothing for the desktop entry's `MimeType=` to name, and a `.excalidraw`
   file is seen as plain JSON.
2. **The desktop entry must accept a file argument.** This is the one thing
   Tauri gets wrong: its built-in template writes `Exec=excalidraw-desktop` with
   no field code, so the file manager launches the app and the drawing is never
   passed. `packaging/excalidraw-desktop.desktop.hbs` (wired up as
   `desktopTemplate` under both `bundle.linux.rpm` and `bundle.linux.deb`) is a
   copy of Tauri's output plus
   `Exec={{exec}} %F`, `Keywords`, and `Version=1.0`. The template variables the
   bundler actually provides were established by probing: `name`, `comment`,
   `categories`, `exec`, `icon` and `mime_type` render; `exec_arg`,
   `file_associations` and `identifier` come out empty.
3. **The caches must be rebuilt.** `packaging/post-install.sh` and
   `post-remove.sh` — the same two files for both formats — run
   `update-mime-database`, `update-desktop-database` and `gtk-update-icon-cache`.
   Fedora runs all three from rpm file triggers and Debian from dpkg triggers,
   so on those they are belt and braces; they are what makes the packages work
   on distributions that ship neither.

Decisions worth keeping:

- **Dependencies are declared as sonames, not package names.** The rpm asks for
  `libwebkit2gtk-4.1.so.0()(64bit)` and `libgtk-3.so.0()(64bit)` and nothing
  else: `bundle.linux.rpm.depends` was *removed*, because naming Fedora's
  `webkit2gtk4.1` and `gtk3` would have made the package refuse to install on
  openSUSE or Mageia, where those packages are called something different. The
  soname requires are generated automatically and every RPM distribution
  resolves them — `dnf repoquery --whatprovides` maps both straight back to
  `webkit2gtk4.1` and `gtk3` here, so Fedora loses nothing.
- **`bundle.linux.deb.depends` was removed for a different reason.** Tauri
  appends its own `libwebkit2gtk-4.1-0, libgtk-3-0` to whatever is listed, so
  spelling them out produced a `Depends:` line with each name twice. Letting
  Tauri supply them alone gives a clean one.
- **The deb puts the licence at `/usr/share/doc/excalidraw-desktop/copyright`**,
  not `/usr/share/licenses/`, which is where Debian policy wants it. Same file,
  different `files` mapping per format.
- **No AppImage.** `npx tauri build --bundles appimage` gets as far as
  `linuxdeploy`'s GTK plugin and fails there: the plugin wants `librsvg-2.0.pc`
  (`librsvg2-devel`, not installed here), and on Fedora 44 linuxdeploy's own
  bundled `strip` is too old for the `.relr.dyn` sections in current system
  libraries, so it also needs `NO_STRIP=1`. Both are fixable; nothing has been
  verified, so the README does not offer an AppImage.
- **`sub-class-of application/json` stays.** It is accurate, and the worry that
  it would let a JSON-handling app outrank us proved wrong: with our entry
  installed, `gio mime application/vnd.excalidraw+json` reports us as both
  default and the only *recommended* app, while text editors remain available
  under "Open With".
- **The magic block sniffs `"type": "excalidraw"` including the closing quote.**
  Without the quote it would also match `"type": "excalidrawlib"`, which is a
  library file and not a drawing. Priority 40, below the glob's default 50.
- **One instance, not many** (`tauri-plugin-single-instance`). Double-clicking a
  second drawing used to be one command away from starting a second app against
  the same config directory — and `save_session` prunes snapshots that are not in
  the tab list, so the two copies would have deleted each other's unsaved work.
  The second launch now forwards its argv over D-Bus (local IPC, no network) and
  exits; the running instance opens the files as tabs and asks to be raised.
- **Relative paths are resolved against the *caller's* cwd**, which the plugin
  hands over with the arguments. The running instance may sit in a different
  directory entirely. Paths are then canonicalised, so the same drawing named
  two ways lands in one tab.
- **The command line no longer replaces the session, it adds to it.** Opening
  only the named file would have left every other tab out of the next snapshot,
  and the snapshot is pruned to what is open — so double-clicking a drawing
  would have quietly discarded the rest of the session. Startup now restores the
  session first and opens the command-line drawings on top, as extra tabs.
- **`128x128@2x.png` is not in `bundle.icon`.** Tauri maps it to
  `/usr/share/icons/hicolor/256x256@2/`, which is not a directory any icon theme
  reads. The 32, 128 and 512 icons cover what is used.
- **MIT**, matching Excalidraw's own licence, so the app and the library it
  wraps say the same thing. `bundle.license` sets the rpm `License` tag;
  `Cargo.toml` and `package.json` carry the identifier too, since each is the
  canonical place for its own ecosystem. `bundle.licenseFile` is set but the rpm
  bundler ignores it — verified by `rpm -qlp`, which showed no licence file —
  so the text is delivered through `bundle.linux.rpm.files` instead, to
  `/usr/share/licenses/excalidraw-desktop/LICENSE` where Fedora expects it. It
  is an ordinary file rather than a `%license` one, which only matters to
  `rpm --excludedocs`.

Verified without installing anything, by extracting the package and pointing
`XDG_DATA_HOME` at a scratch directory:

- `desktop-file-validate` passes; `Exec=excalidraw-desktop %F` and
  `MimeType=application/vnd.excalidraw+json` are both present.
- `gio info` resolves `drawing.excalidraw` to the type by glob, an
  extensionless copy by magic, and a `excalidrawlib` file to `text/plain`.
- `gio mime` names our entry the default handler (with a stub binary on `PATH`,
  which GIO requires before it will consider a desktop entry at all).

And by running the release binary against a scratch `XDG_CONFIG_HOME`:

- launching it with a drawing opens that drawing;
- a second launch with a *relative* path exits immediately (rc 0, no second
  window) and the first window gains a second tab holding the resolved path;
- killing it and relaunching with a third drawing yields three tabs — the two
  restored plus the new one, which is the one focused.

Still unverified: double-clicking a file in Files and seeing the app's icon on
it. The package itself is installed and runs.

## Autosave & session restore (phase 4)

State lives in `~/.config/excalidraw-desktop/session/`: one `<tab-id>.excalidraw`
per open tab (under its real extension so a failed recovery still leaves a file
the user can open by hand) and `meta.json` (`tabs[]` of `{id, path, dirty}`,
`active`, `saved_at`, `clean_exit`). Phase 7 widened this from a single
`scene.excalidraw`; see "Tabs" for what that changed.

Design decisions worth keeping:

- **Autosave never writes to the user's file.** It only refreshes the snapshot.
  Silently rewriting a drawing the user has not saved is a worse failure than
  losing a few seconds of work.
- **`clean_exit` is what distinguishes recovery from convenience.** It is
  `false` in every snapshot and set to `true` by `mark_clean_exit`, called from
  `endSession()` just before the window is destroyed. So:
  - `!clean_exit` and any tab dirty → crash or kill; offer to restore the
    snapshots, all of them, in one prompt.
  - otherwise → reopen each tab's `path` from disk, quietly, dropping the ones
    whose file has gone (it may well have been deleted).
  This is why work the user explicitly *discarded* on close does not come back.
- **Snapshots are suppressed until startup has decided what to restore**
  (`restored` ref in `document.ts`) — otherwise the empty initial canvas would
  overwrite the snapshot we are about to read.
- **Timing:** 1.5 s debounce after the last edit, with a 10 s ceiling so a
  snapshot never slips further behind while the user keeps drawing.
- Restoring a snapshot sets `savedVersion` to `NEVER_SAVED` (-1), so the
  document stays dirty until the user actually saves it. A tab that was *clean*
  gets `UNPARSED` (-2) instead, which resolves to its real version when shown.
- The startup effect is guarded by a ref, not the usual `cancelled` flag —
  StrictMode double-invokes effects and the recovery dialog must not appear
  twice.

To force the recovery prompt by hand: draw something without saving, then
`kill -9` the app (a clean quit deliberately will not trigger it).

**Verified by hand on 2026-08-27** (single-drawing version; the multi-tab
prompt has not been through this yet): drew two elements without saving, `kill -9`,
relaunched — the recovery dialog appeared and restoring brought the scene back
intact, still marked dirty.

`cargo test --lib` covers the snapshot file lifecycle.

## Reviews

Each review, with its findings and how every one was dealt with, is a file of
its own under `docs/reviews/`. They are history: read one when a finding id
(`B2`, `H3`, `D1`…) turns up in a comment or a commit message, not to learn
what state the project is in.

| Review | What it covered |
|---|---|
| `2026-08-31.md` | First review against a running instance, and the fixes through 0.4.6 |
| `2026-09-14.md` | Data loss, file access and autosave races; shipped as 0.5.0 |
| `2026-09-22.md` | C1, B1–B4, H1–H4, T1, I1–I2; shipped as 0.5.1 |
| `2026-09-29-security.md` | S1–S3: clipboard decoding, capabilities, embeds; shipped as 0.5.2 |
| `2026-10-07.md` | D, F, V, K, R and T findings in seven phases; shipped as 0.5.4 |
| `2026-11-04.md` | 31 scored findings from four reviewers (security, frontend, backend, style); phases 1–7 as PRs; shipped as 0.5.5 |
| `2026-11-15-iced-port.md` | IR-1..IR-12: the Iced app's session, dialogs, library drag, renderer cap; `store.rs` home fallback |
| `2026-12-28-iced-port.md` | IS-1..IS-10: the Iced app's recovery, pointer, images, rotated lines, labels, exports, undo |

## Kanagawa ERD library (2026-09-29)

A second ER library, designed in Claude Design and delivered as a handoff
(`kanagawa-erd-handoff/`, left untracked). 29 items in each of three palettes:
Wave, Dragon and Lotus.

- `scripts/kanagawa-erd-library.js` is the handoff's `src/erd-library.js`
  with one deliberate change (below), so a revised design copied over it has
  to carry that change across; `check.mjs` fails if it does not. It is a
  browser-style script, not a module; `scripts/build-kanagawa-erd-library.mjs`
  runs it in a `vm` context, as the handoff's `build.js` did, and writes
  `resources/libraries/kanagawa-erd-{wave,dragon,lotus}.excalidrawlib`. The only
  change from the handoff's output is `source`, set to this repo's URL. Output
  is compact JSON (about 118 KB each, 213 KB indented). The generator is
  seeded, so a rebuild writes identical bytes. Its output matched the handoff's
  `dist/` exactly once the `source` URL was left out of the comparison.
- `library.ts` `addKanagawaErdShapes(api, variant)` loads the chosen file with a
  dynamic `?raw` import, so each palette is its own chunk and none is in the
  startup bundle. It merges the shapes in the same way as `addErShapes`. The
  menu is View → Add Kanagawa ERD shapes to library → Wave / Dragon / Lotus. The
  first-launch seed is still the plain ER set.
- `check.mjs` now checks every file in `resources/libraries/`: type/version,
  unique item and element ids, each element's id/type/x/y/width/height, text
  fonts among 0.18.1's ids (the design uses Nunito 6, Cascadia 3), arrowheads
  among 0.18.1's (the design uses `crowfoot_*`), and arrow bindings that point
  inside their own item. 26/26.
- Seen rendered by Excalidraw 0.18.1 in Chromium (scratch page in `test/`, not
  committed): fonts load from the local copies, and the crow's-foot heads,
  zero circles, kind colours, dashed view border and double weak-entity border
  all draw as designed.
- **Checked by hand on the installed 0.5.2 RPM, 2026-09-29** (Rafa: "works
  correctly"), with the unlabelled, ungrouped connectors below: the View
  submenu adds the shapes and the connectors behave like hand-drawn arrows.

- **Connectors are native arrows** (Rafa's call, same day). As designed, each
  crow's-foot item was a group of arrow + free text label + a 12px ellipse for
  a "zero" end, so a click selected the group, an end could not be dragged
  onto a table, and label and circle stayed put when the line was reshaped.
  `connector()` now returns an ungrouped arrow whose label is its bound text
  (`containerId`, `boundElements`). Excalidraw 0.18.1 has no zero arrowhead,
  so an optional relationship is a **dashed** arrow; the ellipses are gone,
  from the Legend too (its zero rows are dashed). Checked in Chromium: a click
  selects the arrow alone, and after moving it the label draws at the arrow's
  midpoint. Arrow labels are placed at render time from the arrow, so the
  text's stored x/y going stale is normal. `check.mjs` asserts a connector is
  ungrouped and that every bound label's container lists it. Dragging an
  endpoint onto a table was not exercised (synthetic pointer events were
  unreliable); it is Excalidraw's own behaviour for an ungrouped arrow.
- **Connectors carry no label** (Rafa, same day): each crow's-foot item is a
  single arrow. The bound-label check in `check.mjs` stays, as it holds for
  any library that has them.

Open:
- No **Kanagawa Dragon** theme preset; the Dragon shapes are drawn for a
  `#181616` canvas. The Wave and Lotus canvases match their presets exactly.

## Gotchas

- **The debug binary is not standalone.** `cargo build` produces a binary that
  loads `devUrl` (`http://localhost:1420`); running it without `npm start`
  shows "Could not connect to localhost: Connection refused". Only the release
  build embeds `dist/`. Always launch dev via `npm start`.

- **GTK calls must run on the GTK main thread.** `clipboard.rs` uses
  `app_handle().run_on_main_thread(...)` and resolves the GTK handle *inside*
  the closure (GTK types are `!Send`). Assume other native integrations need it.

## Parked: window title on GNOME/Wayland

The window title does not update at runtime. The titlebar permanently shows the
value from `tauri.conf.json`; `Untitled — Excalidraw Desktop` and the `•` dirty
marker never appear. **Cosmetic only — deliberately parked, do not re-derive.**

What was established, with evidence:

1. The command runs and returns `Ok`. Confirmed by stderr instrumentation.
2. `tao`'s `set_title` returns before applying — an immediate read-back returns
   the *old* title, the next call reads the new one. So `Ok` is not evidence the
   change landed.
3. Setting the title on the GTK window from the GTK main thread **does** apply:
   `gtk_window.title()` reads back the new value on a window reporting
   `realized=true visible=true`.
4. There is exactly **one** toplevel — enumerating `gtk::Window::list_toplevels()`
   showed a single `GtkApplicationWindow`, `visible=true decorated=true`, holding
   the correct new title. So it is not a wrong-handle or second-window problem.
5. The decoration *does* honour the creation-time title: setting
   `tauri.conf.json` to `CONFIG-TITLE-TEST` displayed exactly that, while GTK
   simultaneously held `Untitled — Excalidraw Desktop`.
6. An explicit `gdk::Display::flush()` after `set_title` did not help.

Conclusion: GTK holds the right title; Mutter does not pick up the runtime
change. Not an application-logic bug.

Ruled out along the way: stale/duplicate app instances (verified single PID),
IPC failure, permissions, the em-dash, and a second GTK window.

If ever revisited: check whether forcing `GDK_BACKEND=x11` makes updates
propagate (would confirm a Wayland-specific path, at the cost of native
Wayland), or retest after a Tauri/tao upgrade. Note that GNOME denies both
`org.gnome.Shell.Eval` and `org.gnome.Shell.Introspect.GetWindows` to
unsandboxed callers, so the title cannot be read back from the compositor —
verification needs a human looking at the titlebar.

## Useful commands

```bash
npm run check                  # the gate: versions, bundled libraries, pure modules
npm run bump -- 0.6.0          # every place the version is written, at once
cargo test --manifest-path iced/Cargo.toml
cargo clippy --manifest-path iced/Cargo.toml --all-targets -- -D warnings
iced/packaging/package.sh      # RPM and deb (podman; --host to skip the container)

# inspecting the package without installing it
R="$(ls -t iced/target/packages/*.rpm | head -1)"
rpm -qip "$R"; rpm -qlp "$R"; rpm -qp --scripts "$R"
rpm2cpio "$R" | (cd /tmp && cpio -idm)   # then read /tmp/usr/share/applications/*.desktop
```
