//! The file, tab and session flow, run through `App::update` as the window
//! would, against a config directory of its own. One test, in order: the
//! config directory is process-wide.

use super::*;
use editor::Modifiers;
use excalidraw_desktop_core::store;

const NONE: Modifiers = Modifiers { shift: false, alt: false, ctrl: false };

fn boot(paths: Vec<PathBuf>) -> App {
    App::boot(Args { paths, ..Args::default() }).0
}

fn send(app: &mut App, m: Message) {
    let _ = app.update(m);
}

fn draw_rectangle(app: &mut App, at: [f64; 2]) {
    send(app, Message::Tool(Tool::Rectangle));
    send(app, Message::Input(Input::Down(at, NONE)));
    send(app, Message::Input(Input::Move([at[0] + 80.0, at[1] + 50.0], NONE)));
    send(app, Message::Input(Input::Up([at[0] + 80.0, at[1] + 50.0], NONE)));
}

fn autosave(app: &mut App) {
    send(app, Message::Autosave(Instant::now() + session::QUIET * 2));
}

fn meta(dir: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(dir.join("session/meta.json")).unwrap()).unwrap()
}

fn rectangles(json: &str) -> usize {
    scene::Scene::parse(json).unwrap().elements.iter().filter(|e| e.kind == scene::Kind::Rectangle && !e.is_deleted).count()
}

#[test]
fn files_tabs_autosave_recovery_and_quit() {
    let tmp = std::env::temp_dir().join(format!("excalidraw-iced-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("config")).unwrap();
    std::env::set_var("XDG_CONFIG_HOME", tmp.join("config"));
    store::set_app_dir(APP_DIR);
    let dir = store::config_dir();
    store::ensure_private_dir(&dir).unwrap();
    let a = tmp.join("a.excalidraw");
    std::fs::write(&a, doc::EMPTY).unwrap();
    let a = std::fs::canonicalize(&a).unwrap();

    // A first run, with a drawing named on the command line.
    let mut app = boot(vec![a.clone()]);
    assert!(app.prompt.is_none());
    assert_eq!(app.tabs.len(), 1, "the drawing takes the place of the blank tab");
    assert_eq!(app.tab().path.as_deref(), Some(a.as_path()));
    assert_eq!(meta(&dir)["clean_exit"], false, "a running session is not clean");
    assert_eq!(app.recent.len(), 1);

    // Drawing makes it dirty; a pause autosaves it, to the session only.
    draw_rectangle(&mut app, [0.0, 0.0]);
    assert!(app.tab().dirty());
    autosave(&mut app);
    let id_a = app.tab().id.clone();
    assert_eq!(rectangles(&std::fs::read_to_string(dir.join(format!("session/{id_a}.excalidraw"))).unwrap()), 1);
    assert_eq!(rectangles(&std::fs::read_to_string(&a).unwrap()), 0, "never to the drawing's own file");

    // A failed autosave is tried again, not forgotten (IR-2): a directory
    // where the snapshot goes, so the write fails; then out of the way.
    let snapshot_file = dir.join(format!("session/{id_a}.excalidraw"));
    let snapshot_a = || rectangles(&std::fs::read_to_string(&snapshot_file).unwrap());
    draw_rectangle(&mut app, [0.0, 100.0]);
    std::fs::remove_file(&snapshot_file).unwrap();
    std::fs::create_dir_all(snapshot_file.join("in-the-way")).unwrap();
    autosave(&mut app);
    assert!(app.status.as_deref().is_some_and(|s| s.starts_with("Autosave failed")), "{:?}", app.status);
    assert!(app.tab().unsnapshotted(), "still to be written");
    assert!(app.last_change.is_some(), "and the clock set to try again");
    std::fs::remove_dir_all(&snapshot_file).unwrap();
    autosave(&mut app);
    assert!(!app.tab().unsnapshotted());
    assert_eq!(snapshot_a(), 2);
    // A change made while a snapshot is being written stays to be written.
    draw_rectangle(&mut app, [0.0, 200.0]);
    let pending = session::prepare(&mut app, &HashSet::new());
    draw_rectangle(&mut app, [0.0, 300.0]);
    let taken = pending.taken.clone();
    let result = session::write(pending, &app.allowed, &app.session_ended);
    session::written(&mut app, &taken, result);
    assert_eq!(snapshot_a(), 3, "what was taken is written");
    assert!(app.tab().unsnapshotted(), "the later change is not marked written");
    autosave(&mut app);
    assert_eq!(snapshot_a(), 4);
    // Undone, so the rest of this test sees one rectangle on this tab.
    for _ in 0..3 {
        send(&mut app, Message::Undo);
    }
    autosave(&mut app);
    assert_eq!(snapshot_a(), 1);

    // A second, untitled tab with its own drawing.
    send(&mut app, Message::NewTab);
    assert_eq!((app.tabs.len(), app.active), (2, 1));
    draw_rectangle(&mut app, [0.0, 0.0]);
    draw_rectangle(&mut app, [200.0, 0.0]);
    autosave(&mut app);
    let m = meta(&dir);
    assert_eq!(m["tabs"].as_array().unwrap().len(), 2);
    assert_eq!(m["tabs"][1]["dirty"], true);

    // Ctrl+W on a dirty tab asks; Escape cancels and keeps it.
    let ctrl = keyboard::Modifiers::CTRL;
    let press = |key: Key, modifiers| {
        Message::Key(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    };
    send(&mut app, press(Key::Character("w".into()), ctrl));
    assert!(matches!(app.prompt, Some(Prompt::Unsaved { then: After::Close, .. })));
    send(&mut app, press(Key::Named(Named::Escape), keyboard::Modifiers::empty()));
    assert!(app.prompt.is_none());
    assert_eq!(app.tabs.len(), 2);

    // The File menu stays open while the clocks tick and the pointer moves,
    // and a click on the drawing only closes it.
    send(&mut app, Message::ToggleMenu(Menu::File));
    autosave(&mut app);
    send(&mut app, Message::Input(Input::Move([5.0, 5.0], NONE)));
    assert_eq!(app.menu, Some(Menu::File));
    let before = app.tab().doc.editor.scene.elements.len();
    send(&mut app, Message::Input(Input::Down([300.0, 300.0], NONE)));
    send(&mut app, Message::Input(Input::Up([300.0, 300.0], NONE)));
    assert_eq!(app.menu, None);
    assert_eq!(app.tab().doc.editor.scene.elements.len(), before);

    // Ctrl+Tab and Ctrl+1 move between tabs.
    send(&mut app, press(Key::Named(Named::Tab), ctrl));
    assert_eq!(app.active, 0);
    send(&mut app, press(Key::Character("2".into()), ctrl));
    assert_eq!(app.active, 1);

    // The run dies: no clean exit. The next launch asks, and recovers.
    drop(app);
    let mut app = boot(Vec::new());
    let Some(Prompt::Recover { what, .. }) = &app.prompt else { panic!("expected the recovery question") };
    assert_eq!(what, "2 drawings were");
    send(&mut app, Message::Answer(Answer::Save));
    assert!(app.prompt.is_none());
    assert_eq!(app.tabs.len(), 2);
    assert!(app.tabs.iter().all(Tab::dirty), "recovered work is still unsaved");
    assert_eq!(rectangles(&app.tabs[0].doc.editor.scene.to_file_json()), 1);
    assert_eq!(rectangles(&app.tabs[1].doc.editor.scene.to_file_json()), 2);

    // It dies again, and this time the unsaved work is turned down: the
    // snapshot is replaced by what the file has, so a third crash does not
    // bring the discarded work back as saved.
    let snapshots: Vec<(PathBuf, String)> = std::fs::read_dir(dir.join("session")).unwrap().flatten().map(|f| (f.path(), std::fs::read_to_string(f.path()).unwrap())).collect();
    drop(app);
    let mut app = boot(Vec::new());
    send(&mut app, Message::Answer(Answer::Discard));
    assert_eq!(app.tabs.len(), 1, "the untitled one is gone");
    drop(app);
    let app = boot(Vec::new());
    assert!(app.prompt.is_none());
    assert_eq!(rectangles(&app.tab().doc.editor.scene.to_file_json()), 0, "as the file is");
    drop(app);
    // Back to the crash, for the rest of this test.
    for (path, text) in snapshots {
        std::fs::write(path, text).unwrap();
    }
    let mut app = boot(Vec::new());
    send(&mut app, Message::Answer(Answer::Save));
    assert_eq!(app.tabs.len(), 2);

    // Ctrl+S saves the titled drawing in place.
    send(&mut app, Message::SelectTab(0));
    send(&mut app, press(Key::Character("s".into()), ctrl));
    assert!(!app.tab().dirty());
    assert_eq!(rectangles(&std::fs::read_to_string(&a).unwrap()), 1);

    // More on it, then quit, discarding everything: the file stays as
    // saved, the untitled drawing goes, and the session is clean.
    draw_rectangle(&mut app, [0.0, 200.0]);
    send(&mut app, Message::Quit);
    let Some(Prompt::Unsaved { title, then: After::Quit, .. }) = &app.prompt else { panic!("expected a question") };
    assert_eq!(title, "a.excalidraw");
    send(&mut app, Message::Answer(Answer::Discard));
    let Some(Prompt::Unsaved { title, .. }) = &app.prompt else { panic!("expected a second question") };
    assert_eq!(title, "Untitled");
    send(&mut app, Message::Answer(Answer::Discard));
    assert!(app.prompt.is_none());
    let m = meta(&dir);
    assert_eq!(m["clean_exit"], true);
    assert_eq!(m["tabs"].as_array().unwrap().len(), 1, "the discarded untitled drawing is gone");
    assert_eq!(m["tabs"][0]["dirty"], false);
    assert_eq!(rectangles(&std::fs::read_to_string(&a).unwrap()), 1);
    // A write still in flight when the session ended never lands after it
    // (the clean-exit mark would be lost, and a dead run's tabs come back).
    app.tabs[0].touch();
    let pending = session::prepare(&mut app, &HashSet::new());
    assert!(!pending.taken.is_empty());
    assert_eq!(session::write(pending, &app.allowed, &app.session_ended), Ok(()));
    assert_eq!(meta(&dir)["clean_exit"], true);

    // A clean session comes back without a question, as the files are.
    drop(app);
    let mut app = boot(Vec::new());
    assert!(app.prompt.is_none());
    assert_eq!(app.tabs.len(), 1);
    assert!(!app.tab().dirty());
    assert_eq!(rectangles(&app.tab().doc.editor.scene.to_file_json()), 1);

    // Handed over from a second launch: opened in a new tab; again, brought
    // forward. A file that is not a drawing is an error said once.
    let b = tmp.join("b.excalidraw");
    std::fs::write(&b, doc::EMPTY).unwrap();
    let bad = tmp.join("bad.excalidraw");
    std::fs::write(&bad, "not json").unwrap();
    send(&mut app, Message::HandedOver(vec![b.clone()]));
    assert_eq!((app.tabs.len(), app.active), (2, 1));
    send(&mut app, Message::SelectTab(0));
    send(&mut app, Message::HandedOver(vec![b.clone()]));
    assert_eq!((app.tabs.len(), app.active), (2, 1));
    send(&mut app, Message::OpenPath(bad.clone()));
    assert!(matches!(app.prompt, Some(Prompt::Error(_))));
    assert_eq!(app.tabs.len(), 2);
    // Handed over while that dialog is up (IR-1): opened behind it, not
    // held for good; a second error joins the one showing (IR-6).
    let d = tmp.join("d.excalidraw");
    std::fs::write(&d, doc::EMPTY).unwrap();
    send(&mut app, Message::HandedOver(vec![d.clone(), bad.clone()]));
    assert_eq!(app.tabs.len(), 3);
    assert!(app.pending_open.is_empty());
    assert!(matches!(&app.prompt, Some(Prompt::Error(e)) if e.matches("Could not open").count() == 2), "{:?}", app.prompt.as_ref().map(|_| ()));
    send(&mut app, Message::Answer(Answer::Cancel));
    assert!(app.prompt.is_none());
    // An error while another kind of dialog is up waits for it to close.
    draw_rectangle(&mut app, [0.0, 0.0]);
    { let id = app.tab().id.clone(); send(&mut app, Message::CloseTab(id)); }
    assert!(matches!(app.prompt, Some(Prompt::Unsaved { .. })));
    send(&mut app, Message::HandedOver(vec![bad]));
    assert!(matches!(app.prompt, Some(Prompt::Unsaved { .. })), "the question is not replaced");
    send(&mut app, Message::Answer(Answer::Discard));
    assert!(matches!(&app.prompt, Some(Prompt::Error(e)) if e.contains("Could not open")));
    send(&mut app, Message::Answer(Answer::Cancel));
    assert_eq!(app.tabs.len(), 2);

    // Closing the last tab leaves an empty one.
    { let id = app.tabs[1].id.clone(); send(&mut app, Message::CloseTab(id)); }
    { let id = app.tabs[0].id.clone(); send(&mut app, Message::CloseTab(id)); }
    assert_eq!(app.tabs.len(), 1);
    assert!(app.tab().path.is_none() && app.tab().doc.is_blank());

    // Save As refuses a file open in another tab.
    send(&mut app, Message::OpenPath(a.clone()));
    send(&mut app, Message::NewTab);
    let id = app.tab().id.clone();
    send(&mut app, Message::SaveAsPicked(id.clone(), Some(a.clone()), None));
    assert!(matches!(app.prompt, Some(Prompt::Error(_))));
    send(&mut app, Message::Answer(Answer::Cancel));
    // And adds the extension a name without one is missing.
    send(&mut app, Message::SaveAsPicked(id, Some(tmp.join("c")), None));
    assert!(tmp.join("c.excalidraw").is_file());
    assert_eq!(app.tab().title(), "c.excalidraw");

    // --- themes. Following the desktop (the default): its light theme until
    // it turns dark.
    use theme_editor::Edit;
    assert_eq!(app.themes.chosen().id, "kanagawa-lotus");
    send(&mut app, Message::SystemDark(true));
    assert_eq!(app.themes.chosen().id, "kanagawa-wave");

    // New elements draw in the theme's stroke; a colour picked by hand
    // survives a change of theme, the theme's own does not.
    draw_rectangle(&mut app, [0.0, 0.0]);
    let last = |app: &App| app.tab().doc.editor.scene.visible().last().unwrap().stroke_color.clone();
    assert_eq!(last(&app), "#DCD7BA");
    app.tab_mut().doc.editor.style.stroke_color = "#ff0000".into();
    send(&mut app, Message::SelectTheme("nord".into()));
    assert_eq!(app.tab().doc.editor.style.stroke_color, "#ff0000");
    app.tab_mut().doc.editor.style.stroke_color = "#d8dee9".into();
    send(&mut app, Message::SelectTheme("dracula".into()));
    assert_eq!(app.tab().doc.editor.style.stroke_color, "#f8f8f2");
    // What arrowheads are filled with changes too, an old arrow's included.
    let shown = |app: &App| app.tab().doc.layers.canvas_css.clone();
    assert_eq!(shown(&app), "#282a36");
    let settings: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join("settings.json")).unwrap()).unwrap();
    assert_eq!(settings["theme"], "dracula");

    // A saved drawing carries the theme's canvas colour, as Tauri's do.
    send(&mut app, Message::Save);
    let saved = scene::Scene::parse(&std::fs::read_to_string(tmp.join("c.excalidraw")).unwrap()).unwrap();
    assert_eq!(saved.view_background_color(), Some("#282a36"));

    // The editor paints its draft, a half-typed colour as it was, and
    // nothing is kept until Save.
    send(&mut app, Message::Theme(Edit::Open));
    assert_eq!(app.panel.as_ref().unwrap().draft.id, "dracula");
    send(&mut app, Message::Theme(Edit::Color(5, "#12".into())));
    assert_eq!(app.look().accent, theme::color("#bd93f9"));
    send(&mut app, Message::Theme(Edit::Color(5, " #ff00aa".into())));
    assert_eq!(app.look().accent, theme::color("#ff00aa"));
    assert_eq!(app.themes.chosen().colors.accent, "#bd93f9");
    // Closing with changes asks; keeping them goes on editing.
    send(&mut app, Message::Theme(Edit::Close));
    assert!(matches!(app.prompt, Some(Prompt::DiscardTheme { .. })));
    send(&mut app, Message::Answer(Answer::Cancel));
    assert!(app.panel.is_some());
    // Save as new: a fresh id, the original left alone, and it is put on.
    send(&mut app, Message::Theme(Edit::Name("My Dracula".into())));
    send(&mut app, Message::Theme(Edit::SaveAsNew));
    let file = dir.join("themes/my-dracula.json");
    let written = theme::parse(&serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap()).unwrap();
    assert_eq!((written.name.as_str(), written.colors.accent.as_str()), ("My Dracula", "#ff00aa"));
    assert_eq!(app.themes.settings.theme, "my-dracula");
    assert!(!app.panel.as_ref().unwrap().modified());
    assert_eq!(app.themes.find("dracula").unwrap().colors.accent, "#bd93f9");
    // Delete asks first; then the file goes, and so does the editor.
    send(&mut app, Message::Theme(Edit::Delete));
    assert!(matches!(app.prompt, Some(Prompt::DeleteTheme { .. })));
    send(&mut app, Message::Answer(Answer::Confirm));
    assert!(!file.exists() && app.panel.is_none());

    // Reload says what it skipped, and why.
    std::fs::write(dir.join("themes/broken.json"), "{").unwrap();
    std::fs::write(dir.join("themes/misnamed.json"), theme::serialize(&theme::PRESETS[2])).unwrap();
    send(&mut app, Message::ReloadThemes);
    let Some(Prompt::Info(text)) = &app.prompt else { panic!("expected what Reload found") };
    assert!(text.starts_with("Loaded 0 user themes from "), "{text}");
    assert!(text.contains("broken.json: ") && text.contains("so it has to be named nord.json"), "{text}");
    send(&mut app, Message::Answer(Answer::Cancel));

    // Export: the choices are remembered in export.json, as Tauri's are.
    use exporting::{Choice, Kind};
    send(&mut app, Message::ExportChoice(Choice::Embed));
    send(&mut app, Message::ExportChoice(Choice::Scale(1)));
    let prefs = excalidraw_desktop_core::settings::load_export_preferences();
    assert!(prefs.embed_scene && prefs.scale == 1 && !prefs.transparent);
    // The selection, with nothing selected, is a question answered first.
    app.tab_mut().doc.editor.selection.clear();
    send(&mut app, Message::Export(Kind::PngSelection));
    assert!(matches!(&app.prompt, Some(Prompt::Error(e)) if e.contains("Select something")));
    send(&mut app, Message::Answer(Answer::Cancel));
    // The image carries the drawing, on the theme's canvas.
    send(&mut app, Message::SelectTheme("dracula".into()));
    let png = app.job(false).unwrap().bytes(Kind::Png).unwrap();
    let inside = scene::Scene::parse(&export::decode_png(&png).expect("embedded")).unwrap();
    assert_eq!(inside.view_background_color(), Some("#282a36"));
    assert_eq!(inside.visible().count(), app.tab().doc.editor.scene.visible().count());
    let svg = String::from_utf8(app.job(false).unwrap().bytes(Kind::Svg).unwrap()).unwrap();
    assert!(svg.contains(r##"fill="#282a36"/>"##) && export::decode_svg(&svg).is_some());

    // The library: a first run starts with the ER shapes; sets merge
    // without doubles; it is all saved where the Tauri app keeps it.
    use library::{Msg, Set};
    let lib_file = dir.join("library.excalidrawlib");
    assert_eq!(app.library.items.len(), 15);
    assert!(!lib_file.exists(), "nothing written until something changes");
    send(&mut app, Message::Library(Msg::AddSet(Set::Er)));
    assert_eq!(app.library.items.len(), 15, "already there");
    send(&mut app, Message::Library(Msg::AddSet(Set::Wave)));
    assert_eq!(app.library.items.len(), 44);
    assert!(app.library.open);
    let saved = library::parse(&std::fs::read_to_string(&lib_file).unwrap()).unwrap();
    assert_eq!(saved.len(), 44);
    assert_eq!(library::name(&saved[0]), Some("Kanagawa Wave · Table"), "new items first");
    // An item goes on the drawing as new elements, selected.
    let before = app.tab().doc.editor.scene.visible().count();
    let first = library::id(&app.library.items[0]).to_owned();
    send(&mut app, Message::Library(Msg::Insert(first.clone())));
    let added = app.tab().doc.editor.scene.visible().count() - before;
    assert!(added > 1 && app.tab().doc.editor.selection.len() == added);
    // The selection back into the library, as a new item.
    send(&mut app, Message::Library(Msg::AddSelection));
    assert_eq!(app.library.items.len(), 45);
    // Removing asks first.
    send(&mut app, Message::Library(Msg::Remove(first.clone())));
    assert!(matches!(app.prompt, Some(Prompt::RemoveLibraryItems { .. })));
    send(&mut app, Message::Answer(Answer::Confirm));
    assert_eq!(app.library.items.len(), 44);
    assert_eq!(library::parse(&std::fs::read_to_string(&lib_file).unwrap()).unwrap().len(), 44);
    // An old (version 1) library file imports; a broken one says why.
    let v1 = tmp.join("old.excalidrawlib");
    std::fs::write(&v1, r#"{"type":"excalidrawlib","version":1,"library":[[{"type":"rectangle","id":"x","x":0,"y":0,"width":10,"height":10}]]}"#).unwrap();
    let bad = tmp.join("bad.excalidrawlib");
    std::fs::write(&bad, "{").unwrap();
    send(&mut app, Message::Library(Msg::Imported(vec![v1, bad])));
    assert_eq!(app.library.items.len(), 45);
    assert!(matches!(&app.prompt, Some(Prompt::Error(e)) if e.contains("bad.excalidrawlib")));
    send(&mut app, Message::Answer(Answer::Cancel));
    // A library file that cannot be read is never written over.
    std::fs::write(&lib_file, "not json").unwrap();
    let (broken, problem) = library::Library::load(true);
    assert!(problem.is_some() && broken.items.is_empty());
    app.library = broken;
    send(&mut app, Message::Library(Msg::AddSet(Set::Lotus)));
    assert_eq!(app.library.items.len(), 29, "added, in memory");
    assert_eq!(std::fs::read_to_string(&lib_file).unwrap(), "not json");
    assert!(app.status.as_deref().is_some_and(|s| s.contains("not saved")), "{:?}", app.status);

    // A clean session whose snapshot cannot be read (IR-5): the copy is
    // kept, and the next launch says where, alongside the library's error.
    send(&mut app, Message::OpenPath(a.clone()));
    send(&mut app, Message::Quit);
    while matches!(app.prompt, Some(Prompt::Unsaved { .. })) {
        send(&mut app, Message::Answer(Answer::Discard));
    }
    assert_eq!(meta(&dir)["clean_exit"], true);
    let id = meta(&dir)["tabs"].as_array().unwrap().iter().find(|t| t["path"] == a.to_str().unwrap()).unwrap()["id"].as_str().unwrap().to_owned();
    std::fs::write(dir.join("session").join(format!("{id}.excalidraw")), "not json").unwrap();
    drop(app);
    let app = boot(Vec::new());
    let Some(Prompt::Error(e)) = &app.prompt else { panic!("expected an error") };
    assert!(e.contains("was kept at"), "{e}");
    assert!(e.contains("library"), "both problems are said: {e}");
    assert!(dir.join("session/unreadable").read_dir().unwrap().next().is_some());

    let _ = std::fs::remove_dir_all(&tmp);
}

/// The properties panel through `App::update`, in a development run (no
/// config directory).
#[test]
fn the_properties_panel() {
    use properties::{Layer, Msg, Popup};
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    assert!(properties::view(&app).is_none(), "nothing to show yet");
    draw_rectangle(&mut app, [0.0, 0.0]);
    draw_rectangle(&mut app, [200.0, 0.0]);
    let ed = |app: &App| app.tab().doc.editor.selection.clone();
    let last = ed(&app)[0].clone();
    assert!(properties::view(&app).is_some(), "a selection shows it");

    send(&mut app, Message::Props(Msg::Set(editor::Prop::StrokeColor("#2f9e44".into()))));
    let stroke = |app: &App, id: &str| app.tab().doc.editor.scene.by_id(id).unwrap().stroke_color.clone();
    assert_eq!(stroke(&app, &last), "#2f9e44");

    // The palette: opened with the colour in its hex field, typed into.
    send(&mut app, Message::Props(Msg::Popup(Popup::Stroke)));
    assert_eq!((app.popup, app.hex.as_str()), (Some(Popup::Stroke), "2f9e44"));
    send(&mut app, Message::Props(Msg::Hex("#ab".into())));
    assert_eq!(stroke(&app, &last), "#2f9e44", "half a colour changes nothing");
    send(&mut app, Message::Props(Msg::Hex("#abc".into())));
    assert_eq!(stroke(&app, &last), "#abc");
    assert_eq!(app.hex, "abc");
    // Escape closes the popup before anything else.
    let esc = Message::Key(keyboard::Event::KeyPressed {
        key: Key::Named(Named::Escape),
        modified_key: Key::Named(Named::Escape),
        physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: None,
        repeat: false,
    });
    send(&mut app, esc.clone());
    assert_eq!(app.popup, None);
    assert_eq!(ed(&app), vec![last.clone()], "the selection stays");

    // Layers and actions.
    send(&mut app, Message::Props(Msg::Layer(Layer::ToBack)));
    assert_eq!(app.tab().doc.editor.scene.order()[0], last);
    send(&mut app, Message::Props(Msg::Duplicate));
    let copy = ed(&app)[0].clone();
    assert_ne!(copy, last);
    send(&mut app, Message::Props(Msg::Delete));
    assert!(app.tab().doc.editor.scene.by_id(&copy).is_none_or(|e| e.is_deleted));

    // Ctrl+Alt+C on one, Ctrl+Alt+V on the other.
    let key = |c: &str, modifiers| {
        Message::Key(keyboard::Event::KeyPressed {
            key: Key::Character(c.into()),
            modified_key: Key::Character(c.into()),
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    };
    let ctrl_alt = keyboard::Modifiers::CTRL | keyboard::Modifiers::ALT;
    app.tab_mut().doc.editor.selection = vec![last.clone()];
    send(&mut app, key("c", ctrl_alt));
    assert_eq!(app.status.as_deref(), Some("Copied styles"));
    let other = app.tab().doc.editor.scene.visible().map(|e| e.id.clone()).find(|id| *id != last).unwrap();
    app.tab_mut().doc.editor.selection = vec![other.clone()];
    send(&mut app, key("v", ctrl_alt));
    assert_eq!(stroke(&app, &other), "#abc");

    // Plain text pasted: a text per line, selected.
    send(&mut app, Message::Paste(Some("first\nsecond".into())));
    let texts: Vec<String> = ed(&app);
    assert_eq!(texts.len(), 2);
    assert!(texts.iter().all(|id| app.tab().doc.editor.scene.by_id(id).is_some_and(|e| e.text.is_some())));
}

#[test]
fn pasted_cells_are_offered_as_charts() {
    let cells = "Month\tSales\nJan\t3\nFeb\t5";
    let paste = |app: &mut App| send(app, Message::Paste(Some(cells.into())));
    let on_canvas = |app: &App, kind: scene::Kind| app.tab().doc.editor.scene.visible().filter(|e| e.kind == kind).count();
    let mut app = blank();
    paste(&mut app);
    assert!(matches!(&app.prompt, Some(Prompt::Chart(c)) if c.kind() == editor::Chart::Bar));
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 0, "nothing until one is chosen");
    // A picture of an earlier paste is not this one's.
    send(&mut app, Message::Chart(charts::Msg::Pictures(-1, vec![(1, 1, vec![0; 4])])));
    assert!(matches!(&app.prompt, Some(Prompt::Chart(c)) if !c.drawn()));
    send(&mut app, Message::Answer(Answer::Cancel));
    assert!(app.prompt.is_none());
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 0);

    // The other one, by the keyboard; it is then the first choice.
    paste(&mut app);
    send(&mut app, Message::Chart(charts::Msg::Other));
    send(&mut app, Message::Chart(charts::Msg::Enter));
    assert!(app.prompt.is_none());
    assert_eq!((on_canvas(&app, scene::Kind::Ellipse), on_canvas(&app, scene::Kind::Rectangle)), (2, 0));
    let editor = &app.tab().doc.editor;
    assert_eq!(editor.selection.len(), editor.scene.visible().count());
    let stroke = app.active_theme().colors.stroke;
    assert!(editor.scene.visible().all(|e| e.stroke_color == stroke), "in the theme's colour, to be seen on its canvas");
    paste(&mut app);
    assert!(matches!(&app.prompt, Some(Prompt::Chart(c)) if c.kind() == editor::Chart::Line));
    send(&mut app, Message::Chart(charts::Msg::Pick(editor::Chart::Bar)));
    assert_eq!(on_canvas(&app, scene::Kind::Rectangle), 2);

    // As the text it is, from the dialog or with Ctrl+Shift+V.
    let mut app = blank();
    paste(&mut app);
    send(&mut app, Message::Chart(charts::Msg::Text));
    assert!(app.prompt.is_none());
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 3, "a text a line");
    send(&mut app, Message::PastePlain(Some(cells.into())));
    assert!(app.prompt.is_none());
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 4);
}

#[test]
fn a_pasted_flowchart_is_drawn() {
    let mut app = blank();
    let text = "graph TD\n A[One] -->|yes| B{Two}";
    send(&mut app, Message::Paste(Some(text.into())));
    assert!(app.status.is_some(), "being drawn on another thread");
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 0);
    let made = app.tab().doc.editor.diagram(text).unwrap().draw("#abc");
    let tab = app.tab().id.clone();
    // It goes where it was pasted, though another tab is in view by now.
    send(&mut app, Message::NewTab);
    send(&mut app, Message::DiagramReady(tab, Ok(made), [100.0, 50.0]));
    assert!(app.status.is_none());
    assert_eq!((app.tab().doc.editor.scene.visible().count(), app.tabs[0].doc.editor.scene.visible().count()), (0, 6));
    assert!(app.tabs[0].dirty());
    // To a tab closed since, to nothing.
    send(&mut app, Message::DiagramReady("gone".into(), Err(text.into()), [0.0, 0.0]));
    assert!(app.status.is_some());

    // What cannot be read is the text it is, and says where; so is another
    // kind of diagram, and Ctrl+Shift+V.
    let mut app = blank();
    send(&mut app, Message::Paste(Some("graph TD\n A --> [".into())));
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 2, "a text a line");
    assert!(app.status.as_deref().is_some_and(|s| s.contains("line 2")), "{:?}", app.status);
    send(&mut app, Message::Paste(Some("mindmap".into())));
    send(&mut app, Message::PastePlain(Some(text.into())));
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 4);
    send(&mut app, Message::Paste(Some("mindmap\n  root((a))".into())));
    assert!(app.status.as_deref().is_some_and(|s| s.contains("mindmap diagrams are not supported")), "{:?}", app.status);
    // It goes when there was time to read it, unless it is of something
    // still being done.
    let later = |s| std::time::Instant::now() + std::time::Duration::from_secs(s);
    send(&mut app, Message::Autosave(later(5)));
    assert!(app.status.is_some());
    send(&mut app, Message::Autosave(later(9)));
    assert!(app.status.is_none());
    app.status = Some("Exporting…".into());
    send(&mut app, Message::Autosave(later(99)));
    assert!(app.status.is_some());
}

#[test]
fn links_through_the_app() {
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    draw_rectangle(&mut app, [0.0, 0.0]);
    let id = app.tab().doc.editor.selection[0].clone();
    send(&mut app, Message::EditLink);
    assert!(matches!(app.prompt, Some(Prompt::Link { .. })));
    send(&mut app, Message::LinkDraft(format!("https://excalidraw.com/?element={id}")));
    send(&mut app, Message::Answer(Answer::Confirm));
    assert!(app.prompt.is_none());
    assert!(app.tab().doc.editor.scene.by_id(&id).unwrap().link.as_deref().unwrap().ends_with(&id));

    // Its icon, clicked with the element not selected, brings it into view
    // and does not start a gesture.
    app.tab_mut().doc.editor.selection.clear();
    let e = app.tab().doc.editor.scene.by_id(&id).unwrap().clone();
    let [x, y, w, h] = editor::link_handle(&e, f64::from(app.tab().view.zoom));
    app.tab_mut().view = View { pan: iced::Vector::new(5000.0, 5000.0), zoom: 1.0 };
    send(&mut app, Message::Input(Input::Down([x + w / 2.0, y + h / 2.0], NONE)));
    send(&mut app, Message::Input(Input::Up([x + w / 2.0, y + h / 2.0], NONE)));
    assert_ne!(app.tab().view.pan.x, 5000.0, "scrolled to it");
    assert!(app.tab().doc.editor.selection.is_empty());

    // A script link is cleaned and never opened.
    app.tab_mut().doc.editor.selection = vec![id.clone()];
    send(&mut app, Message::EditLink);
    send(&mut app, Message::LinkDraft("javascript:alert(1)".into()));
    send(&mut app, Message::Answer(Answer::Confirm));
    assert_eq!(app.tab().doc.editor.scene.by_id(&id).unwrap().link.as_deref(), Some("about:blank"));
    app.follow_link("about:blank");
    assert!(app.status.as_deref().is_some_and(|s| s.starts_with("Only web and mail links")));
    // Remove.
    send(&mut app, Message::EditLink);
    send(&mut app, Message::Answer(Answer::Discard));
    assert_eq!(app.tab().doc.editor.scene.by_id(&id).unwrap().link, None);
}

#[test]
fn the_right_click_menu_and_the_grid() {
    use context_menu::Action;
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    draw_rectangle(&mut app, [0.0, 0.0]);
    let id = app.tab().doc.editor.selection[0].clone();
    app.tab_mut().doc.editor.selection.clear();
    // On its outline: it is selected, and the menu is the selection's.
    send(&mut app, Message::Input(Input::Context([0.0, 25.0], Point::new(10.0, 10.0))));
    assert_eq!(app.context, Some(Point::new(10.0, 10.0)));
    assert_eq!(app.tab().doc.editor.selection, vec![id.clone()]);
    assert!(context_menu::view(&app).is_some());
    send(&mut app, Message::Context(Action::Lock));
    assert!(app.context.is_none(), "an entry closes it");
    assert!(app.tab().doc.editor.selection_locked());
    // On nothing: the selection goes; the canvas menu offers Unlock all.
    send(&mut app, Message::Input(Input::Context([500.0, 500.0], Point::new(10.0, 10.0))));
    assert!(app.tab().doc.editor.selection.is_empty());
    send(&mut app, Message::Context(Action::UnlockAll));
    assert_eq!(app.tab().doc.editor.selection, vec![id.clone()]);
    // A click away closes it and does nothing else.
    send(&mut app, Message::Input(Input::Context([500.0, 500.0], Point::new(10.0, 10.0))));
    send(&mut app, Message::Input(Input::Down([0.0, 25.0], NONE)));
    send(&mut app, Message::Input(Input::Up([0.0, 25.0], NONE)));
    assert!(app.context.is_none());
    assert!(app.tab().doc.editor.selection.is_empty(), "the click did not select");
    // The grid, from the menu and from Ctrl+'.
    send(&mut app, Message::Context(Action::ToggleGrid));
    assert_eq!(app.tab().doc.editor.grid_size(), Some(20.0));
}

#[test]
fn zoom_buttons_step_by_a_tenth() {
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    send(&mut app, Message::Zoom(zoom::Zoom::Reset));
    assert_eq!(app.tab().view.zoom, 1.0);
    send(&mut app, Message::Zoom(zoom::Zoom::In));
    send(&mut app, Message::Zoom(zoom::Zoom::In));
    assert_eq!(app.tab().view.zoom, 1.2);
    assert_eq!(app.tab().doc.editor.zoom, f64::from(1.2f32), "the editor's hit distances follow");
    for _ in 0..30 {
        send(&mut app, Message::Zoom(zoom::Zoom::Out));
    }
    assert_eq!(app.tab().view.zoom, 0.1, "10% at least");
    send(&mut app, Message::Zoom(zoom::Zoom::Reset));
    assert_eq!(app.tab().view.zoom, 1.0);
}

#[test]
fn a_frame_is_renamed_from_its_name() {
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    send(&mut app, Message::Tool(Tool::Frame));
    send(&mut app, Message::Input(Input::Down([0.0, 0.0], NONE)));
    send(&mut app, Message::Input(Input::Move([150.0, 100.0], NONE)));
    send(&mut app, Message::Input(Input::Up([150.0, 100.0], NONE)));
    let id = app.tab().doc.editor.selection[0].clone();
    let zoom = app.tab().doc.editor.zoom;
    send(&mut app, Message::Input(Input::DoubleClick([10.0, -5.0 / zoom])));
    assert!(matches!(&app.prompt, Some(Prompt::FrameName { draft, .. }) if draft == "Frame"));
    send(&mut app, Message::LinkDraft("Checkout".into()));
    send(&mut app, Message::Answer(Answer::Confirm));
    assert_eq!(app.tab().doc.editor.frame_title(&id), "Checkout");
}

#[test]
fn shortcuts_work_on_any_layout() {
    use keyboard::key::{Code, Physical};
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    let press = |key: Key, code: Code, modifiers| {
        Message::Key(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key: Physical::Code(code),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        })
    };
    let ctrl = keyboard::Modifiers::CTRL;
    draw_rectangle(&mut app, [0.0, 0.0]);
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 1);
    // Russian: Ctrl and the key at Z's place (я) is undo.
    send(&mut app, press(Key::Character("я".into()), Code::KeyZ, ctrl));
    assert_eq!(app.tab().doc.editor.scene.visible().count(), 0);
    // Ctrl+T opens a tab; Ctrl+PageUp and PageDown move between them.
    send(&mut app, press(Key::Character("t".into()), Code::KeyT, ctrl));
    assert_eq!((app.tabs.len(), app.active), (2, 1));
    send(&mut app, press(Key::Named(Named::PageUp), Code::PageUp, ctrl));
    assert_eq!(app.active, 0);
    send(&mut app, press(Key::Named(Named::PageDown), Code::PageDown, ctrl));
    assert_eq!(app.active, 1);
    // Greek: the key at R's place (ρ) picks the rectangle tool.
    send(&mut app, press(Key::Character("ρ".into()), Code::KeyR, keyboard::Modifiers::empty()));
    assert_eq!(app.tab().doc.editor.tool, Tool::Rectangle);
}

#[test]
fn library_items_are_dragged_onto_the_drawing() {
    use library::Msg;
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    send(&mut app, Message::Library(Msg::AddSet(library::Set::Er)));
    let id = library::id(&app.library.items[0]).to_owned();
    let count = |app: &App| app.tab().doc.editor.scene.visible().count();
    // A press and release: a click, in the middle of the view.
    send(&mut app, Message::Library(Msg::Grab(id.clone())));
    send(&mut app, Message::Library(Msg::DragMove(Point::new(1100.0, 300.0))));
    send(&mut app, Message::Library(Msg::Drop));
    let after_click = count(&app);
    assert!(after_click > 0);
    // Dragged to a point on the drawing: it lands centred there.
    send(&mut app, Message::Library(Msg::Grab(id.clone())));
    send(&mut app, Message::Library(Msg::DragMove(Point::new(1100.0, 300.0))));
    send(&mut app, Message::Library(Msg::DragMove(Point::new(200.0, 300.0))));
    assert!(library::ghost(&app).is_some() || app.library.pictures.is_empty(), "drawn under the pointer once it has a picture");
    send(&mut app, Message::Library(Msg::Drop));
    assert!(count(&app) > after_click);
    let b = app.tab().doc.editor.selection_bounds().unwrap();
    let want = app.tab().view.to_scene(Point::new(200.0, 300.0 - app.bar));
    assert!(((b[0] + b[2]) / 2.0 - want[0]).abs() < 1.0 && ((b[1] + b[3]) / 2.0 - want[1]).abs() < 1.0, "{b:?} vs {want:?}");
    assert!(app.library.drag.is_none());
    // Let go over the panel: nothing.
    let n = count(&app);
    send(&mut app, Message::Library(Msg::Grab(id.clone())));
    send(&mut app, Message::Library(Msg::DragMove(Point::new(1100.0, 300.0))));
    send(&mut app, Message::Library(Msg::DragMove(Point::new(1150.0, 320.0))));
    send(&mut app, Message::Library(Msg::Drop));
    assert_eq!(count(&app), n);
    // Let go of where the release is not seen (IR-4): out of the window,
    // or under a dialog. The next release then drops nothing.
    send(&mut app, Message::Library(Msg::Grab(id.clone())));
    send(&mut app, Message::Library(Msg::DragMove(Point::new(200.0, 300.0))));
    send(&mut app, Message::Library(Msg::Cancel));
    assert!(app.library.drag.is_none());
    send(&mut app, Message::Library(Msg::Grab(id.clone())));
    send(&mut app, Message::Library(Msg::DragMove(Point::new(200.0, 300.0))));
    send(&mut app, Message::Library(Msg::Remove(id.clone())));
    assert!(matches!(app.prompt, Some(Prompt::RemoveLibraryItems { .. })));
    assert!(app.library.drag.is_none(), "a dialog lets go of it");
    send(&mut app, Message::Answer(Answer::Cancel));
    send(&mut app, Message::Library(Msg::Drop));
    assert_eq!(count(&app), n);
    // Hover is tracked by the cell itself (IR-10).
    send(&mut app, Message::Library(Msg::Hover(id.clone(), true)));
    assert_eq!(app.library.hovered.as_deref(), Some(id.as_str()));
    send(&mut app, Message::Library(Msg::Hover("other".into(), false)));
    assert_eq!(app.library.hovered.as_deref(), Some(id.as_str()), "leaving another cell does not clear it");
    send(&mut app, Message::Library(Msg::Hover(id, false)));
    assert!(app.library.hovered.is_none());
}

#[test]
fn a_drawing_handed_over_while_a_link_is_edited_opens_beside_it() {
    // The link editor answers into the tab in view (IR-1): a drawing handed
    // over meanwhile opens, but the edited tab stays in view and gets it.
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    draw_rectangle(&mut app, [0.0, 0.0]);
    let id = app.tab().doc.editor.selection[0].clone();
    let edited = app.tab().id.clone();
    send(&mut app, Message::EditLink);
    send(&mut app, Message::LinkDraft("https://example.com/".into()));
    let other = std::env::temp_dir().join(format!("excalidraw-handed-over-{}.excalidraw", std::process::id()));
    std::fs::write(&other, doc::EMPTY).unwrap();
    send(&mut app, Message::HandedOver(vec![other.clone()]));
    let _ = std::fs::remove_file(&other);
    assert_eq!(app.tabs.len(), 2, "opened");
    assert_eq!(app.tab().id, edited, "the edited tab stays in view");
    assert!(matches!(app.prompt, Some(Prompt::Link { .. })));
    send(&mut app, Message::Answer(Answer::Confirm));
    assert_eq!(app.tab().doc.editor.scene.by_id(&id).unwrap().link.as_deref(), Some("https://example.com/"));
}

/// A 2 x 1 image, red then blue, as the image tool makes it ready.
fn two_pixels() -> editor::ImageFile {
    images::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap()
}

#[test]
fn a_flipped_image_is_drawn_flipped() {
    use iced::widget::image::Handle;
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    let tab = app.tab().id.clone();
    send(&mut app, Message::ImageReady(tab, Ok(two_pixels()), [0.0, 0.0], false));
    let id = app.tab().doc.editor.selection[0].clone();
    let first = |app: &App| match &app.tab().doc.layers.images[&id] {
        Handle::Rgba { pixels, .. } => pixels[..3].to_vec(),
        _ => panic!("decoded to pixels"),
    };
    assert_eq!(first(&app), [255, 0, 0]);
    send(&mut app, Message::Context(context_menu::Action::FlipX));
    assert_eq!(first(&app), [0, 0, 255]);
    send(&mut app, Message::Undo);
    assert_eq!(first(&app), [255, 0, 0]);
    // The library has no place for the image's file.
    let items = app.library.items.len();
    send(&mut app, Message::Library(library::Msg::AddSelection));
    assert_eq!(app.library.items.len(), items);
    assert!(app.status.as_deref().is_some_and(|s| s.contains("Images")));
}

#[test]
fn images_and_exports_belong_to_the_tab_they_were_asked_for_in() {
    let mut app = App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0;
    draw_rectangle(&mut app, [0.0, 0.0]);
    let first = app.tab().id.clone();
    let job = std::sync::Arc::new(app.job(false).unwrap());
    send(&mut app, Message::NewTab);
    let changes = app.tabs[0].changes;
    send(&mut app, Message::ImageReady(first, Ok(two_pixels()), [0.0, 0.0], false));
    assert_eq!(app.active, 1, "the tab in view stays");
    assert!(app.tab().doc.editor.scene.elements.is_empty());
    assert_eq!(app.tabs[0].doc.editor.scene.visible().count(), 2);
    assert_eq!(app.tabs[0].doc.layers.images.len(), 1, "ready to draw");
    assert!(app.tabs[0].changes > changes, "and to autosave");
    // Its tab closed meanwhile: said, and put nowhere else.
    send(&mut app, Message::ImageReady("gone".into(), Ok(two_pixels()), [0.0, 0.0], false));
    assert!(app.tab().doc.editor.scene.elements.is_empty());
    assert!(app.status.as_deref().is_some_and(|s| s.contains("closed")));
    // The tab in view is empty, which would be an error to export.
    send(&mut app, Message::ExportTo(exporting::Kind::Svg, job, Some(std::env::temp_dir().join("excalidraw-iced-unwritten.svg"))));
    assert!(app.prompt.is_none());
    assert_eq!(app.status.as_deref(), Some("Exporting…"));
}

fn blank() -> App {
    App::boot(Args { screenshot: Some("/dev/null".into()), chrome: true, ..Args::default() }).0
}

fn press(app: &mut App, key: Key, modifiers: keyboard::Modifiers) {
    press_typing(app, key.clone(), key, modifiers);
}

/// A key and what it types with the modifiers.
fn press_typing(app: &mut App, key: Key, modified_key: Key, modifiers: keyboard::Modifiers) {
    send(
        app,
        Message::Key(keyboard::Event::KeyPressed {
            key,
            modified_key,
            physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers,
            text: None,
            repeat: false,
        }),
    );
}

fn click(app: &mut App, at: [f64; 2]) {
    send(app, Message::Input(Input::Move(at, NONE)));
    send(app, Message::Input(Input::Down(at, NONE)));
    send(app, Message::Input(Input::Up(at, NONE)));
}

#[test]
fn a_flowchart_is_kept_when_ctrl_is_let_go_and_comes_into_view() {
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    app.tab_mut().view = View { pan: iced::Vector::new(app.size.width - 100.0, 100.0), zoom: 1.0 };
    press(&mut app, Key::Named(Named::ArrowRight), keyboard::Modifiers::CTRL);
    assert!(app.tab().doc.editor.is_busy(), "a preview while Ctrl is held");
    send(&mut app, Message::Key(keyboard::Event::ModifiersChanged(keyboard::Modifiers::empty())));
    let editor = &app.tab().doc.editor;
    assert!(!editor.is_busy());
    assert_eq!(editor.scene.visible().count(), 3);
    let b = editor.selection_bounds().unwrap();
    let right = app.tab().view.to_screen([b[2], b[3]]);
    assert!(right.x < app.size.width, "the new shape is in view");
}

#[test]
fn choosing_a_tool_ends_a_line_drawn_by_clicks() {
    let mut app = blank();
    send(&mut app, Message::Tool(Tool::Line));
    for at in [[0.0, 0.0], [100.0, 0.0], [100.0, 100.0]] {
        click(&mut app, at);
    }
    send(&mut app, Message::Tool(Tool::Rectangle));
    let editor = &app.tab().doc.editor;
    assert_eq!(editor.tool, Tool::Rectangle);
    assert!(!editor.is_busy());
    assert_eq!(editor.scene.visible().next().unwrap().linear.as_ref().unwrap().points.len(), 3);
}

#[test]
fn pages_plain_paste_and_the_shortcut_list() {
    let mut app = blank();
    let before = app.tab().view.pan;
    press(&mut app, Key::Named(Named::PageDown), keyboard::Modifiers::empty());
    assert_eq!(app.tab().view.pan.y, before.y - app.size.height);
    press(&mut app, Key::Named(Named::PageUp), keyboard::Modifiers::SHIFT);
    assert_eq!(app.tab().view.pan.x, before.x + app.size.width);

    send(&mut app, Message::PastePlain(Some("first\nsecond".into())));
    let editor = &app.tab().doc.editor;
    assert_eq!(editor.scene.visible().count(), 1);
    assert_eq!(editor.scene.visible().next().unwrap().text.as_ref().unwrap().text, "first\nsecond");
    send(&mut app, Message::PastePlain(None));
    assert!(app.status.is_some());

    // "?" opens the list, and it or Escape closes it.
    let key = |c: &str| Key::Character(c.into());
    press_typing(&mut app, key("/"), key("?"), keyboard::Modifiers::SHIFT);
    assert!(matches!(app.prompt, Some(Prompt::Shortcuts)));
    press_typing(&mut app, key("'"), key("?"), keyboard::Modifiers::SHIFT);
    assert!(app.prompt.is_none());
}

#[test]
fn the_caret_follows_a_centred_label() {
    use text_editor::{Action, Edit, Motion};
    load_fonts();
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    app.tab_mut().view = View { pan: iced::Vector::ZERO, zoom: 2.0 };
    press(&mut app, Key::Named(Named::Enter), keyboard::Modifiers::empty());
    let marks = |app: &App| {
        let tab = app.tab();
        caret::marks(&tab.doc.editor, &tab.text_box.as_ref().unwrap().1)
    };
    let caret = |app: &App| marks(app).caret.unwrap();
    // Nothing typed: in the middle of the shape.
    assert!((caret(&app)[0] - 40.0).abs() < 1.0, "{:?}", caret(&app));
    for c in "wide words\ni".chars() {
        let edit = if c == '\n' { Edit::Enter } else { Edit::Insert(c) };
        send(&mut app, Message::TextAction(Action::Edit(edit)));
    }
    // Wrapped to three lines; the last one short, and centred.
    let label = |app: &App| app.tab().doc.editor.editing_text().unwrap().0.clone();
    let e = label(&app);
    assert_eq!(e.text.as_ref().unwrap().text, "wide\nwords\ni");
    let end = caret(&app);
    let third = e.height / 3.0;
    assert!((end[1] - e.y - 2.0 * third).abs() < 0.1, "{end:?}");
    assert!((end[0] - 40.0).abs() < 8.0 && end[0] > 40.0, "{end:?} just after the i");
    // A click at the start of "words" puts it there; a drag selects.
    let words = Point::new(1.0, (third * 1.5) as f32 * 2.0);
    send(&mut app, Message::TextAction(Action::Click(words)));
    assert_eq!(app.tab().text_box.as_ref().unwrap().1.cursor().position.column, 5);
    assert!((caret(&app)[1] - e.y - third).abs() < 0.1);
    send(&mut app, Message::TextAction(Action::Drag(Point::new(500.0, words.y))));
    assert_eq!(app.tab().text_box.as_ref().unwrap().1.selection().as_deref(), Some("words"));
    let selected = marks(&app).selection;
    assert_eq!(selected.len(), 1);
    assert!(selected[0][2] > 20.0);
    // Typing goes over the selection.
    send(&mut app, Message::TextAction(Action::Edit(Edit::Insert('x'))));
    assert_eq!(app.tab().doc.editor.editing_text().unwrap().1, "wide x\ni");
    send(&mut app, Message::TextAction(Action::Move(Motion::Home)));
    assert!(caret(&app)[0] < 40.0);
}

#[test]
fn an_image_is_cropped_and_drawn_so() {
    use iced::widget::image::Handle;
    let mut app = blank();
    let tab = app.tab().id.clone();
    let file = images::from_rgba(200, 100, [[255u8, 0, 0, 255], [0, 0, 255, 255]].iter().flat_map(|p| p.repeat(100)).collect::<Vec<u8>>().repeat(100)).unwrap();
    send(&mut app, Message::ImageReady(tab, Ok(file), [100.0, 50.0], false));
    let id = app.tab().doc.editor.selection[0].clone();
    press(&mut app, Key::Named(Named::Enter), keyboard::Modifiers::empty());
    assert!(app.tab().doc.editor.cropping().is_some());
    // The left half, red, cut away.
    send(&mut app, Message::Input(Input::Down([-2.0, 50.0], NONE)));
    send(&mut app, Message::Input(Input::Move([98.0, 50.0], NONE)));
    send(&mut app, Message::Input(Input::Up([98.0, 50.0], NONE)));
    let Handle::Rgba { width, pixels, .. } = &app.tab().doc.layers.images[&id] else { panic!("decoded to pixels") };
    assert_eq!((*width, &pixels[..3]), (100, &[0u8, 0, 255][..]));
    assert!(app.crop_ghost().is_some());
    press(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.crop_ghost().is_none() && app.tab().doc.layers.cropping.is_none());
    assert_eq!(app.tab().doc.editor.selection, [id]);
}

fn alt(app: &mut App, c: &str) {
    press(app, Key::Character(c.into()), keyboard::Modifiers::ALT);
}

fn elements(app: &App) -> usize {
    app.tab().doc.editor.scene.visible().count()
}

#[test]
fn view_mode_only_looks() {
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    send(&mut app, Message::Tool(Tool::Rectangle));
    app.popup = Some(properties::Popup::Stroke);
    alt(&mut app, "r");
    assert!(app.view_mode && app.popup.is_none());
    assert_eq!(app.tab().doc.editor.tool, Tool::Selection);
    // Nothing that changes the drawing works.
    let command = keyboard::Modifiers::CTRL;
    send(&mut app, Message::Key(keyboard::Event::ModifiersChanged(keyboard::Modifiers::empty())));
    press(&mut app, Key::Character("a".into()), command);
    assert!(app.tab().doc.editor.selection.is_empty());
    press(&mut app, Key::Character("r".into()), keyboard::Modifiers::empty());
    assert_eq!(app.tab().doc.editor.tool, Tool::Selection);
    press(&mut app, Key::Character("z".into()), command);
    assert_eq!(elements(&app), 1);
    alt(&mut app, "s");
    assert!(!app.snapping);
    // Zooming and the grid do.
    press(&mut app, Key::Character("0".into()), command);
    press(&mut app, Key::Character("=".into()), command);
    assert!((app.tab().view.zoom - 1.1).abs() < 1e-6);
    press(&mut app, Key::Character("'".into()), command);
    assert!(app.tab().doc.editor.grid_size().is_some());
    // A right click selects, to copy; a click lets go again.
    send(&mut app, Message::Input(Input::Context([0.0, 20.0], Point::new(50.0, 50.0))));
    assert_eq!(app.tab().doc.editor.selection.len(), 1);
    send(&mut app, Message::Input(Input::Click([300.0, 300.0])));
    assert!(app.context.is_none(), "the first click closes the menu");
    send(&mut app, Message::Input(Input::Click([300.0, 300.0])));
    assert!(app.tab().doc.editor.selection.is_empty());
    // Out again, and all of it works.
    alt(&mut app, "r");
    press(&mut app, Key::Character("a".into()), command);
    assert_eq!(app.tab().doc.editor.selection.len(), 1);
}

#[test]
fn view_mode_ends_what_is_half_done() {
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    // A drag under way goes back.
    let before = app.tab().doc.editor.scene.to_file_json();
    send(&mut app, Message::Input(Input::Down([0.0, 20.0], NONE)));
    send(&mut app, Message::Input(Input::Move([60.0, 90.0], NONE)));
    alt(&mut app, "r");
    assert!(!app.tab().doc.editor.is_busy());
    let place = |json: &str| scene::Scene::parse(json).unwrap().elements.iter().map(|e| (e.x, e.y)).collect::<Vec<_>>();
    assert_eq!(place(&app.tab().doc.editor.scene.to_file_json()), place(&before));
}

#[test]
fn the_laser_points_and_changes_nothing() {
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    let before = app.tab().doc.editor.scene.to_file_json();
    let none = keyboard::Modifiers::empty();
    let k = |app: &mut App| press(app, Key::Character("k".into()), none);
    k(&mut app);
    assert_eq!(app.tab().doc.editor.tool, Tool::Laser);
    assert!(app.tab().doc.editor.panel().is_none(), "nothing to set for it");
    let sweep = |app: &mut App| {
        send(app, Message::Input(Input::Down([0.0, 20.0], NONE)));
        send(app, Message::Input(Input::Move([60.0, 90.0], NONE)));
        send(app, Message::Input(Input::Up([60.0, 90.0], NONE)));
    };
    sweep(&mut app);
    assert_eq!(app.tab().doc.editor.scene.to_file_json(), before);
    assert!(app.tab().doc.editor.selection.is_empty());
    // It stays out in view mode, and in the next tab there.
    alt(&mut app, "r");
    send(&mut app, Message::Key(keyboard::Event::ModifiersChanged(none)));
    assert_eq!(app.tab().doc.editor.tool, Tool::Laser);
    sweep(&mut app);
    assert_eq!(app.tab().doc.editor.scene.to_file_json(), before);
    app.new_tab();
    app.select_tab(0);
    send(&mut app, Message::Tool(Tool::Laser));
    app.select_tab(1);
    assert_eq!(app.tab().doc.editor.tool, Tool::Laser);
    // K puts it away and takes it out there too, and Escape puts it away.
    k(&mut app);
    assert_eq!(app.tab().doc.editor.tool, Tool::Selection);
    k(&mut app);
    assert_eq!(app.tab().doc.editor.tool, Tool::Laser);
    press(&mut app, Key::Named(keyboard::key::Named::Escape), none);
    assert_eq!(app.tab().doc.editor.tool, Tool::Selection);
    assert!(app.view_mode);
}

#[test]
fn zen_mode_closes_the_side_panels_and_works_in_view_mode() {
    let mut app = blank();
    app.library.open = true;
    alt(&mut app, "z");
    assert!(app.zen && !app.library.open);
    alt(&mut app, "r");
    alt(&mut app, "z");
    assert!(!app.zen && app.view_mode);
    send(&mut app, Message::Context(context_menu::Action::ToggleZen));
    assert!(app.zen);
}

#[test]
fn alt_arrow_brings_the_joined_shape_into_view() {
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    let start = app.tab().doc.editor.selection.clone();
    press(&mut app, Key::Named(Named::ArrowRight), keyboard::Modifiers::CTRL);
    send(&mut app, Message::Key(keyboard::Event::ModifiersChanged(keyboard::Modifiers::empty())));
    let node = app.tab().doc.editor.selection.clone();
    app.tab_mut().doc.editor.select(start.clone());
    app.tab_mut().view = View { pan: iced::Vector::new(app.size.width - 100.0, 100.0), zoom: 1.0 };
    press(&mut app, Key::Named(Named::ArrowRight), keyboard::Modifiers::ALT);
    assert_eq!(app.tab().doc.editor.selection, node);
    let b = app.tab().doc.editor.selection_bounds().unwrap();
    assert!(app.tab().view.to_screen([b[2], b[3]]).x < app.size.width);
    press(&mut app, Key::Named(Named::ArrowLeft), keyboard::Modifiers::ALT);
    assert_eq!(app.tab().doc.editor.selection, start);
}

#[test]
fn the_canvas_is_reset_after_a_question() {
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    let stroke = app.tab().doc.editor.style.stroke_color.clone();
    app.tab_mut().doc.editor.style.stroke_color = "#e03131".into();
    press(&mut app, Key::Named(Named::Delete), keyboard::Modifiers::CTRL);
    assert!(matches!(app.prompt, Some(Prompt::ClearCanvas { .. })));
    press(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.prompt.is_none() && elements(&app) == 1);
    press(&mut app, Key::Named(Named::Backspace), keyboard::Modifiers::CTRL);
    send(&mut app, Message::Answer(Answer::Confirm));
    assert_eq!(elements(&app), 0);
    assert_eq!(app.tab().doc.editor.style.stroke_color, stroke, "the theme's again");
    send(&mut app, Message::Undo);
    assert_eq!(elements(&app), 1);
    // Not while only looking.
    alt(&mut app, "r");
    press(&mut app, Key::Named(Named::Delete), keyboard::Modifiers::CTRL);
    assert!(app.prompt.is_none());
}

#[test]
fn frames_from_the_right_click_menu() {
    use context_menu::Action;
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    let shape = app.tab().doc.editor.selection.clone();
    send(&mut app, Message::Context(Action::WrapInFrame));
    let frame = app.tab().doc.editor.selected_frame().unwrap();
    send(&mut app, Message::Context(Action::SelectInFrame));
    assert_eq!(app.tab().doc.editor.selection, shape);
    app.tab_mut().doc.editor.select(vec![frame.clone()]);
    send(&mut app, Message::Context(Action::EmptyFrame));
    assert!(app.tab().doc.editor.frame_children(&frame).is_empty());
}

/// A 4 × 4 window: red above, blue below.
fn red_over_blue() -> window::Screenshot {
    let rgba: Vec<u8> = (0..16).flat_map(|i| if i < 8 { [0xe0, 0x31, 0x31, 255] } else { [0x19, 0x71, 0xc2, 255] }).collect();
    window::Screenshot::new(rgba, Size::new(4, 4), 2.0)
}

#[test]
fn the_eyedropper_picks_from_the_window() {
    use eyedropper::Msg;
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    let colours = |app: &App| {
        let e = app.tab().doc.editor.scene.visible().next().unwrap();
        (e.stroke_color.clone(), e.background_color.clone())
    };
    let first = colours(&app);
    let to = |app: &mut App, m: Msg| send(app, Message::Eyedropper(m));
    press(&mut app, Key::Character("s".into()), keyboard::Modifiers::SHIFT);
    assert!(app.eyedropper.is_some());
    to(&mut app, Msg::Picture(red_over_blue()));
    // Held, it shows on the selection; Escape takes it back.
    to(&mut app, Msg::Move(Point::new(1.0, 1.5)));
    assert_eq!(colours(&app), first);
    to(&mut app, Msg::Press);
    assert_eq!(colours(&app).0, "#1971c2");
    press(&mut app, Key::Named(Named::Escape), keyboard::Modifiers::empty());
    assert!(app.eyedropper.is_none());
    assert_eq!(colours(&app), first);
    // Let go, it is picked, in one undo step.
    press(&mut app, Key::Character("s".into()), keyboard::Modifiers::SHIFT);
    to(&mut app, Msg::Picture(red_over_blue()));
    to(&mut app, Msg::Press);
    to(&mut app, Msg::Move(Point::new(1.0, 1.5)));
    to(&mut app, Msg::Move(Point::new(1.0, 0.5)));
    to(&mut app, Msg::Release);
    assert!(app.eyedropper.is_none());
    assert_eq!(colours(&app), ("#e03131".into(), first.1.clone()));
    send(&mut app, Message::Undo);
    assert_eq!(colours(&app), first);
    // I is the background; with Alt, the other one.
    for (alt, want) in [(false, (first.0.clone(), "#1971c2".to_owned())), (true, ("#1971c2".to_owned(), "#1971c2".to_owned()))] {
        press(&mut app, Key::Character("i".into()), keyboard::Modifiers::empty());
        to(&mut app, Msg::Picture(red_over_blue()));
        to(&mut app, Msg::Move(Point::new(1.0, 1.5)));
        if alt {
            send(&mut app, Message::Key(keyboard::Event::ModifiersChanged(keyboard::Modifiers::ALT)));
        }
        to(&mut app, Msg::Press);
        to(&mut app, Msg::Release);
        assert_eq!(colours(&app), want);
    }
    // Anything else done ends it.
    press(&mut app, Key::Character("i".into()), keyboard::Modifiers::empty());
    to(&mut app, Msg::Picture(red_over_blue()));
    to(&mut app, Msg::Move(Point::new(1.0, 0.5)));
    to(&mut app, Msg::Press);
    send(&mut app, Message::NewTab);
    assert!(app.eyedropper.is_none());
    send(&mut app, Message::SelectTab(0));
    assert_eq!(colours(&app).1, "#1971c2");
}

#[test]
fn alt_picks_while_held_with_a_colour_popup_open() {
    use eyedropper::Msg;
    let mut app = blank();
    draw_rectangle(&mut app, [0.0, 0.0]);
    press(&mut app, Key::Character("g".into()), keyboard::Modifiers::empty());
    assert_eq!(app.popup, Some(Popup::Background));
    press(&mut app, Key::Named(Named::Alt), keyboard::Modifiers::ALT);
    send(&mut app, Message::Key(keyboard::Event::ModifiersChanged(keyboard::Modifiers::ALT)));
    for m in [Msg::Picture(red_over_blue()), Msg::Move(Point::new(1.0, 0.5)), Msg::Press, Msg::Release] {
        send(&mut app, Message::Eyedropper(m));
    }
    assert!(app.eyedropper.is_some(), "still out");
    assert_eq!(app.tab().doc.editor.scene.visible().next().unwrap().background_color, "#e03131");
    assert_eq!(app.hex, "e03131");
    send(&mut app, Message::Key(keyboard::Event::ModifiersChanged(keyboard::Modifiers::empty())));
    assert!(app.eyedropper.is_none());
    assert_eq!(app.popup, Some(Popup::Background), "the popup stays");
    // Without a selection, S and G open nothing.
    app.popup = None;
    app.tab_mut().doc.editor.selection.clear();
    press(&mut app, Key::Character("s".into()), keyboard::Modifiers::empty());
    assert_eq!(app.popup, None);
}

#[test]
fn several_library_items_are_used_together() {
    use library::Msg;
    let mut app = blank();
    app.library.open = true;
    let ids: Vec<String> = app.library.items.iter().map(|i| library::id(i).to_owned()).collect();
    let to = |app: &mut App, m: Msg| send(app, Message::Library(m));
    let shift = |app: &mut App, on: bool| send(app, Message::Key(keyboard::Event::ModifiersChanged(if on { keyboard::Modifiers::SHIFT } else { keyboard::Modifiers::empty() })));
    // Ticked, then with Shift all up to the one clicked, either way.
    to(&mut app, Msg::Select(ids[3].clone()));
    shift(&mut app, true);
    to(&mut app, Msg::Grab(ids[1].clone()));
    to(&mut app, Msg::Drop);
    assert_eq!(app.library.selected, ids[1..=3].iter().cloned().collect());
    assert_eq!(elements(&app), 0, "a Shift+click puts nothing on the drawing");
    to(&mut app, Msg::Select(ids[2].clone()));
    shift(&mut app, false);
    assert_eq!(app.library.selected.len(), 2);
    // Clicked, both go on the drawing; one not selected goes alone.
    let size = |app: &App, id: &str| app.library.items.iter().find(|i| library::id(i) == id).unwrap()["elements"].as_array().unwrap().len();
    let both = size(&app, &ids[1]) + size(&app, &ids[3]);
    to(&mut app, Msg::Insert(ids[3].clone()));
    assert_eq!(elements(&app), both);
    to(&mut app, Msg::Insert(ids[0].clone()));
    assert_eq!(elements(&app), both + size(&app, &ids[0]));
    // Exported on their own.
    let out = std::env::temp_dir().join(format!("excalidraw-iced-lib-{}.excalidrawlib", std::process::id()));
    to(&mut app, Msg::ExportTo(vec![ids[1].clone(), ids[3].clone()], Some(out.clone())));
    assert_eq!(library::parse(&std::fs::read_to_string(&out).unwrap()).unwrap().len(), 2);
    let _ = std::fs::remove_file(&out);
    // Removed after one question.
    to(&mut app, Msg::RemoveSelected);
    let Some(Prompt::RemoveLibraryItems { what, .. }) = &app.prompt else { panic!("expected the question") };
    assert_eq!(what, "2 items");
    send(&mut app, Message::Answer(Answer::Confirm));
    assert_eq!(app.library.items.len(), ids.len() - 2);
    assert!(app.library.selected.is_empty());
}

/// The palette's labels, and the chosen one.
fn palette_of(app: &App) -> (Vec<String>, String) {
    let Some(Prompt::Palette(p)) = &app.prompt else { panic!("no palette") };
    let (labels, at) = p.labels();
    (labels.into_iter().map(str::to_owned).collect(), at.to_owned())
}

#[test]
fn the_command_palette_finds_and_runs_what_can_be_done() {
    let palette = |app: &mut App, m| send(app, Message::Palette(m));
    let mut app = blank();
    palette(&mut app, palette::Msg::Toggle);
    let (all, at) = palette_of(&app);
    assert_eq!(at, all[0], "the first, before anything is typed");
    assert!(!all.iter().any(|l| l == "Undo" || l == "Duplicate"), "nothing to undo, nothing selected");
    let mut unique = all.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), all.len());
    palette(&mut app, palette::Msg::Step(false));
    assert_eq!(palette_of(&app).1, all[all.len() - 1], "round to the end");
    // Typed and chosen: it runs, and the palette is gone.
    palette(&mut app, palette::Msg::Query("diamond".into()));
    assert_eq!(palette_of(&app).1, "Diamond");
    palette(&mut app, palette::Msg::Enter);
    assert!(app.prompt.is_none());
    assert_eq!(app.tab().doc.editor.tool, Tool::Diamond);

    // The eyedropper, by its name and with nothing selected.
    send(&mut app, Message::Tool(Tool::Selection));
    palette(&mut app, palette::Msg::Toggle);
    palette(&mut app, palette::Msg::Query("eyed".into()));
    assert_eq!(palette_of(&app).1, "Eyedropper: pick the stroke colour");
    palette(&mut app, palette::Msg::Enter);
    assert!(app.eyedropper.is_some());
    send(&mut app, Message::Eyedropper(eyedropper::Msg::Cancel));
    palette(&mut app, palette::Msg::Toggle);
    palette(&mut app, palette::Msg::Query("diamond".into()));
    palette(&mut app, palette::Msg::Enter);

    // The last one used comes first, once.
    palette(&mut app, palette::Msg::Toggle);
    let (all, at) = palette_of(&app);
    assert_eq!((at.as_str(), all.iter().filter(|l| *l == "Diamond").count()), ("Diamond", 1));
    palette(&mut app, palette::Msg::Query("no such thing".into()));
    assert!(palette_of(&app).0.is_empty());
    palette(&mut app, palette::Msg::Enter);
    palette(&mut app, palette::Msg::Step(true));
    assert!(matches!(app.prompt, Some(Prompt::Palette(_))), "nothing to run");
    palette(&mut app, palette::Msg::Close);

    // With something selected, what can be done to it; one that asks, asks.
    draw_rectangle(&mut app, [0.0, 0.0]);
    palette(&mut app, palette::Msg::Toggle);
    let all = palette_of(&app).0;
    assert!(["Undo", "Duplicate", "Delete", "Change the stroke colour"].iter().all(|l| all.iter().any(|x| x == l)), "{all:?}");
    assert!(!all.iter().any(|l| l == "Align left"), "one shape has nothing to align with");
    palette(&mut app, palette::Msg::Query("stroke col".into()));
    palette(&mut app, palette::Msg::Enter);
    assert_eq!(app.popup, Some(properties::Popup::Stroke));
    palette(&mut app, palette::Msg::Toggle);
    assert_eq!(app.popup, None);
    // The eyedropper's picture waits until the palette is off the window.
    palette(&mut app, palette::Msg::Query("pick stroke".into()));
    palette(&mut app, palette::Msg::Enter);
    for left in [true, true, false] {
        assert_eq!(app.eyedropper.as_ref().map(eyedropper::Eyedropper::waits_for_frames), Some(left));
        send(&mut app, Message::Eyedropper(eyedropper::Msg::Frame));
    }
    send(&mut app, Message::Eyedropper(eyedropper::Msg::Cancel));
    palette(&mut app, palette::Msg::Toggle);
    palette(&mut app, palette::Msg::Query("reset canvas".into()));
    palette(&mut app, palette::Msg::Enter);
    assert!(matches!(app.prompt, Some(Prompt::ClearCanvas { .. })));
    palette(&mut app, palette::Msg::Toggle);
    assert!(matches!(app.prompt, Some(Prompt::ClearCanvas { .. })), "a question stays up");
    send(&mut app, Message::Answer(Answer::Cancel));

    // In view mode, nothing that changes the drawing.
    app.toggle_view_mode();
    palette(&mut app, palette::Msg::Toggle);
    let all = palette_of(&app).0;
    assert!(["Undo", "Paste", "Diamond", "Library", "Reset the canvas"].iter().all(|l| !all.iter().any(|x| x == l)), "{all:?}");
    assert!(all.iter().any(|l| l == "View mode"));
}

#[test]
fn the_command_palette_by_its_keys() {
    let mut app = blank();
    let key = |c: &str| Key::Character(c.into());
    let (ctrl, none) = (keyboard::Modifiers::CTRL, keyboard::Modifiers::empty());
    let open = |app: &App| matches!(app.prompt, Some(Prompt::Palette(_)));
    press_typing(&mut app, key("p"), key("P"), ctrl | keyboard::Modifiers::SHIFT);
    assert!(open(&app));
    press_typing(&mut app, key("/"), key("/"), ctrl);
    assert!(!open(&app));
    // Where "/" is Shift and 7, it is not "go to tab 7".
    press_typing(&mut app, key("7"), key("/"), ctrl | keyboard::Modifiers::SHIFT);
    assert!(open(&app));
    press(&mut app, Key::Named(Named::Escape), none);
    assert!(!open(&app));
    // The arrows are the palette's, with the search panel open too.
    send(&mut app, Message::Search(search::Msg::Open));
    press_typing(&mut app, key("/"), key("/"), ctrl);
    let (all, _) = palette_of(&app);
    press(&mut app, Key::Named(Named::ArrowDown), none);
    press(&mut app, Key::Named(Named::ArrowDown), none);
    press(&mut app, Key::Named(Named::ArrowUp), none);
    assert_eq!(palette_of(&app).1, all[1]);
    // Drawings from another window are not kept behind it.
    send(&mut app, Message::HandedOver(Vec::new()));
    assert!(!open(&app));
    // It opens in view mode.
    alt(&mut app, "r");
    press_typing(&mut app, key("/"), key("/"), ctrl);
    assert!(open(&app));
}

#[test]
fn the_stats_panel_sets_what_is_typed_and_dragged() {
    use stats::{Field, Msg};
    let mut app = blank();
    let to = |app: &mut App, m: Msg| send(app, Message::Stats(m));
    let none = keyboard::Modifiers::empty();
    let at = |app: &App| {
        let e = app.tab().doc.editor.scene.visible().next().unwrap();
        (e.x, e.y, e.width, e.height)
    };
    draw_rectangle(&mut app, [0.0, 0.0]);
    alt(&mut app, "/");
    send(&mut app, Message::Key(keyboard::Event::ModifiersChanged(none)));
    assert!(app.stats_shown());
    let (x, width) = (Field::Shape(editor::Stat::X), Field::Shape(editor::Stat::Width));
    // Enter takes it, with a decimal comma too.
    to(&mut app, Msg::Press(width));
    to(&mut app, Msg::Typed("120,5".into()));
    assert_eq!(at(&app).2, 80.0, "not before");
    to(&mut app, Msg::Submit);
    assert_eq!(at(&app), (0.0, 0.0, 120.5, 50.0));
    // Another field, Tab, or a press on the drawing takes it as well.
    to(&mut app, Msg::Press(x));
    to(&mut app, Msg::Typed("40".into()));
    press(&mut app, Key::Named(keyboard::key::Named::Tab), none);
    assert_eq!(at(&app).0, 40.0);
    to(&mut app, Msg::Typed("7".into()));
    press(&mut app, Key::Named(keyboard::key::Named::ArrowUp), none);
    assert_eq!(at(&app).1, 0.0, "the arrows are not the shape's just now");
    send(&mut app, Message::Input(Input::Down([900.0, 900.0], NONE)));
    send(&mut app, Message::Input(Input::Up([900.0, 900.0], NONE)));
    assert_eq!(at(&app).1, 7.0);
    assert!(app.tab().doc.editor.selection.is_empty());
    // Not a number, or given up: as it was.
    app.tab_mut().doc.editor.select_all();
    to(&mut app, Msg::Press(x));
    to(&mut app, Msg::Typed("4o".into()));
    to(&mut app, Msg::Submit);
    to(&mut app, Msg::Press(x));
    to(&mut app, Msg::Typed("99".into()));
    to(&mut app, Msg::GiveUp);
    send(&mut app, Message::Zoom(zoom::Zoom::In));
    assert_eq!(at(&app).0, 40.0);
    // Dragged, whatever the pointer passes over; Escape puts it back.
    let drag = |app: &mut App| {
        to(app, Msg::Grab(x));
        to(app, Msg::Drag(Point::new(700.0, 200.0)));
        to(app, Msg::Drag(Point::new(725.0, 200.0)));
        send(app, Message::Input(Input::Move([300.0, 300.0], NONE)));
    };
    drag(&mut app);
    assert_eq!(at(&app).0, 65.0);
    press(&mut app, Key::Named(keyboard::key::Named::Escape), none);
    assert_eq!(at(&app).0, 40.0);
    drag(&mut app);
    to(&mut app, Msg::Drop);
    assert_eq!(at(&app).0, 65.0);
    send(&mut app, Message::Undo);
    assert_eq!(at(&app).0, 40.0);
    // A question ends a drag, and keeps what it did.
    drag(&mut app);
    send(&mut app, Message::ClearCanvas);
    assert!(!app.tab().doc.editor.is_busy());
    send(&mut app, Message::Answer(Answer::Cancel));
    assert_eq!(at(&app).0, 65.0);
    // The grid's step, while there is a grid.
    send(&mut app, Message::Context(context_menu::Action::ToggleGrid));
    to(&mut app, Msg::Press(Field::GridStep));
    to(&mut app, Msg::Typed("400".into()));
    to(&mut app, Msg::Submit);
    assert_eq!(app.tab().doc.editor.grid_step(), 100.0);
    to(&mut app, Msg::Toggle);
    assert!(!app.stats_shown());
}
