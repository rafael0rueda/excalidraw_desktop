# Excalidraw Desktop

A fully local, themeable Excalidraw drawing app for Linux. No web app, no
account, no network access at runtime.

Built with **Tauri v2** (Rust + system WebKitGTK) rather than Electron: the
resulting app is ~20 MB instead of ~200 MB, and `tauri build` emits native
`.rpm` and `.deb` packages directly.

## What this adds to Excalidraw

The drawing editor itself is Excalidraw 0.18.1, unchanged. Everything around it
is what this app adds, compared with using Excalidraw at excalidraw.com:

- **Tabs.** Several drawings open in one window, each with its own viewport
  and unsaved-changes dot. `Ctrl+Tab` and `Ctrl+1`…`Ctrl+9` move between them.
  See [Tabs](#tabs).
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
  the panels, the tab bar and the native menu bar. They are built from real dark
  colours rather than by inverting the canvas. You can also edit themes live,
  save your own as JSON, and have *Follow system* switch between a light and
  dark theme of your choice. See [Theming](#theming).
- **Entity–relationship shapes** in the Library from the first launch:
  entities, relationships, attributes and crow's-foot connectors. A second,
  **Kanagawa ERD** set of database tables, columns, crow's-foot and Chen
  notation comes in Wave, Dragon and Lotus colours. See [Library](#library).
- **Native menus and shortcuts** that follow your keyboard layout. On AZERTY,
  `Ctrl+Z` is still undo, and Cyrillic or Greek layouts fall back to the
  key's position. See [Keyboard shortcuts](#keyboard-shortcuts).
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
| Fedora 44 | Tested — developed and run here | the `.rpm` |
| Anything else | Not tried — [build from source](#building-from-source) on that system | whatever that build produces |

The app needs **WebKitGTK 4.1** (`libwebkit2gtk-4.1.so.0`) and **GTK 3**
(`libgtk-3.so.0`) at runtime, and a C library at least as new as the one it was
built against. That last one is what narrows the table: a binary built on
Fedora 44 asks for glibc 2.39, so the packages built here will not start on
Debian 12, Ubuntu 22.04, RHEL 9 or anything else that ships an older one. Both
packages say so — the RPM requires `libc.so.6(GLIBC_2.39)(64bit)` and the deb
`libc6 (>= 2.39)` — so on such a system the install is refused, rather than
succeeding and leaving an app that does not launch.

On another distribution, build on that distribution: the result links against
the glibc it finds there. That has not been tried anywhere but Fedora, and both
packages are `x86_64`/`amd64` only. There is no ARM build, though nothing in the
source prevents one.

The RPM requires **shared libraries** rather than package names. Fedora calls
them `webkit2gtk4.1` and `gtk3`, openSUSE and Mageia call them something else,
and a soname is the one thing they all agree on.

## Installing

The packages are not published anywhere; build them first with `npm run bundle`
(see [Building from source](#building-from-source)), which writes both into
`src-tauri/target/release/bundle/`. The quotes in the commands below matter —
the file names contain a space.

The commands name version 0.5.6. If you built a different version, use the one
in `package.json`. Earlier builds stay in that directory, so check you pick the
newest file.

### Fedora

```bash
sudo dnf install "src-tauri/target/release/bundle/rpm/Excalidraw Desktop-0.5.6-1.x86_64.rpm"
sudo dnf remove excalidraw-desktop     # to uninstall
```

### A package built on another distribution

Not tried. These are the commands that should apply to a package built on the
system it is being installed on.

```bash
# openSUSE
sudo zypper install --allow-unsigned-rpm "src-tauri/target/release/bundle/rpm/Excalidraw Desktop-0.5.6-1.x86_64.rpm"

# Debian, Ubuntu and their derivatives
sudo apt install "./src-tauri/target/release/bundle/deb/Excalidraw Desktop_0.5.6_amd64.deb"
```

The leading `./` is required for `apt` — without a path separator it looks for
a package by that name in the repositories instead.

### Arch, and everything else

There is no package. Install the two runtime libraries with your package manager
(on Arch: `sudo pacman -S webkit2gtk-4.1 gtk3`) and then either run the built
binary in place —

```bash
./src-tauri/target/release/excalidraw-desktop
```

— or install it by hand, which is all the packages do anyway:

```bash
stage="src-tauri/target/release/bundle/rpm/Excalidraw Desktop-0.5.6-1.x86_64"

sudo install -Dm755 src-tauri/target/release/excalidraw-desktop /usr/bin/excalidraw-desktop
sudo install -Dm644 packaging/excalidraw-desktop.xml \
                    /usr/share/mime/packages/excalidraw-desktop.xml
sudo install -Dm644 "$stage/usr/share/applications/Excalidraw Desktop.desktop" \
                    "/usr/share/applications/Excalidraw Desktop.desktop"

# The 512 px icon is icons/icon.png; the other two are named after their size.
sudo install -Dm644 src-tauri/icons/32x32.png   /usr/share/icons/hicolor/32x32/apps/excalidraw-desktop.png
sudo install -Dm644 src-tauri/icons/128x128.png /usr/share/icons/hicolor/128x128/apps/excalidraw-desktop.png
sudo install -Dm644 src-tauri/icons/icon.png    /usr/share/icons/hicolor/512x512/apps/excalidraw-desktop.png

sudo update-mime-database /usr/share/mime
sudo update-desktop-database /usr/share/applications
sudo gtk-update-icon-cache -qtf /usr/share/icons/hicolor
```

The last three lines are what the packages' `%post` / `postinst` runs; without
them the desktop will not know about the new file type until the next login.
`npm run bundle` has to have run at least once as well — the desktop entry is
generated during bundling, not checked in.

What lands on the system either way:

| Path | What it is |
|---|---|
| `/usr/bin/excalidraw-desktop` | The app |
| `/usr/share/applications/Excalidraw Desktop.desktop` | Menu entry and file handler |
| `/usr/share/mime/packages/excalidraw-desktop.xml` | Teaches the desktop what a `.excalidraw` file is |
| `/usr/share/icons/hicolor/*/apps/excalidraw-desktop.png` | Icons (32, 128, 512) |
| `/usr/share/licenses/excalidraw-desktop/LICENSE` (rpm) | The licence text |
| `/usr/share/doc/excalidraw-desktop/copyright` (deb) | The same text, where Debian policy wants it |

## Building from source

Build dependencies: **Node 20.19 or newer (or 22.12+) with npm**, **Rust 1.88 or
newer**, and the GTK and WebKitGTK development headers. Fedora 44's own `rust`
and `nodejs` packages are new enough. Where a distribution's are not — Debian
and Ubuntu, at the time of writing — take Rust from [rustup](https://rustup.rs)
and Node from NodeSource or `nvm`, and leave `rustc`, `cargo`, `nodejs` and
`npm` out of the command below.

| Distribution | Command |
|---|---|
| Fedora, RHEL, Alma, Rocky | `sudo dnf install rust cargo nodejs webkit2gtk4.1-devel libsoup3-devel openssl-devel gtk3-devel` |
| Debian, Ubuntu, Mint | `sudo apt install rustc cargo nodejs npm libwebkit2gtk-4.1-dev libsoup-3.0-dev libssl-dev libgtk-3-dev build-essential` |
| openSUSE | `sudo zypper install rust cargo nodejs npm && sudo zypper install -C 'pkgconfig(webkit2gtk-4.1)' 'pkgconfig(gtk+-3.0)' 'pkgconfig(libsoup-3.0)' 'pkgconfig(openssl)'` |
| Arch, Manjaro | `sudo pacman -S rust nodejs npm webkit2gtk-4.1 libsoup3 openssl gtk3 base-devel` |

Then:

```bash
npm install
npm run bundle     # → src-tauri/target/release/bundle/{rpm,deb}/
```

`npm run bundle` builds **both** package formats on any distribution. Neither
bundler shells out to `rpmbuild` or `dpkg-deb` — they are written in Rust, and
neither name appears anywhere in the Tauri CLI binary — so a Fedora machine can
produce the `.deb` and a Debian machine the `.rpm`, and `rpm-build` is not a
build dependency. That is how the `.deb` here was made; it has never been
installed, and being built on Fedora 44 it is only good for a system with
glibc 2.39 or newer.

An AppImage is possible in principle (`npx tauri build --bundles appimage`) but
is not built here: Tauri's AppImage step runs `linuxdeploy`'s GTK plugin, which
needs `librsvg-2.0.pc` — `sudo dnf install librsvg2-devel` on Fedora — and on
Fedora 44 its bundled `strip` is also too old for the `.relr.dyn` sections in
current system libraries, so it needs `NO_STRIP=1`. Untested, so it is not
listed above.

## The native build (Iced)

`iced/` holds a second version of this app, written in Rust with
[Iced](https://iced.rs) instead of a web view. It opens and saves the same
drawings, and has the same tabs, themes, export options and library. It uses
less memory, stays smoother on large drawings, and needs neither WebKitGTK nor
GTK.

**It does not do everything yet.** It draws and edits with the same gestures
and shortcuts, but some of Excalidraw's tools are missing, such as image
cropping, search, snapping to other shapes and copying as SVG. What differs is
listed at the end of [docs/iced-port/PLAN.md](docs/iced-port/PLAN.md). The
Tauri app described in the rest of this file remains the main one.

There is no download of it: build its packages, with `podman` and `rpmbuild`
installed and after `npm install`, then install the one for your system.

```bash
iced/packaging/package.sh     # → iced/target/packages/*.rpm and *.deb

# Fedora
sudo dnf install iced/target/packages/excalidraw-desktop-iced-0.5.6-1.x86_64.rpm
sudo dnf remove excalidraw-desktop-iced     # to uninstall

# Debian, Ubuntu
sudo apt install ./iced/target/packages/excalidraw-desktop-iced_0.5.6_amd64.deb
```

It installs beside the Tauri app as **Excalidraw Desktop (Iced)**, and keeps
its settings, library and session apart, in
`~/.config/excalidraw-desktop-iced/`.

## Running from source

```bash
npm install
npm start          # tauri dev — launches the real desktop window
```

> **Do not launch `src-tauri/target/debug/excalidraw-desktop` directly.** A debug
> build points at `devUrl` (`http://localhost:1420`) and does *not* embed the
> frontend, so on its own it shows "Could not connect to localhost: Connection
> refused". Only release builds (`npm run bundle`) embed `dist/`. Use `npm start`
> for development.

## Opening drawings from the file manager

Installing the package registers `application/vnd.excalidraw+json` and makes
this app its default handler, so double-clicking a `.excalidraw` file opens it.
Files are recognised by their extension, and also by their contents if the
extension is missing.

Selecting several drawings and opening them together puts each in its own tab of
a single window — **the app only ever runs once.** A second launch hands its
files to the window already open instead of starting a rival copy, which matters
because two copies would share one config directory and prune each other's
session snapshots.

Drawings named on the command line (`excalidraw-desktop a.excalidraw b.excalidraw`)
open the same way, as extra tabs on top of the session being restored.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+T`, `Ctrl+N` | New tab |
| `Ctrl+W` | Close tab |
| `Ctrl+Tab`, `Ctrl+PageDown` | Next tab |
| `Ctrl+Shift+Tab`, `Ctrl+PageUp` | Previous tab |
| `Ctrl+1` … `Ctrl+9` | Go to tab |
| `Ctrl+O` | Open |
| `Ctrl+S` | Save |
| `Ctrl+Shift+S` | Save As |
| `Ctrl+Shift+E` | Export PNG |
| `Ctrl+Shift+C` | Copy image to clipboard |
| `Ctrl+,` | Customise themes |
| `Ctrl+Q` | Quit |

Shortcuts are registered both as native menu accelerators and as a
window-level capture listener, because Excalidraw's canvas swallows many
keystrokes on its own. Letters follow your keyboard layout (on AZERTY, `Ctrl+Z`
is still undo). On layouts without Latin letters, such as Cyrillic or Greek,
they fall back to the key's position, and tab numbers always use the number row.
`Ctrl+Shift+P` and `Ctrl+Shift+G` are left to Excalidraw (command palette,
ungroup).

## Tabs

Several drawings can be open at once, one per tab. The bar along the top is
also where the filename and the unsaved-changes dot live, since the titlebar
does not update on GNOME/Wayland (see *Known limitations*).

- **Open** reuses the current tab when it is empty and unsaved, and otherwise
  opens a new one. A file that is already open is brought forward rather than
  opened twice.
- **Close** asks about unsaved changes, showing you the drawing it is asking
  about. Closing the last tab leaves an empty one — quitting is `Ctrl+Q`.
- Each tab keeps its own viewport, so switching back puts you where you were.
- Undo history is shared by the editor, not by the drawing, so it is cleared on
  a switch: `Ctrl+Z` can never reach into another tab.
- Every open tab is snapshotted, so a crash offers all of them back at once.

## Theming

A theme covers the whole window: the canvas and Excalidraw's panels, the tab
bar, and the menu bar. That last one is a GTK widget rather than part of the
page, so it is painted separately by the backend (`src-tauri/src/chrome.rs`)
through a GTK style provider.

**View → Theme** switches between the built-in themes: Light, Dark, Nord,
Dracula, Gruvbox Dark, Solarized Light/Dark, Catppuccin Mocha, **Kanagawa Wave**
and **Kanagawa Lotus**. *Follow system* tracks the desktop's light/dark preference and
picks from a pair (Kanagawa Lotus / Kanagawa Wave by default). The preference
is read from the XDG desktop portal, so it works on GNOME, KDE and any other
desktop that ships one, and the app switches the moment it changes. Without a
portal it falls back to GNOME's `gsettings`, checked whenever the window gains
focus.

### The theme editor

**View → Theme → Customise themes…** (`Ctrl+,`) opens a side panel. Pick any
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
`~/.config/excalidraw-desktop/themes/`:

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

Ten colours, expanded into Excalidraw's ~64 CSS variables for you. Use **View →
Theme → Reload user themes** after editing; files that do not parse are listed
with the reason. Reusing a built-in `id` overrides that theme.

Three rules a hand-written file has to keep, each of which is reported by
*Reload user themes* when it is broken:

- **The file is named after its `id`:** `my-theme.json` for the theme above.
  The id itself is lower-case letters, digits and dashes.
- **A colour is `#rgb` or `#rrggbb`**, `#` included. Colour names, `rgb()` and
  eight-digit hex with alpha are not accepted.
- **`transparent` is for `fill` only.**

Preferences live in `~/.config/excalidraw-desktop/settings.json`
(`theme`, `light_theme`, `dark_theme`), but there is nothing in there the
editor panel does not also expose.

## Export options

The **Export** menu remembers three choices, stored in
`~/.config/excalidraw-desktop/export.json`:

- **Transparent background:** PNG and SVG exports leave out the canvas colour.
- **Embed drawing in exported files:** the scene is stored inside the PNG or
  SVG, so opening that image in Excalidraw brings the editable drawing back.
  That means excalidraw.com: this app's own Open reads `.excalidraw` files only.
  Copying to the clipboard never embeds it.
- **PNG scale:** 1×, 2× (the default) or 3× pixel density.

Exports are suggested next to the drawing they came from.

## Library

The Library sidebar is saved to `~/.config/excalidraw-desktop/library.excalidrawlib`
and comes back on the next launch. Excalidraw's component keeps it in memory
only, so this app stores it itself.

A first launch starts the library with a set of **entity–relationship diagram
shapes** (entities, relationships, attributes, and crow's-foot connectors).
Remove the ones you do not want; **View → Add ER diagram shapes to library**
adds any that are missing back. They are generated by
`scripts/build-er-library.mjs` into `resources/libraries/`.

**View → Add Kanagawa ERD shapes to library → Wave / Dragon / Lotus** adds a
second set, designed in Claude Design: 29 shapes per palette covering tables
(with foreign keys, join, weak, view, enum and collapsed variants), single
column rows, six crow's-foot connectors, Chen notation, a note, a schema
boundary, a cardinality legend and a four-table starter schema whose
connectors stay attached to its tables. The connectors are ordinary, unlabelled
arrows, not groups: click one to select it, drag an end onto a table to
attach it, and double-click it to add a label of your own. A dashed connector means the relationship
is optional (zero-or-one, zero-or-many), since Excalidraw has no arrowhead
for "zero". They are drawn for a canvas in the
same palette. Wave and Lotus match the **Kanagawa Wave** and **Kanagawa
Lotus** themes. Dragon expects a `#181616` canvas, which no built-in theme
has yet. `scripts/kanagawa-erd-library.js` is the design's source with one
deliberate change: the crow's-foot connectors are plain arrows with bound
labels rather than groups, and optional ends are dashed. `npm run check` fails
if a revised design drops that change.
`scripts/build-kanagawa-erd-library.mjs` writes the three files from it.

## Autosave and recovery

Your work is snapshotted to `~/.config/excalidraw-desktop/session/` a second or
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
  with that dark canvas on excalidraw.com or for anyone you send it to. The
  background picker in Excalidraw's menu changes the canvas only until the next
  tab switch.
- **Excalidraw's own light/dark toggle is switched off.** Its dark mode inverts
  the canvas; use a dark theme instead.
- **The grid colour is not themeable.** Excalidraw 0.18.1 hardcodes it
  (`#dddddd` / `#e5e5e5`) in its renderer, with no `appState` or CSS hook.
- **The colour-picker palette is not themeable** either — `UIOptions` exposes no
  hook for it. A theme sets the *default* stroke and fill for new elements, but
  the swatch grid stays Excalidraw's own.
- **A second launch may not raise the window on GNOME/Wayland.** The drawing
  does open as a new tab, but the compositor is entitled to refuse the
  focus request and merely highlight the app in the dock instead.
- **The window title does not update on GNOME/Wayland.** The titlebar always
  shows `Excalidraw Desktop`; the current filename and unsaved-changes marker do
  not appear there. Investigated and parked — see PROGRESS.md. Cosmetic only.

## Architecture

```
src/                    Renderer — React 19 + Excalidraw. No filesystem access.
  bootstrap.ts          Points Excalidraw at the bundled fonts before it loads
  App.tsx               The window: Excalidraw, the tab bar, menu handlers, key listener
  lib/api.ts            Typed wrappers over the Rust command layer
  lib/document.ts       Tabs, open/save, dirty tracking (useDocument hook)
  lib/documentState.ts  The decisions behind document.ts, as pure functions the gate tests
  lib/autosave.ts       Crash-recovery snapshots and the clean-exit mark (useAutosave hook)
  lib/exports.ts        PNG/SVG/clipboard rendering
  lib/exportActions.ts  Dialog-driven export flows
  lib/links.ts          Follows element links: scroll within the drawing, or the system browser
  lib/library.ts        Saves the Library sidebar; seeds and re-adds the ER shapes,
                        adds the Kanagawa ERD shapes
  lib/exportPreferences.ts  The Export menu's remembered choices
  lib/shortcuts.ts      Which key a Ctrl shortcut means, across keyboard layouts
  lib/menu.ts           Native menu construction
  lib/scene.ts          Excalidraw (de)serialisation helpers
  lib/selection.ts      Which elements a selection export takes along (bound text, frames)
  lib/tabs.ts           The tab model and its pure helpers
  theme/types.ts        Theme schema and validation
  theme/color.ts        Hex-colour helpers: mixing, hover shades
  theme/presets.ts      Built-in themes
  theme/variables.ts    Theme -> Excalidraw CSS custom properties
  theme/apply.ts        Paints a theme onto the running instance
  theme/useTheme.ts     Theme selection, persistence, follow-system, live preview
  theme/draft.ts        Pure helpers behind the editor (ids, colour repair)
  theme/panel.ts        The --ui-* variables our own chrome styles itself from
  components/TabBar.tsx       The open drawings
  components/ThemeEditor.tsx  The theme editor panel
src-tauri/src/          Rust backend
  lib.rs                Startup, the single-instance hand-over, which pages the window may load
  files.rs              Atomic file reads/writes, for allowed paths only
  scope.rs              Which paths the renderer may use: from dialogs, CLI, session, recent
  dialogs.rs            Open/Save pickers, run in Rust so their result can be trusted
  library.rs            Reads and writes the saved Library
  recent.rs             Recent-files list in ~/.config/excalidraw-desktop/
  session.rs            Autosave snapshots (one per tab) + crash recovery
  settings.rs           Preferences, user themes, system colour scheme
  store.rs              Config-directory location and the id-to-filename rule
  clipboard.rs          GTK-native clipboard image copy
  chrome.rs             Paints the GTK menu bar and menus in the theme's colours
scripts/copy-assets.mjs Copies Excalidraw fonts into public/ for offline use
scripts/check.mjs       Assertions over the pure modules and bundled libraries (`npm run check`)
eslint.config.js        The React hooks rules, and only those (`npm run lint`)
scripts/version.mjs     Every place the version is written; `npm run bump -- 0.5.4` sets them all
scripts/build-er-library.mjs          Writes the ER shapes into resources/libraries/
scripts/build-kanagawa-erd-library.mjs  Writes the Kanagawa ERD shapes from
                                        scripts/kanagawa-erd-library.js
packaging/              What the packages install beyond the binary
  excalidraw-desktop.xml           MIME definition for .excalidraw
  excalidraw-desktop.desktop.hbs   Desktop entry template (adds the Exec field code)
  post-install.sh                  Refreshes the MIME/desktop/icon caches
  post-remove.sh                   ...and again once the definition is gone
```

**Offline guarantee.** Excalidraw fetches its handwriting fonts (Excalifont,
Nunito, Comic Shanns) from a CDN by default. `scripts/copy-assets.mjs` copies
them out of the npm package into `public/`, and `src/bootstrap.ts` sets
`window.EXCALIDRAW_ASSET_PATH` before Excalidraw loads. It is a module of its
own rather than a script in `index.html` because the content security policy
allows no inline script.

**Config location.** `~/.config/excalidraw-desktop/` holds:

- `settings.json`
- `export.json`
- `recent.json`
- `library.excalidrawlib`
- `themes/`
- `session/`, the autosave snapshots, readable only by you

Window geometry is persisted by `tauri-plugin-window-state`.

## Licence

MIT — see [LICENSE](LICENSE). The RPM carries the same identifier and installs
the text to `/usr/share/licenses/excalidraw-desktop/`.

The app bundles [Excalidraw](https://github.com/excalidraw/excalidraw) (MIT) and
the font files that ship inside it, which keep their own upstream licences.
