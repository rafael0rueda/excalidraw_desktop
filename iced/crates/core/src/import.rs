//! Bringing over what another Excalidraw Desktop kept, once.
//!
//! The Iced app replaces the Tauri one and has a config directory of its
//! own. On its first start with that app's directory beside it, everything
//! there is copied: settings, themes, export choices, library, recent files
//! and the open drawings. The old directory is only ever read, so it stays
//! as a backup and the old app still finds its own state.
//!
//! What this app already has wins: the two ran side by side for a while, so
//! "first start" can find a directory in use. Nothing in it is replaced;
//! what is missing is added.

use crate::files::{readable, write_atomic};
use crate::recent::RecentEntry;
use crate::session::{SessionMeta, TabMeta};
use crate::store::{config_dir, ensure_private_dir, lock_existing, now, safe_id, sibling_dir};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Written when an import has been done, whatever it found, so that a shape
/// or drawing thrown away since does not come back on the next start.
const MARKER: &str = "imported.json";

/// A bound on anything read here, as `files` has for a drawing.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

/// What came over.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub drawings: usize,
    pub shapes: usize,
    pub themes: usize,
    pub settings: bool,
    /// What could not be brought over, and why. It is still where it was.
    pub problems: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Done before, or there is nothing to import from.
    Nothing,
    /// The other app is running and may be writing: asked again next start.
    Busy,
    Done(Report),
}

/// Imports from the config directory called `name`, beside this app's.
/// Called with this app's instance lock held, before anything is read.
pub fn once(name: &str) -> Outcome {
    once_at(&sibling_dir(name), &config_dir())
}

fn once_at(from: &Path, to: &Path) -> Outcome {
    if from == to || to.join(MARKER).exists() || !from.is_dir() {
        return Outcome::Nothing;
    }
    let Ok(_lock) = lock_existing(from) else {
        return Outcome::Busy;
    };
    let mut report = Report::default();
    let mut keep = |what: &str, result: Result<(), String>| {
        if let Err(e) = result {
            report.problems.push(format!("{what}: {e}"));
        }
    };
    let mut settings = false;
    let (mut themes, mut shapes, mut drawings) = (0, 0, 0);
    keep(
        "Settings",
        copy_missing(from, to, "settings.json").map(|copied| settings = copied),
    );
    keep(
        "Export choices",
        copy_missing(from, to, "export.json").map(drop),
    );
    keep("Themes", copy_themes(from, to).map(|n| themes = n));
    keep("Library", merge_library(from, to).map(|n| shapes = n));
    keep("Recent files", merge_recent(from, to));
    keep(
        "Open drawings",
        merge_session(from, to).map(|n| drawings = n),
    );
    // Even after a problem: the rest must not come back a second time.
    let marker = json!({ "from": from.to_string_lossy(), "at": now() });
    keep(
        "Remembering this was done",
        write_atomic(&to.join(MARKER), marker.to_string().as_bytes()),
    );
    Outcome::Done(Report {
        drawings,
        shapes,
        themes,
        settings,
        ..report
    })
}

/// A file's text, or `None` if there is no such file.
fn read(path: &Path) -> Result<Option<String>, String> {
    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        _ => readable(path, MAX_BYTES)?,
    }
    std::fs::read_to_string(path)
        .map(Some)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn read_json(path: &Path) -> Result<Option<Value>, String> {
    read(path)?
        .map(|text| serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display())))
        .transpose()
}

/// Copies a JSON file this app has none of. Whether it did.
fn copy_missing(from: &Path, to: &Path, name: &str) -> Result<bool, String> {
    if to.join(name).exists() || read_json(&from.join(name))?.is_none() {
        return Ok(false);
    }
    let text = read(&from.join(name))?.unwrap_or_default();
    write_atomic(&to.join(name), text.as_bytes())?;
    Ok(true)
}

/// The user's themes, as they are: one that does not parse is listed with
/// its reason by the app, as it was before.
fn copy_themes(from: &Path, to: &Path) -> Result<usize, String> {
    let Ok(entries) = std::fs::read_dir(from.join("themes")) else {
        return Ok(0);
    };
    let mut copied = 0;
    let mut failed = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        let Some(name) = path.file_name() else {
            continue;
        };
        let target = to.join("themes").join(name);
        if path.extension().is_none_or(|e| e != "json") || target.exists() {
            continue;
        }
        let done = read(&path).and_then(|text| match text {
            Some(text) => write_atomic(&target, text.as_bytes()),
            None => Ok(()),
        });
        match done {
            Ok(()) => copied += 1,
            Err(e) => failed.push(e),
        }
    }
    if failed.is_empty() {
        Ok(copied)
    } else {
        Err(failed.join("; "))
    }
}

/// A library's items: version 2's `libraryItems`, or version 1's `library`.
fn items(library: &Value) -> Option<&Vec<Value>> {
    library
        .get("libraryItems")
        .or_else(|| library.get("library"))?
        .as_array()
}

/// The elements of an item of either version.
fn elements(item: &Value) -> &Value {
    item.get("elements").unwrap_or(item)
}

/// Adds the shapes this app's library has not got, after its own. How many.
fn merge_library(from: &Path, to: &Path) -> Result<usize, String> {
    const NAME: &str = "library.excalidrawlib";
    let not_one = |dir: &Path| format!("{}: not a library", dir.join(NAME).display());
    let Some(theirs) = read_json(&from.join(NAME))? else {
        return Ok(0);
    };
    let theirs = items(&theirs).ok_or_else(|| not_one(from))?;
    let Some(mut library) = read_json(&to.join(NAME))? else {
        copy_missing(from, to, NAME)?;
        return Ok(theirs.len());
    };
    let ours = items(&library).ok_or_else(|| not_one(to))?;
    let ids: HashSet<&str> = ours.iter().filter_map(|i| i["id"].as_str()).collect();
    let new: Vec<Value> = theirs
        .iter()
        .filter(|item| !item["id"].as_str().is_some_and(|id| ids.contains(id)))
        .filter(|item| !ours.iter().any(|o| elements(o) == elements(item)))
        .cloned()
        .collect();
    if new.is_empty() {
        return Ok(0);
    }
    let n = new.len();
    let key = if library.get("libraryItems").is_some() {
        "libraryItems"
    } else {
        "library"
    };
    if let Some(list) = library[key].as_array_mut() {
        list.extend(new);
    }
    write_atomic(&to.join(NAME), library.to_string().as_bytes())?;
    Ok(n)
}

/// Both lists, newest first, each file once.
fn merge_recent(from: &Path, to: &Path) -> Result<(), String> {
    let list = |dir: &Path| -> Result<Vec<RecentEntry>, String> {
        let text = read(&dir.join("recent.json"))?;
        Ok(text
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default())
    };
    let theirs = list(from)?;
    if theirs.is_empty() {
        return Ok(());
    }
    let mut all = list(to)?;
    all.extend(theirs);
    all.sort_by_key(|e| std::cmp::Reverse(e.opened_at));
    let mut seen = HashSet::new();
    all.retain(|e| seen.insert(e.path.clone()));
    all.truncate(crate::recent::MAX_RECENT);
    let json = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
    write_atomic(&to.join("recent.json"), json.as_bytes())
}

fn meta(session: &Path) -> Result<Option<SessionMeta>, String> {
    read(&session.join("meta.json"))?
        .map(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
        .transpose()
}

/// Every open drawing of theirs, with the file its snapshot is in. A list
/// that is gone or cannot be read is made from the snapshots, all of them
/// unsaved, as `session::load` does.
fn open_drawings(session: &Path) -> (SessionMeta, Vec<(TabMeta, PathBuf)>) {
    let file = |id: &str| session.join(format!("{id}.excalidraw"));
    let listed = meta(session).ok().flatten();
    let mut meta = listed.clone().unwrap_or_default();
    let mut tabs: Vec<(TabMeta, PathBuf)> = meta
        .tabs
        .iter()
        .filter(|t| safe_id(&t.id).is_ok())
        .map(|t| (t.clone(), file(&t.id)))
        .collect();
    // One drawing from before there were tabs, under the name `load` gives it.
    let legacy = file("scene");
    if meta.tabs.is_empty() && legacy.exists() {
        let tab = TabMeta {
            id: crate::session::LEGACY_TAB_ID.into(),
            path: meta.path.clone(),
            dirty: meta.dirty || listed.is_none(),
        };
        tabs.push((tab, legacy.clone()));
    }
    if listed.is_none() {
        meta.clean_exit = false;
        let files = std::fs::read_dir(session).into_iter().flatten().flatten();
        let mut found: Vec<PathBuf> = files.map(|e| e.path()).filter(|p| *p != legacy).collect();
        found.sort();
        for path in found {
            let id = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if path.extension().is_some_and(|e| e == "excalidraw") && safe_id(id).is_ok() {
                let tab = TabMeta {
                    id: id.into(),
                    path: None,
                    dirty: true,
                };
                tabs.push((tab, path.clone()));
            }
        }
    }
    (meta, tabs)
}

/// Adds their open drawings after this app's. How many.
fn merge_session(from: &Path, to: &Path) -> Result<usize, String> {
    let (from, to) = (from.join("session"), to.join("session"));
    let (their_meta, theirs) = open_drawings(&from);
    if theirs.is_empty() {
        return Ok(0);
    }
    // A list of this app's own that cannot be read is left for `load`, which
    // recovers its snapshots; one written here would hide them.
    let ours = meta(&to)?;
    if ours.is_none() && open_drawings(&to).1.iter().any(|(_, file)| file.exists()) {
        return Err("this app's own list of open drawings is missing".into());
    }
    ensure_private_dir(&to)?;
    let mut merged = ours.unwrap_or(SessionMeta {
        clean_exit: true,
        ..Default::default()
    });
    let mut added = 0;
    let mut failed = Vec::new();
    for (mut tab, file) in theirs {
        if merged.tabs.iter().any(|t| t.id == tab.id) {
            continue;
        }
        if tab.path.is_some() && merged.tabs.iter().any(|t| t.path == tab.path) {
            // The same file is open here. As it is on disk, it needs no
            // second tab; with unsaved changes, those are kept as a drawing
            // of their own rather than set against this app's.
            if !tab.dirty {
                continue;
            }
            tab.path = None;
        }
        match read(&file) {
            Ok(Some(scene)) => {
                write_atomic(&to.join(format!("{}.excalidraw", tab.id)), scene.as_bytes())?;
                merged.tabs.push(tab);
                added += 1;
            }
            // Its snapshot is gone: `load` leaves such a tab out as well.
            Ok(None) => {}
            Err(e) => failed.push(e),
        }
    }
    if added > 0 {
        // Unsaved work after a crash of either app is asked about.
        merged.clean_exit &= their_meta.clean_exit;
        if merged.active.is_none() {
            merged.active = their_meta.active;
        }
        let json = serde_json::to_string_pretty(&merged).map_err(|e| e.to_string())?;
        write_atomic(&to.join("meta.json"), json.as_bytes())?;
    }
    if failed.is_empty() {
        Ok(added)
    } else {
        Err(failed.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dirs(PathBuf);

    impl Dirs {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir()
                .join(format!("excalidraw-import-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("old/session")).unwrap();
            std::fs::create_dir_all(root.join("new")).unwrap();
            Dirs(root)
        }
        fn old(&self) -> PathBuf {
            self.0.join("old")
        }
        fn new_dir(&self) -> PathBuf {
            self.0.join("new")
        }
        fn put(&self, name: &str, text: &str) {
            write_atomic(&self.0.join(name), text.as_bytes()).unwrap();
        }
        fn get(&self, name: &str) -> String {
            std::fs::read_to_string(self.0.join(name)).unwrap()
        }
        fn json(&self, name: &str) -> Value {
            serde_json::from_str(&self.get(name)).unwrap()
        }
        fn run(&self) -> Outcome {
            once_at(&self.old(), &self.new_dir())
        }
        fn done(&self) -> Report {
            match self.run() {
                Outcome::Done(report) => report,
                other => panic!("{other:?}"),
            }
        }
        /// Every file of the old directory with its contents.
        fn snapshot(&self) -> Vec<(PathBuf, Vec<u8>)> {
            let mut dirs = vec![self.old()];
            let mut out = Vec::new();
            while let Some(dir) = dirs.pop() {
                for path in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
                    if path.is_dir() {
                        dirs.push(path);
                    } else {
                        out.push((path.clone(), std::fs::read(&path).unwrap()));
                    }
                }
            }
            out.sort();
            out
        }
    }

    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const THEIRS: &str = r#"{"tabs":[
        {"id":"aaa","path":"/d/a.excalidraw","dirty":false},
        {"id":"bbb","path":null,"dirty":true},
        {"id":"gone","path":null,"dirty":true}],
        "active":"bbb","saved_at":5,"clean_exit":true}"#;

    fn full(name: &str) -> Dirs {
        let d = Dirs::new(name);
        d.put("old/settings.json", r#"{"theme":"nord"}"#);
        d.put("old/export.json", r#"{"scale":3}"#);
        d.put("old/themes/mine.json", r#"{"id":"mine"}"#);
        d.put("old/themes/notes.txt", "not a theme");
        d.put(
            "old/library.excalidrawlib",
            r#"{"type":"excalidrawlib","version":2,"libraryItems":[
                {"id":"x","elements":[{"id":"1"}]},{"id":"y","elements":[{"id":"2"}]}]}"#,
        );
        d.put(
            "old/recent.json",
            r#"[{"path":"/d/a","name":"a","opened_at":9},{"path":"/d/b","name":"b","opened_at":3}]"#,
        );
        d.put("old/session/meta.json", THEIRS);
        d.put("old/session/aaa.excalidraw", "A");
        d.put("old/session/bbb.excalidraw", "B");
        d
    }

    #[test]
    fn a_first_start_takes_everything_once_and_leaves_the_old_directory_alone() {
        let d = full("first");
        let before = d.snapshot();
        let report = d.done();
        assert_eq!(
            report,
            Report {
                drawings: 2,
                shapes: 2,
                themes: 1,
                settings: true,
                problems: vec![]
            }
        );
        for name in [
            "settings.json",
            "export.json",
            "themes/mine.json",
            "library.excalidrawlib",
        ] {
            assert_eq!(d.get(&format!("new/{name}")), d.get(&format!("old/{name}")));
        }
        assert!(!d.new_dir().join("themes/notes.txt").exists());
        assert_eq!(d.json("new/recent.json").as_array().unwrap().len(), 2);
        let m = d.json("new/session/meta.json");
        assert_eq!(m["tabs"].as_array().unwrap().len(), 2, "not the lost one");
        assert_eq!(
            (&m["active"], &m["clean_exit"]),
            (&json!("bbb"), &json!(true))
        );
        assert_eq!(d.get("new/session/bbb.excalidraw"), "B");
        assert_eq!(d.snapshot(), before);

        // Thrown away since, it stays away.
        std::fs::remove_file(d.new_dir().join("themes/mine.json")).unwrap();
        assert_eq!(d.run(), Outcome::Nothing);
        assert!(!d.new_dir().join("themes/mine.json").exists());
    }

    #[test]
    fn what_this_app_already_has_is_kept_and_added_to() {
        let d = full("merge");
        d.put("new/settings.json", r#"{"theme":"dracula"}"#);
        d.put("new/themes/mine.json", "ours");
        d.put(
            "new/library.excalidrawlib",
            r#"{"libraryItems":[{"id":"x","elements":[{"id":"ours"}]},{"id":"z","elements":[]}]}"#,
        );
        d.put(
            "new/recent.json",
            r#"[{"path":"/d/b","name":"b","opened_at":12}]"#,
        );
        d.put(
            "new/session/meta.json",
            r#"{"tabs":[{"id":"ccc","path":"/d/a.excalidraw","dirty":true}],"active":"ccc","clean_exit":true}"#,
        );
        d.put("new/session/ccc.excalidraw", "C");
        let report = d.done();
        assert_eq!(
            (
                report.drawings,
                report.shapes,
                report.themes,
                report.settings
            ),
            (1, 1, 0, false)
        );
        assert_eq!(d.json("new/settings.json")["theme"], "dracula");
        assert_eq!(d.get("new/themes/mine.json"), "ours");
        let library = d.json("new/library.excalidrawlib");
        let ids: Vec<_> = items(&library).unwrap().iter().map(|i| &i["id"]).collect();
        assert_eq!(ids, ["x", "z", "y"]);
        assert_eq!(library["libraryItems"][0]["elements"][0]["id"], "ours");
        let recent = d.json("new/recent.json");
        assert_eq!(
            (&recent[0]["path"], &recent[1]["path"]),
            (&json!("/d/b"), &json!("/d/a"))
        );
        let m = d.json("new/session/meta.json");
        let ids: Vec<_> = m["tabs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| &t["id"])
            .collect();
        assert_eq!(ids, ["ccc", "bbb"], "a.excalidraw is open already");
        assert_eq!(m["active"], "ccc");
    }

    #[test]
    fn unsaved_changes_to_a_file_open_in_both_come_over_as_their_own_drawing() {
        let d = Dirs::new("both");
        let tab = |id: &str| {
            format!(r#"{{"tabs":[{{"id":"{id}","path":"/d/a","dirty":true}}],"clean_exit":false}}"#)
        };
        d.put("old/session/meta.json", &tab("aaa"));
        d.put("old/session/aaa.excalidraw", "theirs");
        d.put(
            "new/session/meta.json",
            &tab("ccc").replace("false}", "true}"),
        );
        d.put("new/session/ccc.excalidraw", "ours");
        assert_eq!(d.done().drawings, 1);
        let m = d.json("new/session/meta.json");
        assert_eq!(m["tabs"][0]["path"], "/d/a");
        assert_eq!(m["tabs"][1]["path"], Value::Null);
        assert_eq!(m["clean_exit"], false, "so it is asked about");
        assert_eq!(d.get("new/session/ccc.excalidraw"), "ours");
    }

    #[test]
    fn a_list_that_cannot_be_read_and_one_from_before_tabs_still_give_drawings() {
        let d = Dirs::new("broken");
        d.put("old/session/meta.json", "{ not json");
        d.put("old/session/aaa.excalidraw", "A");
        assert_eq!(d.done().drawings, 1);
        let m = d.json("new/session/meta.json");
        assert_eq!(
            (&m["tabs"][0]["dirty"], &m["clean_exit"]),
            (&json!(true), &json!(false))
        );

        let d = Dirs::new("legacy");
        d.put(
            "old/session/meta.json",
            r#"{"path":"/d/old","dirty":false,"clean_exit":true}"#,
        );
        d.put("old/session/scene.excalidraw", "S");
        assert_eq!(d.done().drawings, 1);
        assert_eq!(d.get("new/session/restored.excalidraw"), "S");
        assert_eq!(d.json("new/session/meta.json")["tabs"][0]["path"], "/d/old");
    }

    #[test]
    fn one_part_that_fails_is_told_and_does_not_stop_the_others() {
        let d = full("problem");
        d.put("old/library.excalidrawlib", "{ not json");
        let report = d.done();
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        assert!(report.problems[0].starts_with("Library: "));
        assert_eq!((report.drawings, report.themes), (2, 1));
        assert!(!d.new_dir().join("library.excalidrawlib").exists());
        assert_eq!(d.run(), Outcome::Nothing);
    }

    #[test]
    fn nothing_is_taken_while_the_other_app_runs_or_from_nowhere() {
        use std::os::fd::AsRawFd;
        let d = full("busy");
        let lock = std::fs::File::create(d.old().join("instance.lock")).unwrap();
        // SAFETY: `flock` on a descriptor this test owns.
        assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) }, 0);
        assert_eq!(d.run(), Outcome::Busy);
        assert!(!d.new_dir().join("settings.json").exists());
        assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_UN) }, 0);
        assert!(matches!(d.run(), Outcome::Done(_)));

        let none = Dirs::new("none");
        std::fs::remove_dir_all(none.old()).unwrap();
        assert_eq!(none.run(), Outcome::Nothing);
        assert!(!none.new_dir().join(MARKER).exists());
    }
}
