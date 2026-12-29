# Excalidraw Desktop

A fully local, themeable drawing app for Linux that works like Excalidraw and
uses its file format. No web app, no account, no network access at runtime.

Written in **Rust** with [Iced](https://iced.rs) and drawn on the GPU. There is
no web view in it: it needs neither WebKitGTK nor GTK, and a drawing of ten
thousand elements still pans smoothly.

## What this adds to Excalidraw

The editor is modelled on Excalidraw 0.18.1: the same tools, gestures, shortcuts
and hand-drawn look, and files that go back and forth between the two. What
differs is under [Known limitations](#known-limitations). Compared with using
Excalidraw at excalidraw.com, this app adds:

- **Tabs.** Several drawings open in one window, each with its own viewport,
  undo history and unsaved-changes dot. `Ctrl+Tab` and `Ctrl+1`…`Ctrl+9` move
  between them. See [Tabs](#tabs).
- **Real files on disk.** Open and Save use the desktop's own dialogs, and
  Save writes straight back to the file you opened, with no trip through a
  downloads folder. Writes are atomic, so a crash mid-save cannot leave half a
  drawing where the old one was. **File → Open Recent** remembers the last ten.
- **Part of the desktop.** Double-clicking a `.excalidraw` file in the file
  manager opens it. Opening several at once gives each one a tab in the one
  window, and so does naming drawings on the command line. See
  [Opening drawings from the file manager](#opening-drawings-from-the-file-manager).
- **Recovery for every drawing.** Every open tab is snapshotted a second or
  two after you stop drawing. After a crash, all of them are offered back.
  After a normal quit, the next launch reopens the drawings you had open.
  Autosave never writes to your own file. See
  [Autosave and recovery](#autosave-and-recovery).
- **Full themes, not just light and dark.** Ten built-in themes (Nord,
  Dracula, Gruvbox, Solarized, Catppuccin, Kanagawa and more) colour the canvas,
  the panels, the tab bar and the menus. They are built from real dark
  colours rather than by inverting the canvas. You can also edit themes live,
  save your own as JSON, and have *Follow system* switch between a light and
  dark theme of your choice. See [Theming](#theming).
- **Entity–relationship shapes** in the Library from the first launch:
  entities, relationships, attributes and crow's-foot connectors. A second,
  **Kanagawa ERD** set of database tables, columns, crow's-foot and Chen
  notation comes in Wave, Dragon and Lotus colours. See [Library](#library).
- **Shortcuts** that follow your keyboard layout. On AZERTY, `Ctrl+Z` is still
  undo, and Cyrillic or Greek layouts fall back to the key's position. See [Keyboard shortcuts](#keyboard-shortcuts).
- **Nothing leaves the machine.** The fonts are bundled, the app makes no
  network requests, and there is no account. Links in a drawing open in your
  own browser rather than inside the app. A drawing someone sends you cannot
  load a web page or run code: embedded web content is shown as a placeholder
  with its link.

In exchange, it leaves out what needs a server: live collaboration, shareable
links, and embedded web pages.

## Which distributions this runs on

| Distribution | Status | Install with |
|---|---|---|
| Fedora 45 | Tested: developed and run here | the `.rpm` |
| Debian 12 and Ubuntu 22.04, or newer | The package installs and the app starts, in a container | the `.deb` |
| Anything else with glibc 2.35 or newer | Not tried | the binary, [by hand](#arch-and-everything-else) |

The packages are built in a Debian 12 container, so they run on systems as old
as that. They ask for glibc 2.35 and libxkbcommon, and recommend the Wayland,
X11, Vulkan and EGL libraries that a desktop already has. Without a usable GPU
the app draws in software. The packages are `x86_64`/`amd64` only.

## Installing

The packages are not published anywhere; build them first with
`iced/packaging/package.sh` (see [Building from source](#building-from-source)).
It writes both into `iced/target/packages/`.

The commands name version 0.9.3. If you built a different version, use the one
in `package.json`. Earlier builds stay in that directory, so check you pick the
newest file.

```bash
# Fedora
sudo dnf install iced/target/packages/excalidraw-desktop-0.9.3-1.x86_64.rpm
sudo dnf remove excalidraw-desktop     # to uninstall

# Debian, Ubuntu and their derivatives
sudo apt install ./iced/target/packages/excalidraw-desktop_0.9.3_amd64.deb
```

The leading `./` is required for `apt`; without a path separator it looks for
a package by that name in the repositories instead.

### Coming from an earlier version

Up to 0.5.7 this app was built with Tauri, around Excalidraw itself, and the
Iced one was a second package, `excalidraw-desktop-iced`. The package now called
`excalidraw-desktop` is the Iced app: installing it upgrades the first and
removes the second.

On its first start it copies what the Tauri app kept in
`~/.config/excalidraw-desktop/`: settings, themes, export choices, library,
recent files, and the drawings that were open, unsaved changes included. What
the Iced app already had stays as it is, and is added to. This happens once, and
the old directory is only read. Delete it when you no longer want it as a
backup.

If the old app is running at that moment, nothing is copied yet; close it and
start the new one again.

### Arch, and everything else

There is no package. Build with `iced/packaging/package.sh --host`, or take the
files of the container's build, which are laid out as they are installed under
`iced/target/packages/stage/`:

```bash
sudo cp -r iced/target/packages/stage/usr/. /usr/
sudo update-mime-database /usr/share/mime
sudo update-desktop-database /usr/share/applications
sudo gtk-update-icon-cache -qtf /usr/share/icons/hicolor
```

The last three lines are what the packages run after installing; without them
the desktop will not know about the new file type until the next login.

What lands on the system either way:

| Path | What it is |
|---|---|
| `/usr/bin/excalidraw-desktop` | The app |
| `/usr/share/applications/excalidraw-desktop.desktop` | Menu entry and file handler |
| `/usr/share/mime/packages/excalidraw-desktop.xml` | Teaches the desktop what a `.excalidraw` file is |
| `/usr/share/icons/hicolor/*/apps/excalidraw-desktop.*` | Icons |
| `/usr/share/licenses/excalidraw-desktop/LICENSE` (rpm) | The licence text |
| `/usr/share/doc/excalidraw-desktop/copyright` (deb) | The same text, where Debian policy wants it |

## Building from source

Build dependencies: **Rust 1.88 or newer**, and **Node 20.19 or newer (or
22.12+) with npm**, for one thing only: the fonts come out of Excalidraw's npm
package. The packages need `podman` and `rpmbuild` as well.

```bash
npm install
iced/packaging/package.sh          # both packages, built in a container
iced/packaging/package.sh --host   # the same with this machine's Rust; needs its glibc or newer to run
```

To run it from the source:

```bash
npm install
cargo run --release --manifest-path iced/Cargo.toml -p excalidraw-iced -- drawing.excalidraw
```

That shares its settings, library and session with an installed copy, and hands
its files to that copy if it is open. Set `XDG_CONFIG_HOME` to an empty
directory to keep it apart. Without `npm install` it builds too, but text is
drawn in system fonts.

## Opening drawings from the file manager

Installing the package registers `application/vnd.excalidraw+json` with this app
as its handler, so double-clicking a `.excalidraw` file opens it. Files are
recognised by their extension, and also by their contents if the extension is
missing.

Selecting several drawings and opening them together puts each in its own tab of
a single window: **the app only ever runs once.** A second launch hands its
files to the window already open instead of starting a rival copy, which matters
because two copies would share one config directory and prune each other's
session snapshots.

Drawings named on the command line (`excalidraw-desktop a.excalidraw b.excalidraw`)
open the same way, as extra tabs on top of the session being restored.

## Charts from a spreadsheet

Copy cells in a spreadsheet and paste them here (`Ctrl+V`): a dialog offers them
as a bar chart or a line chart, made of ordinary shapes in one group. The cells
are a column of numbers, or a column of names and one of numbers, with or without
a heading; the same in rows, or separated by commas, works too. **Paste as text**
in the dialog, or `Ctrl+Shift+V`, pastes them as they are.

## Mermaid diagrams

Copy a [Mermaid](https://mermaid.js.org) diagram, with or without its code
block's marks, and paste it here (`Ctrl+V`): it is drawn at the pointer with
ordinary shapes. What it starts with says which kind it is, after the `---`
block if there is one. **These five kinds are supported:**

| Supported | Starts with |
|---|---|
| Flowchart | `graph` or `flowchart` |
| Sequence | `sequenceDiagram` |
| Class | `classDiagram` |
| Entity relationship | `erDiagram` |
| State | `stateDiagram` or `stateDiagram-v2` |

**No other kind is:** mindmaps, Gantt and pie charts, timelines, user journeys,
Git graphs and the rest are pasted as text, and the status line says so. A
mindmap can be written as a flowchart, with a line such as `root --- idea` for
each branch.

Arrows are joined to their shapes, except in sequence diagrams. Subgraphs,
namespaces and states with others inside are groups, and so is each class or
entity with what is in it. Shapes there is no equivalent for, such as cylinders
and hexagons, are rectangles. A diagram that cannot be read is pasted as text,
and the status line says which line is wrong. `Ctrl+Shift+V` always pastes the
text.

## Keyboard shortcuts

The app lists these too: press `?`, or **File → Keyboard shortcuts**. Two more
that it does not list: `Ctrl+T` opens a tab as `Ctrl+N` does, and
`Ctrl+PageDown` and `Ctrl+PageUp` go through the tabs.

Letters follow your keyboard layout (on AZERTY, `Ctrl+Z` is still undo). On
layouts without Latin letters, such as Cyrillic or Greek, they fall back to the
key's position, and tab numbers always use the number row.

### Tools

| Action | Keys |
|---|---|
| Hand | H, or hold Space |
| Selection | V or 1 |
| Rectangle | R or 2 |
| Diamond | D or 3 |
| Ellipse | O or 4 |
| Arrow | A or 5 |
| Line | L or 6 |
| Draw | P or 7 |
| Text | T or 8 |
| Insert image | 9 |
| Eraser | E or 0 |
| Frame | F |
| Laser pointer | K |
| Keep the tool after drawing | Q |

### Drawing

| Action | Keys |
|---|---|
| Line or arrow with many points | Click, click, … |
| Finish it | Escape or Enter |
| Edit a line's points | Double-click |
| Let go of an elbow arrow's segment | Double-click its handle |
| Add a joined shape | Ctrl+Arrow |
| Go to a joined shape | Alt+Arrow |
| Add or edit text | Double-click or Enter |
| Finish typing | Escape or Ctrl+Enter |
| Crop an image | Double-click or Enter |

### View

| Action | Keys |
|---|---|
| Zoom | Ctrl+Wheel, Ctrl++, Ctrl+− |
| Zoom to 100% | Ctrl+0 |
| Whole drawing | Shift+1 |
| Selection | Shift+2 |
| Move up or down a page | PageUp, PageDown |
| Move left or right a page | Shift+PageUp, Shift+PageDown |
| Grid | Ctrl+' |
| Snap to objects | Alt+S, or hold Ctrl |
| View mode | Alt+R |
| Zen mode | Alt+Z |
| Exact sizes and positions | Alt+/ |
| Command palette | Ctrl+/ or Ctrl+Shift+P |

### Editing

| Action | Keys |
|---|---|
| Undo | Ctrl+Z |
| Redo | Ctrl+Shift+Z or Ctrl+Y |
| Cut, copy, paste | Ctrl+X, Ctrl+C, Ctrl+V |
| Select several library shapes | Shift+Click |
| Paste as plain text | Ctrl+Shift+V |
| Duplicate | Ctrl+D or Alt+Drag |
| Select all | Ctrl+A |
| Find text | Ctrl+F |
| Delete | Delete |
| Reset the canvas | Ctrl+Delete |
| Move | Arrow keys, further with Shift |
| Copy, paste styles | Ctrl+Alt+C, Ctrl+Alt+V |
| Stroke, background colour | S, G |
| Font | Shift+F |
| Pick the stroke colour from the window | Shift+S |
| Pick the background colour from the window | I or Shift+G |
| Smaller, larger text | Ctrl+Shift+<, Ctrl+Shift+> |
| Link | Ctrl+K |
| Lock or unlock | Ctrl+Shift+L |

### Arranging

| Action | Keys |
|---|---|
| Group, ungroup | Ctrl+G, Ctrl+Shift+G |
| Work inside a group | Double-click |
| Backward, forward | Ctrl+[, Ctrl+] |
| To back, to front | Ctrl+Shift+[, Ctrl+Shift+] |
| Align | Ctrl+Shift+Arrow |
| Distribute | Alt+H, Alt+V |
| Flip | Shift+H, Shift+V |

### Drawings

| Action | Keys |
|---|---|
| New tab, close tab | Ctrl+N, Ctrl+W |
| Next, previous tab | Ctrl+Tab, Ctrl+Shift+Tab |
| Go to a tab | Ctrl+1 … Ctrl+9 |
| Open, save, save as | Ctrl+O, Ctrl+S, Ctrl+Shift+S |
| Export as PNG | Ctrl+Shift+E |
| Copy as an image | Ctrl+Shift+C |
| Customise themes | Ctrl+, |
| Quit | Ctrl+Q |

## Tabs

Several drawings can be open at once, one per tab.

- **Open** reuses the current tab when it is empty and unsaved, and otherwise
  opens a new one. A file that is already open is brought forward rather than
  opened twice.
- **Close** asks about unsaved changes, showing you the drawing it is asking
  about. Closing the last tab leaves an empty one — quitting is `Ctrl+Q`.
- Each tab keeps its own viewport, so switching back puts you where you were.
- Each tab keeps its own undo history as well.
- Every open tab is snapshotted, so a crash offers all of them back at once.

## Theming

A theme covers the whole window: the canvas, the panels, the tab bar and the
menus.

The **Theme** menu switches between the built-in themes: Light, Dark, Nord,
Dracula, Gruvbox Dark, Solarized Light/Dark, Catppuccin Mocha, **Kanagawa Wave**
and **Kanagawa Lotus**. *Follow system* tracks the desktop's light/dark preference and
picks from a pair (Kanagawa Lotus / Kanagawa Wave by default). The preference
is read from the XDG desktop portal, so it works on GNOME, KDE and any other
desktop that ships one, and the app switches the moment it changes. Without a
portal it stays on the light theme of the pair.

### The theme editor

**Theme → Customise themes…** (`Ctrl+,`) opens a side panel. Pick any
theme to start from, change its ten colours, and watch the app repaint as you
type — no theme file is written until you press a save button. The choices
under *Appearance* at the top of the panel are different: which theme is in
use is saved as soon as you change it.

- **Save** writes the theme under its current id. Doing this to a built-in
  theme means your version replaces it from then on; delete the file to get the
  original back.
- **Save as new** derives a fresh id from the name and leaves the original
  alone.
- **Delete** removes a theme you saved.

The same panel holds the appearance controls: what the app uses, and which two
themes *Follow system* switches between.

### Your own themes

The editor writes ordinary JSON files — in the order below, so they stay
readable — and you can equally write one yourself. Drop it in
`~/.config/excalidraw-desktop-iced/themes/`:

```json
{
  "id": "my-theme",
  "name": "My Theme",
  "dark": true,
  "colors": {
    "canvas": "#1F1F28",
    "surface": "#2A2A37",
    "surfaceAlt": "#363646",
    "text": "#DCD7BA",
    "textMuted": "#727169",
    "accent": "#7E9CD8",
    "accentText": "#1F1F28",
    "danger": "#E82424",
    "stroke": "#DCD7BA",
    "fill": "transparent"
  }
}
```

Ten colours; every other shade in the window is worked out from them. Use
**Theme → Reload user themes** after editing; files that do not parse are listed
with the reason. Reusing a built-in `id` overrides that theme.

Three rules a hand-written file has to keep, each of which is reported by
*Reload user themes* when it is broken:

- **The file is named after its `id`:** `my-theme.json` for the theme above.
  The id itself is lower-case letters, digits and dashes.
- **A colour is `#rgb` or `#rrggbb`**, `#` included. Colour names, `rgb()` and
  eight-digit hex with alpha are not accepted.
- **`transparent` is for `fill` only.**

Preferences live in `~/.config/excalidraw-desktop-iced/settings.json`
(`theme`, `light_theme`, `dark_theme`), but there is nothing in there the
editor panel does not also expose.

## Export options

The **Export** menu remembers three choices, stored in
`~/.config/excalidraw-desktop-iced/export.json`:

- **Transparent background:** PNG and SVG exports leave out the canvas colour.
- **Embed drawing in exported files:** the scene is stored inside the PNG or
  SVG, so opening that image in Excalidraw brings the editable drawing back.
  That means excalidraw.com: this app's own Open reads `.excalidraw` files only.
  Copying to the clipboard never embeds it.
- **PNG scale:** 1×, 2× (the default) or 3× pixel density.

Exports are suggested next to the drawing they came from.

## Library

The Library sidebar is saved to `~/.config/excalidraw-desktop-iced/library.excalidrawlib`
and comes back on the next launch. Drag a shape onto the drawing, or click it to
put it in the middle of the view. **Add selection** saves what is selected as a
shape, and **Import…** and **Export…** read and write `.excalidrawlib` files, the
ones on [libraries.excalidraw.com](https://libraries.excalidraw.com) included.

A first launch starts the library with a set of **entity–relationship diagram
shapes** (entities, relationships, attributes, and crow's-foot connectors).
Remove the ones you do not want; **ER diagram** at the top of the panel adds any
that are missing back. They are generated by
`scripts/build-er-library.mjs` into `resources/libraries/`.

**Kanagawa ERD: Wave / Dragon / Lotus**, beside it, adds a second set, designed
in Claude Design: 29 shapes per palette covering tables (with foreign keys,
join, weak, view, enum and collapsed variants), single column rows, six
crow's-foot connectors, Chen notation, a note, a schema boundary, a cardinality
legend and a four-table starter schema whose connectors stay attached to its
tables. The connectors are ordinary, unlabelled arrows, not groups: click one
to select it, drag an end onto a table to attach it, and double-click it to add
a label of your own. A dashed connector means the relationship is optional
(zero-or-one, zero-or-many), since Excalidraw has no arrowhead for "zero". They
are drawn for a canvas in the same palette. Wave and Lotus match the **Kanagawa
Wave** and **Kanagawa Lotus** themes. Dragon expects a `#181616` canvas, which
no built-in theme has yet. `scripts/kanagawa-erd-library.js` is the design's
source with one deliberate change: the crow's-foot connectors are plain arrows
with bound labels rather than groups, and optional ends are dashed. `npm run
check` fails if a revised design drops that change.
`scripts/build-kanagawa-erd-library.mjs` writes the three files from it.

## Autosave and recovery

Your work is snapshotted to `~/.config/excalidraw-desktop-iced/session/` a second or
two after you stop drawing. **Autosave never writes to your own `.excalidraw`
file** — saving stays something you ask for.

- If the app crashes or is killed with unsaved changes, the next launch offers
  to restore them — every tab, not just the one you were looking at.
- If you quit normally, the next launch simply reopens the drawings you had
  open. Changes you chose to discard on the way out stay discarded.

## Known limitations

- **The theme owns the canvas colour, and Save writes it into the drawing.**
  A drawing's own background is replaced by the theme's when it is opened, and
  the file you save carries the theme's. Saved under a dark theme, it opens
  with that dark canvas on excalidraw.com or for anyone you send it to.
- **Of Mermaid's diagrams, five kinds are drawn:** flowcharts, sequence, class,
  entity relationship and state diagrams. The others are pasted as text. The
  lists in [docs/iced-port/PLAN.md](docs/iced-port/PLAN.md) have the details.
- **Three arrowheads for entity relationships** (exactly one, zero or one, zero
  or many) are newer than Excalidraw 0.18.1. That version shows them as plain
  arrows.
- **Characters the drawing fonts lack** (emoji, some symbols and scripts) come
  from the fonts installed on your system, on the canvas and in PNGs. An exported
  SVG does not carry those: whatever shows it picks its own. Emoji may be empty
  boxes in the window's title bar, and in boxes you type in (a link, a name).
- **Embedded web content is not shown,** only a placeholder with its link.
- **A second launch may not raise the window on Wayland.** The drawing does open
  as a new tab, but the compositor may refuse to bring the window forward.

## Architecture

```
iced/crates/            The app, one Rust workspace
  app/                  The window: tabs, menus, panels, themes, export, input
  editor/               What the tools do to a drawing: selecting, moving, text, arrows, undo
  scene/                The .excalidraw format: reading it, writing it back unchanged
  render/               Turns elements into shapes to draw
  rough/                rough.js in Rust, for the hand-drawn lines
  export/               PNG and SVG
  mermaid/              Reads Mermaid diagrams and lays them out
  fontmerge/            Merges Excalidraw's split fonts into one per family, at build time
  core/                 What is kept on disk: session, settings, library, recent files,
                        atomic writes, and the import from the Tauri app
iced/packaging/         The packages: package.sh, and the launcher entry
iced/bench/             Benchmarks, against Excalidraw in WebKitGTK
iced/fuzz/              Fuzzing of the file reader
packaging/              The MIME definition, and what the packages run once installed
resources/              The icons, and the libraries of ER shapes
scripts/                Checks (`npm run check`), the version (`npm run bump`), the ER shapes
docs/iced-port/PLAN.md  How the app was ported to Iced, phase by phase
```

**Offline guarantee.** Excalidraw's fonts are built into the binary, and the app
has no code that opens a network connection. Links open in your browser.

**Config location.** `~/.config/excalidraw-desktop-iced/` holds:

- `settings.json`
- `export.json`
- `recent.json`
- `library.excalidrawlib`
- `themes/`
- `session/`, the autosave snapshots, readable only by you
- `window.json`, the window's size
- `imported.json`, which says that the Tauri app's files were copied already

## Licence

MIT — see [LICENSE](LICENSE). The RPM carries the same identifier and installs
the text to `/usr/share/licenses/excalidraw-desktop/`.

The app follows [Excalidraw](https://github.com/excalidraw/excalidraw) (MIT) and
[rough.js](https://github.com/rough-stuff/rough) (MIT), and bundles the font
files that ship inside Excalidraw, which keep their own upstream licences.
