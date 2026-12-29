//! The editor driven as a user would drive it.

use super::*;

const NONE: Modifiers = Modifiers {
    shift: false,
    alt: false,
    ctrl: false,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    alt: false,
    ctrl: false,
};
const CTRL: Modifiers = Modifiers {
    shift: false,
    alt: false,
    ctrl: true,
};
const CTRL_SHIFT: Modifiers = Modifiers {
    shift: true,
    alt: false,
    ctrl: true,
};

fn empty() -> Editor {
    Editor::new(Scene::parse(r#"{"type":"excalidraw","elements":[]}"#).unwrap())
}

fn drag(ed: &mut Editor, from: Point, to: Point, m: Modifiers) {
    ed.pointer_down(from, m);
    ed.pointer_move([(from[0] + to[0]) / 2.0, (from[1] + to[1]) / 2.0], m);
    ed.pointer_up(to, m);
}

fn rect(ed: &mut Editor, x: f64, y: f64, w: f64, h: f64) -> String {
    ed.tool = Tool::Rectangle;
    drag(ed, [x, y], [x + w, y + h], NONE);
    ed.selection[0].clone()
}

fn get<'a>(ed: &'a Editor, id: &str) -> &'a Element {
    ed.scene.by_id(id).unwrap()
}

#[test]
fn drawing_a_rectangle_then_undo_and_redo() {
    let mut ed = empty();
    let id = rect(&mut ed, 10.0, 20.0, 100.0, 50.0);
    let e = get(&ed, &id);
    assert_eq!((e.x, e.y, e.width, e.height), (10.0, 20.0, 100.0, 50.0));
    assert_eq!(
        e.roundness.map(|r| r.kind),
        Some(3.0),
        "rectangles are drawn round by default"
    );
    assert_eq!(ed.tool, Tool::Selection, "the tool goes back to selection");
    assert_eq!(ed.selection, vec![id.clone()]);
    assert!(ed.is_dirty());

    ed.key(Key::Char('z'), CTRL);
    assert!(ed.scene.by_id(&id).is_none(), "undo removes what was drawn");
    ed.key(Key::Char('z'), CTRL_SHIFT);
    assert_eq!(get(&ed, &id).width, 100.0, "redo brings it back");
}

#[test]
fn drawing_backwards_and_with_shift() {
    let mut ed = empty();
    ed.tool = Tool::Ellipse;
    drag(&mut ed, [100.0, 100.0], [40.0, 70.0], SHIFT);
    let e = get(&ed, &ed.selection[0].clone()).clone();
    assert_eq!(
        (e.x, e.y, e.width, e.height),
        (40.0, 40.0, 60.0, 60.0),
        "shift draws a circle, toward the pointer"
    );
}

#[test]
fn a_click_with_a_shape_tool_draws_nothing_and_records_nothing() {
    let mut ed = empty();
    ed.tool = Tool::Rectangle;
    ed.pointer_down([5.0, 5.0], NONE);
    ed.pointer_up([5.0, 5.0], NONE);
    assert!(ed.ids().is_empty());
    assert!(!ed.can_undo());
}

#[test]
fn lines_arrows_and_freehand() {
    let mut ed = empty();
    ed.tool = Tool::Arrow;
    drag(&mut ed, [0.0, 0.0], [100.0, 8.0], SHIFT);
    let a = get(&ed, &ed.selection[0].clone()).clone();
    let l = a.linear.unwrap();
    assert_eq!(l.end_arrowhead.as_deref(), Some("arrow"));
    assert!(
        l.points[1][1].abs() < 1e-9,
        "shift snaps to 15° steps: flat"
    );

    ed.tool = Tool::FreeDraw;
    ed.pointer_down([0.0, 0.0], NONE);
    for i in 1..10 {
        ed.pointer_move([f64::from(i), f64::from(i * i)], NONE);
    }
    ed.pointer_up([10.0, 100.0], NONE);
    let f = get(&ed, &ed.selection[0].clone()).clone();
    assert_eq!(f.free_draw.unwrap().points.len(), 11);
    assert_eq!(ed.tool, Tool::FreeDraw, "the pen stays the pen");
}

#[test]
fn selecting_moving_and_undoing_a_move() {
    let mut ed = empty();
    let id = rect(&mut ed, 0.0, 0.0, 100.0, 50.0);
    ed.selection.clear();
    // On the outline: picked, then dragged.
    drag(&mut ed, [0.0, 25.0], [30.0, 45.0], NONE);
    assert_eq!(ed.selection, vec![id.clone()]);
    let e = get(&ed, &id);
    assert_eq!((e.x, e.y), (30.0, 20.0));
    ed.undo();
    let e = get(&ed, &id);
    assert_eq!((e.x, e.y), (0.0, 0.0));
    // A click in the empty middle of a transparent box picks nothing.
    ed.selection.clear();
    ed.pointer_down([50.0, 25.0], NONE);
    ed.pointer_up([50.0, 25.0], NONE);
    assert!(ed.selection.is_empty());
}

#[test]
fn the_rubber_band_selects_what_it_encloses() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    let b = rect(&mut ed, 100.0, 0.0, 50.0, 50.0);
    let _c = rect(&mut ed, 300.0, 0.0, 50.0, 50.0);
    ed.selection.clear();
    drag(&mut ed, [-20.0, -20.0], [200.0, 80.0], NONE);
    let mut sel = ed.selection.clone();
    sel.sort();
    let mut want = vec![a, b];
    want.sort();
    assert_eq!(sel, want);
}

#[test]
fn resizing_from_a_corner_keeps_the_opposite_one() {
    let mut ed = empty();
    let id = rect(&mut ed, 0.0, 0.0, 100.0, 50.0);
    let handles = ed.handles().unwrap();
    let se = handles
        .handles
        .iter()
        .find(|(h, _)| *h == Handle::SE)
        .unwrap()
        .1;
    drag(&mut ed, se, [se[0] + 100.0, se[1] + 50.0], NONE);
    let e = get(&ed, &id);
    assert!(
        (e.width - 200.0).abs() < 1e-9 && (e.height - 100.0).abs() < 1e-9,
        "{} × {}",
        e.width,
        e.height
    );
    assert_eq!((e.x, e.y), (0.0, 0.0));
    // Shift keeps the ratio.
    let se = ed
        .handles()
        .unwrap()
        .handles
        .iter()
        .find(|(h, _)| *h == Handle::SE)
        .unwrap()
        .1;
    drag(&mut ed, se, [se[0] + 200.0, se[1]], SHIFT);
    let e = get(&ed, &id);
    assert!((e.width / e.height - 2.0).abs() < 1e-9);
}

#[test]
fn resizing_a_rotated_box_keeps_its_fixed_corner_in_place() {
    let mut ed = empty();
    let id = rect(&mut ed, 0.0, 0.0, 100.0, 50.0);
    ed.begin();
    ed.change(&id, vec![update_num("angle", 0.5)]);
    ed.commit();
    let nw_before = geometry::corners(get(&ed, &id))[0];
    let se = ed
        .handles()
        .unwrap()
        .handles
        .iter()
        .find(|(h, _)| *h == Handle::SE)
        .unwrap()
        .1;
    drag(&mut ed, se, [se[0] + 40.0, se[1] + 70.0], NONE);
    let nw_after = geometry::corners(get(&ed, &id))[0];
    assert!(
        (nw_after[0] - nw_before[0]).abs() < 1e-6 && (nw_after[1] - nw_before[1]).abs() < 1e-6,
        "{nw_before:?} → {nw_after:?}"
    );
    assert!(get(&ed, &id).width > 100.0);
}

#[test]
fn rotating_with_the_handle() {
    let mut ed = empty();
    let id = rect(&mut ed, 0.0, 0.0, 100.0, 100.0);
    let r = ed
        .handles()
        .unwrap()
        .handles
        .iter()
        .find(|(h, _)| *h == Handle::Rotation)
        .unwrap()
        .1;
    // From above the centre (50, 50) to its right: a quarter turn.
    drag(&mut ed, r, [200.0, 50.0], SHIFT);
    let e = get(&ed, &id);
    assert!(
        (e.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9,
        "{}",
        e.angle
    );
    assert_eq!(
        (e.x, e.y),
        (0.0, 0.0),
        "a square turned about its centre stays where it was"
    );
}

#[test]
fn groups_are_selected_whole_and_can_be_undone() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    let b = rect(&mut ed, 100.0, 0.0, 50.0, 50.0);
    ed.selection = vec![a.clone(), b.clone()];
    ed.key(Key::Char('g'), CTRL);
    ed.selection.clear();
    ed.pointer_down([0.0, 25.0], NONE);
    ed.pointer_up([0.0, 25.0], NONE);
    assert_eq!(ed.selection.len(), 2, "clicking one selects the group");
    ed.key(Key::Char('g'), CTRL_SHIFT);
    assert!(get(&ed, &a).group_ids.is_empty());
}

#[test]
fn stacking_order() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    let b = rect(&mut ed, 10.0, 0.0, 50.0, 50.0);
    let c = rect(&mut ed, 20.0, 0.0, 50.0, 50.0);
    ed.selection = vec![a.clone()];
    ed.key(Key::Char(']'), CTRL);
    assert_eq!(ed.ids(), [b.clone(), a.clone(), c.clone()]);
    ed.key(Key::Char(']'), CTRL_SHIFT);
    assert_eq!(ed.ids(), [b.clone(), c.clone(), a.clone()]);
    ed.key(Key::Char('['), CTRL_SHIFT);
    assert_eq!(ed.ids(), [a.clone(), b.clone(), c.clone()]);
    let keys: Vec<String> = ed
        .scene
        .elements
        .iter()
        .map(|e| e.raw()["index"].as_str().unwrap().to_owned())
        .collect();
    assert!(keys.windows(2).all(|w| w[0] < w[1]), "{keys:?}");
    ed.undo();
    assert_eq!(ed.ids(), [b, c, a], "undo restacks");
}

#[test]
fn delete_duplicate_copy_and_paste() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    ed.key(Key::Char('d'), CTRL);
    assert_eq!(ed.ids().len(), 2);
    let copy = get(&ed, &ed.selection[0].clone()).clone();
    assert_ne!(copy.id, a);
    assert_eq!((copy.x, copy.y), (10.0, 10.0));

    ed.selection = vec![a.clone()];
    let text = ed.copy().unwrap();
    assert!(text.contains("\"excalidraw/clipboard\""));
    assert!(ed.paste(&text, [500.0, 500.0]));
    let pasted = get(&ed, &ed.selection[0].clone()).clone();
    assert_eq!(
        (pasted.x, pasted.y),
        (475.0, 475.0),
        "centred on the pointer"
    );
    assert!(!ed.paste("just words", [0.0, 0.0]));

    ed.selection = vec![a.clone()];
    ed.key(Key::Delete, NONE);
    assert!(
        get(&ed, &a).is_deleted,
        "deleted is marked, as Excalidraw does"
    );
    ed.undo();
    assert!(!get(&ed, &a).is_deleted);
}

#[test]
fn nudging_and_escape() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    ed.key(Key::Right, NONE);
    ed.key(Key::Down, SHIFT);
    assert_eq!((get(&ed, &a).x, get(&ed, &a).y), (1.0, 5.0));
    // Escape in the middle of a drag puts it back.
    ed.pointer_down([1.0, 30.0], NONE);
    ed.pointer_move([100.0, 100.0], NONE);
    ed.key(Key::Escape, NONE);
    assert_eq!((get(&ed, &a).x, get(&ed, &a).y), (1.0, 5.0));
}

#[test]
fn edits_survive_a_save_and_reload_as_excalidraw_would_read_them() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    let b = rect(&mut ed, 80.0, 0.0, 50.0, 50.0);
    ed.selection = vec![b.clone()];
    ed.key(Key::Delete, NONE);
    let saved = ed.scene.to_file_json();
    let back = Scene::parse(&saved).unwrap();
    assert_eq!(back.elements.len(), 1, "deleted elements are not saved");
    assert_eq!(back.elements[0].id, a);
    assert_eq!(back.elements[0].raw()["index"], "a0");
}

// --- text (the default measure: every character half the font size wide)

fn label_of(ed: &Editor, container: &str) -> Element {
    get(ed, &ed.bound_text_of(container).expect("a label")).clone()
}

#[test]
fn typing_new_text_and_an_empty_one_leaves_nothing() {
    let mut ed = empty();
    ed.key(Key::Char('t'), NONE);
    ed.pointer_down([10.0, 20.0], NONE);
    let id = ed.editing.clone().unwrap().id;
    ed.set_text("Hello\nworld!");
    let e = get(&ed, &id).clone();
    let t = e.text.clone().unwrap();
    assert_eq!(t.text, "Hello\nworld!");
    assert_eq!(e.raw()["originalText"], "Hello\nworld!");
    // 6 characters × 10 wide; two lines of 20 × 1.25.
    assert_eq!((e.x, e.y, e.width, e.height), (10.0, 20.0, 60.0, 50.0));
    assert_eq!(t.font_family, 5.0, "Excalifont by default");
    ed.key(Key::Escape, NONE);
    assert!(ed.editing.is_none());
    assert_eq!(ed.selection, vec![id.clone()]);
    ed.undo();
    assert!(
        ed.scene.by_id(&id).is_none(),
        "one undo takes the whole text away"
    );

    // Started and left empty: no element, nothing to undo.
    let mut ed = empty();
    ed.double_click([5.0, 5.0]);
    assert!(ed.editing.is_some());
    ed.key(Key::Escape, NONE);
    assert!(ed.scene.elements.is_empty());
    assert!(!ed.can_undo());
}

#[test]
fn a_label_wraps_inside_its_shape_and_grows_it() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 120.0, 60.0);
    ed.selection.clear();
    ed.double_click([0.0, 30.0]);
    let edit = ed.editing.clone().unwrap();
    assert_eq!(edit.container.as_deref(), Some(r.as_str()));
    ed.set_text("one two three four");
    let label = label_of(&ed, &r);
    let t = label.text.clone().unwrap();
    // 110 wide inside the padding: 11 characters a line.
    assert_eq!(t.text, "one two\nthree four");
    assert_eq!(label.raw()["originalText"], "one two three four");
    assert_eq!(label.raw()["containerId"], json!(r.clone()));
    assert_eq!(
        (t.text_align.as_str(), t.vertical_align.as_str()),
        ("center", "middle")
    );
    // Two lines need 50 + 10 of padding: the box was 60, so it fits.
    assert_eq!(get(&ed, &r).height, 60.0);
    // Centred in the box.
    assert_eq!(
        (label.x, label.y),
        (5.0 + (110.0 - 100.0) / 2.0, 5.0 + (50.0 / 2.0 - 25.0))
    );
    ed.set_text("one two three four five six");
    assert!(get(&ed, &r).height > 60.0, "a third line grows the box");
    ed.key(Key::Enter, CTRL);
    assert_eq!(ed.selection, vec![r.clone()], "the shape is selected after");

    // The label goes where the shape goes, and is picked through it.
    let before = label_of(&ed, &r);
    drag(&mut ed, [0.0, 10.0], [100.0, 110.0], NONE);
    let after = label_of(&ed, &r);
    assert_eq!((after.x - before.x, after.y - before.y), (100.0, 100.0));
    let inside = [after.x + 5.0, after.y + 5.0];
    assert_eq!(ed.element_at(inside).map(|e| e.id.clone()), Some(r.clone()));

    // Narrowing the shape wraps the label again.
    let b = geometry::bounds(get(&ed, &r));
    let e = [b[2] + 4.0, (b[1] + b[3]) / 2.0];
    drag(&mut ed, e, [e[0] - 40.0, e[1]], NONE);
    assert!(label_of(&ed, &r).text.unwrap().text.lines().count() > 3);

    // Duplicating copies the label, bound to the copy.
    ed.selection = vec![r.clone()];
    ed.key(Key::Char('d'), CTRL);
    let copy = ed.selection[0].clone();
    let copied_label = label_of(&ed, &copy);
    assert_eq!(copied_label.raw()["containerId"], json!(copy.clone()));
    assert_ne!(copied_label.id, label_of(&ed, &r).id);

    // Deleting the shape deletes its label.
    ed.selection = vec![r.clone()];
    ed.key(Key::Delete, NONE);
    let label_id = ed.bound_text_of(&r);
    assert!(label_id.is_none() || get(&ed, &label_id.unwrap()).is_deleted);
}

#[test]
fn emptying_an_existing_label_removes_it_from_its_shape() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 120.0, 60.0);
    ed.double_click([0.0, 30.0]);
    ed.set_text("hi");
    ed.finish_text();
    ed.selection = vec![r.clone()];
    ed.key(Key::Enter, NONE);
    ed.set_text("   ");
    ed.finish_text();
    assert!(ed.bound_text_of(&r).is_none());
    assert_eq!(get(&ed, &r).raw()["boundElements"], Value::Null);
}

#[test]
fn excalidraw_files_with_labels_round_trip_through_the_editor() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 120.0, 60.0);
    ed.double_click([0.0, 30.0]);
    ed.set_text("label");
    ed.finish_text();
    let back = Scene::parse(&ed.scene.to_file_json()).unwrap();
    let label = back.elements.iter().find(|e| e.text.is_some()).unwrap();
    assert_eq!(
        label.text.as_ref().unwrap().container_id.as_deref(),
        Some(r.as_str())
    );
    let keys: Vec<&str> = label.raw().keys().map(String::as_str).collect();
    let tail = &keys[keys.len() - 9..];
    assert_eq!(
        tail,
        [
            "text",
            "fontSize",
            "fontFamily",
            "textAlign",
            "verticalAlign",
            "containerId",
            "originalText",
            "autoResize",
            "lineHeight"
        ]
    );
}

#[test]
fn arrow_labels_sit_on_the_middle_and_follow() {
    let mut ed = empty();
    ed.tool = Tool::Arrow;
    drag(&mut ed, [0.0, 0.0], [200.0, 0.0], NONE);
    let a = ed.selection[0].clone();
    ed.selection.clear();
    ed.double_click([100.0, 0.0]);
    assert_eq!(
        ed.editing.as_ref().and_then(|e| e.container.clone()),
        Some(a.clone())
    );
    ed.set_text("mid");
    ed.finish_text();
    let label = label_of(&ed, &a);
    let centre = [label.x + label.width / 2.0, label.y + label.height / 2.0];
    assert!(
        (centre[0] - 100.0).abs() < 1e-9 && centre[1].abs() < 1e-9,
        "{centre:?}"
    );
    assert_eq!(label.angle, 0.0);
    ed.selection = vec![a.clone()];
    ed.key(Key::Down, SHIFT);
    let moved = label_of(&ed, &a);
    assert_eq!(moved.y - label.y, 5.0);
    // Lines take no label.
    ed.tool = Tool::Line;
    drag(&mut ed, [0.0, 100.0], [200.0, 100.0], NONE);
    let l = ed.selection[0].clone();
    assert!(!ed.edit_at_element(&l));
}

// --- arrows bound to shapes

fn binding(ed: &Editor, arrow: &str, key: &str) -> Option<String> {
    get(ed, arrow)
        .raw()
        .get(key)?
        .get("elementId")?
        .as_str()
        .map(str::to_owned)
}

fn end_of(ed: &Editor, arrow: &str) -> Point {
    let a = get(ed, arrow);
    let pts = &a.linear.as_ref().unwrap().points;
    geometry::to_scene(a, pts[pts.len() - 1])
}

#[test]
fn an_arrow_drawn_onto_a_shape_binds_and_follows_it() {
    let mut ed = empty();
    let r = rect(&mut ed, 200.0, 0.0, 100.0, 100.0);
    ed.tool = Tool::Arrow;
    drag(&mut ed, [0.0, 50.0], [195.0, 50.0], NONE);
    let a = ed.selection[0].clone();
    assert_eq!(binding(&ed, &a, "endBinding").as_deref(), Some(r.as_str()));
    assert_eq!(
        binding(&ed, &a, "startBinding"),
        None,
        "the start is on nothing"
    );
    let bound = get(&ed, &r).raw()["boundElements"].clone();
    assert_eq!(bound, json!([{ "id": a, "type": "arrow" }]));
    let gap = get(&ed, &a).raw()["endBinding"]["gap"].as_f64().unwrap();
    assert!((gap - 5.0).abs() < 1e-9, "{gap}");

    // The shape moves down: the end follows, onto its outline plus the gap.
    ed.selection = vec![r.clone()];
    // By the bottom edge, clear of the handles and of the arrow's end.
    drag(&mut ed, [225.0, 100.0], [225.0, 200.0], NONE);
    let end = end_of(&ed, &a);
    assert!(
        (end[0] - 195.0).abs() < 1e-6 && end[1] > 60.0 && end[1] < 200.0,
        "{end:?}"
    );
    assert_eq!(
        get(&ed, &a).linear.as_ref().unwrap().points[0],
        [0.0, 0.0],
        "the start stays put"
    );

    // One undo puts both back.
    ed.undo();
    assert!((end_of(&ed, &a)[1] - 50.0).abs() < 1e-6);

    // The arrow dragged away on its own lets go.
    ed.selection = vec![a.clone()];
    // By its body, away from the handle in its middle that adds a point.
    drag(&mut ed, [60.0, 50.0], [60.0, 400.0], NONE);
    assert_eq!(binding(&ed, &a, "endBinding"), None);
    assert_eq!(get(&ed, &r).raw()["boundElements"], Value::Null);
}

#[test]
fn deleting_either_end_of_a_binding_removes_it() {
    let mut ed = empty();
    let r = rect(&mut ed, 200.0, 0.0, 100.0, 100.0);
    ed.tool = Tool::Arrow;
    drag(&mut ed, [0.0, 50.0], [250.0, 50.0], NONE);
    let a = ed.selection[0].clone();
    assert_eq!(
        binding(&ed, &a, "endBinding").as_deref(),
        Some(r.as_str()),
        "an end inside binds too"
    );
    ed.selection = vec![r.clone()];
    ed.key(Key::Delete, NONE);
    assert_eq!(binding(&ed, &a, "endBinding"), None);
    ed.undo();
    assert_eq!(binding(&ed, &a, "endBinding").as_deref(), Some(r.as_str()));
    ed.selection = vec![a.clone()];
    ed.key(Key::Delete, NONE);
    assert_eq!(get(&ed, &r).raw()["boundElements"], Value::Null);
}

#[test]
fn a_straight_arrow_does_not_bind_both_ends_to_one_shape() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 200.0, 200.0);
    ed.tool = Tool::Arrow;
    drag(&mut ed, [50.0, 100.0], [150.0, 100.0], NONE);
    let a = ed.selection[0].clone();
    assert_eq!(
        binding(&ed, &a, "startBinding").as_deref(),
        Some(r.as_str())
    );
    assert_eq!(binding(&ed, &a, "endBinding"), None);
}

// --- the line editor

fn handle_point(ed: &Editor, i: usize) -> Point {
    ed.point_handles()
        .into_iter()
        .find_map(|h| match h {
            PointHandle::Point(j, p) if j == i => Some(p),
            _ => None,
        })
        .unwrap()
}

#[test]
fn dragging_adding_and_removing_line_points() {
    let mut ed = empty();
    ed.tool = Tool::Line;
    drag(&mut ed, [0.0, 0.0], [200.0, 0.0], NONE);
    let l = ed.selection[0].clone();
    // The end, dragged down.
    let end = handle_point(&ed, 1);
    drag(&mut ed, end, [200.0, 100.0], NONE);
    assert_eq!(
        get(&ed, &l).linear.clone().unwrap().points,
        vec![[0.0, 0.0], [200.0, 100.0]]
    );
    // The start, dragged: the element moves so its first point stays at the origin.
    drag(&mut ed, [0.0, 0.0], [-50.0, 0.0], NONE);
    let e = get(&ed, &l).clone();
    assert_eq!((e.x, e.y), (-50.0, 0.0));
    assert_eq!(e.linear.unwrap().points, vec![[0.0, 0.0], [250.0, 100.0]]);
    // The middle handle adds a point.
    let mid = ed
        .point_handles()
        .into_iter()
        .find_map(|h| match h {
            PointHandle::Mid(_, p) => Some(p),
            _ => None,
        })
        .unwrap();
    drag(&mut ed, mid, [100.0, -80.0], NONE);
    let pts = get(&ed, &l).linear.clone().unwrap().points;
    assert_eq!(pts.len(), 3);
    assert_eq!(pts[1], [150.0, -80.0]);
    // Delete removes the point just dragged; undo brings it back.
    ed.key(Key::Delete, NONE);
    assert_eq!(get(&ed, &l).linear.clone().unwrap().points.len(), 2);
    assert!(!get(&ed, &l).is_deleted, "only the point goes");
    ed.undo();
    assert_eq!(get(&ed, &l).linear.clone().unwrap().points.len(), 3);
}

#[test]
fn an_arrow_end_dragged_onto_a_shape_binds() {
    let mut ed = empty();
    let r = rect(&mut ed, 300.0, 0.0, 100.0, 100.0);
    ed.tool = Tool::Arrow;
    drag(&mut ed, [0.0, 50.0], [150.0, 50.0], NONE);
    let a = ed.selection[0].clone();
    assert_eq!(binding(&ed, &a, "endBinding"), None);
    let end = handle_point(&ed, 1);
    ed.pointer_down(end, NONE);
    ed.pointer_move([296.0, 50.0], NONE);
    assert_eq!(
        ed.binding_hint.as_deref(),
        Some(r.as_str()),
        "the target is highlighted on the way"
    );
    ed.pointer_up([296.0, 50.0], NONE);
    assert_eq!(binding(&ed, &a, "endBinding").as_deref(), Some(r.as_str()));
}

#[test]
fn the_panel_shows_what_the_tool_and_selection_can_change() {
    let mut ed = empty();
    assert!(ed.panel().is_none(), "no tool, no selection, no panel");
    ed.tool = Tool::Rectangle;
    let p = ed.panel().unwrap();
    assert_eq!(p.stroke_color, Some(Some("#1e1e1e".into())));
    assert_eq!(p.background_color, Some(Some("transparent".into())));
    assert_eq!(p.fill_style, None, "no fill choices for a transparent background");
    assert_eq!(p.round, Some(Some(true)));
    assert_eq!(p.arrowheads, None);
    assert_eq!(p.font_family, None);
    assert!(!p.actions);

    ed.tool = Tool::Arrow;
    let p = ed.panel().unwrap();
    assert_eq!(p.arrowheads, Some((None, Some("arrow".into()))));
    assert_eq!(p.arrow_type, Some(Some(ArrowType::Round)));
    assert_eq!(p.round, None, "arrows have an arrow type instead of edges");

    ed.tool = Tool::Text;
    let p = ed.panel().unwrap();
    assert_eq!((p.font_family, p.font_size), (Some(Some(5.0)), Some(Some(20.0))));
    assert_eq!(p.text_align, Some(Some("left".into())));
    assert_eq!(p.stroke_width, None);

    // A selection: its own values, or nothing picked when they disagree.
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    let b = rect(&mut ed, 100.0, 0.0, 50.0, 50.0);
    ed.selection = vec![a.clone(), b.clone()];
    ed.set_prop(Prop::StrokeWidth(4.0));
    assert_eq!(get(&ed, &a).stroke_width, 4.0);
    assert_eq!(get(&ed, &b).stroke_width, 4.0);
    ed.selection = vec![a.clone()];
    ed.set_prop(Prop::StrokeWidth(1.0));
    ed.selection = vec![a.clone(), b.clone()];
    let p = ed.panel().unwrap();
    assert_eq!(p.stroke_width, Some(None), "1 and 4: nothing picked");
    assert!(p.actions);
    assert_eq!(ed.style.stroke_width, 1.0, "the last choice is what new shapes get");
}

#[test]
fn changing_properties_is_one_undo_step_each() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 80.0, 40.0);
    let seed = get(&ed, &r).seed;
    ed.set_prop(Prop::BackgroundColor("#a5d8ff".into()));
    assert_eq!(ed.panel().unwrap().fill_style, Some(Some("solid".into())), "fill choices appear with a colour");
    ed.set_prop(Prop::FillStyle("cross-hatch".into()));
    ed.set_prop(Prop::Roughness(2.0));
    ed.set_prop(Prop::Round(false));
    ed.set_prop(Prop::StrokeStyle("dashed".into()));
    ed.set_prop(Prop::Opacity(60.0));
    let e = get(&ed, &r);
    assert_eq!(
        (e.background_color.as_str(), e.fill_style.as_str(), e.roughness, e.roundness, e.stroke_style.as_str(), e.opacity),
        ("#a5d8ff", "cross-hatch", 2.0, None, "dashed", 60.0)
    );
    assert_ne!(e.seed, seed, "a new sloppiness draws afresh");
    ed.undo();
    assert_eq!(get(&ed, &r).opacity, 100.0);
    assert_eq!(get(&ed, &r).stroke_style, "dashed", "one step back is one change back");
    ed.set_prop(Prop::Round(true));
    assert_eq!(get(&ed, &r).roundness.map(|r| r.kind), Some(3.0), "rectangles round adaptively");

    // New elements take the choices.
    let n = rect(&mut ed, 200.0, 0.0, 30.0, 30.0);
    let e = get(&ed, &n);
    assert_eq!((e.background_color.as_str(), e.fill_style.as_str(), e.roughness), ("#a5d8ff", "cross-hatch", 2.0));
}

#[test]
fn arrow_type_and_arrowheads() {
    let mut ed = empty();
    ed.set_prop(Prop::ArrowType(ArrowType::Sharp));
    ed.set_prop(Prop::StartArrowhead(Some("dot".into())));
    ed.tool = Tool::Arrow;
    drag(&mut ed, [0.0, 0.0], [100.0, 0.0], NONE);
    let a = ed.selection[0].clone();
    let e = get(&ed, &a);
    assert_eq!(e.roundness, None, "a sharp arrow");
    assert_eq!(e.linear.as_ref().unwrap().start_arrowhead.as_deref(), Some("dot"));
    ed.set_prop(Prop::EndArrowhead(Some("crowfoot_many".into())));
    ed.set_prop(Prop::ArrowType(ArrowType::Round));
    let e = get(&ed, &a);
    assert_eq!(e.linear.as_ref().unwrap().end_arrowhead.as_deref(), Some("crowfoot_many"));
    assert_eq!(e.roundness.map(|r| r.kind), Some(2.0));
    assert_eq!(e.raw()["endArrowhead"], json!("crowfoot_many"));
}

#[test]
fn font_changes_lay_text_out_again() {
    let mut ed = empty();
    ed.key(Key::Char('t'), NONE);
    ed.pointer_down([100.0, 100.0], NONE);
    let id = ed.editing.clone().unwrap().id;
    ed.set_text("abcd");
    ed.key(Key::Escape, NONE);
    let before = get(&ed, &id).clone();
    assert_eq!((before.width, before.height), (40.0, 25.0));
    ed.set_prop(Prop::FontSize(36.0));
    let e = get(&ed, &id).clone();
    // Approx measures half the size a character: 4 × 18 wide, 36 × 1.25 tall.
    assert_eq!((e.width, e.height), (72.0, 45.0));
    assert_eq!((e.x, e.y), (100.0, 100.0 - 10.0), "left-aligned keeps x, centred vertically");
    ed.set_prop(Prop::FontFamily(6.0));
    let e = get(&ed, &id).clone();
    assert_eq!(e.text.as_ref().unwrap().line_height, 1.35, "Nunito's line height");
    assert_eq!(e.height, 36.0 * 1.35);
    ed.step_font_size(true);
    assert_eq!(get(&ed, &id).text.as_ref().unwrap().font_size, 40.0, "36 + 10%, rounded");
    assert_eq!(ed.font_size, 40.0);

    // A shape's label: the shape is selected, the label changes.
    let r = rect(&mut ed, 0.0, 300.0, 120.0, 60.0);
    ed.selection.clear();
    ed.double_click([0.0, 330.0]);
    ed.set_text("one two");
    ed.key(Key::Escape, NONE);
    ed.selection = vec![r.clone()];
    let p = ed.panel().unwrap();
    assert_eq!(p.font_size, Some(Some(40.0)), "the label's size, shown for its shape");
    assert_eq!(p.vertical_align, Some(Some("middle".into())));
    ed.set_prop(Prop::FontSize(16.0));
    ed.set_prop(Prop::VerticalAlign("top".into()));
    let l = label_of(&ed, &r);
    assert_eq!(l.text.as_ref().unwrap().font_size, 16.0);
    assert_eq!(l.y, get(&ed, &r).y + 5.0, "at the top, inside the padding");
    ed.set_prop(Prop::StrokeColor("#e03131".into()));
    assert_eq!(label_of(&ed, &r).stroke_color, "#e03131", "colour reaches the label");
}

#[test]
fn copying_and_pasting_styles() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    ed.set_prop(Prop::StrokeColor("#2f9e44".into()));
    ed.set_prop(Prop::StrokeWidth(4.0));
    ed.style = Style::default();
    ed.tool = Tool::Ellipse;
    drag(&mut ed, [100.0, 0.0], [150.0, 50.0], NONE);
    let b = ed.selection[0].clone();
    ed.selection = vec![a.clone()];
    assert!(ed.copy_styles());
    ed.selection = vec![b.clone()];
    ed.paste_styles();
    let e = get(&ed, &b);
    assert_eq!((e.stroke_color.as_str(), e.stroke_width), ("#2f9e44", 4.0));
    assert_eq!(e.roundness, None, "an ellipse cannot take the rectangle's corners");
    ed.undo();
    assert_eq!(get(&ed, &b).stroke_width, 2.0);
}

#[test]
fn inserting_an_image_and_pasting_text() {
    let mut ed = empty();
    let file = ImageFile { id: "abc".into(), mime: "image/png".into(), data_url: "data:image/png;base64,AAAA".into(), width: 400.0, height: 200.0 };
    let id = ed.insert_image(&file, [100.0, 100.0], 150.0).unwrap();
    let e = get(&ed, &id).clone();
    assert_eq!((e.x, e.y, e.width, e.height), (100.0 - 150.0, 100.0 - 75.0, 300.0, 150.0), "kept within the height, centred");
    assert_eq!(e.raw()["strokeColor"], json!("transparent"));
    assert_eq!(e.raw()["fileId"], json!("abc"));
    assert_eq!(e.raw()["roundness"], Value::Null);
    assert_eq!(ed.scene.file("abc").map(|(m, _)| m), Some("image/png"));
    assert_eq!(ed.selection, vec![id.clone()]);
    ed.undo();
    assert!(ed.scene.by_id(&id).is_none());

    // Two lines, a blank between: two texts, the second lower.
    assert!(ed.paste_text("hello\n\nworld wide", [0.0, 0.0], 200.0, false));
    assert_eq!(ed.selection.len(), 2);
    let a = get(&ed, &ed.selection[0].clone()).clone();
    let b = get(&ed, &ed.selection[1].clone()).clone();
    assert_eq!((a.x, a.width), (-25.0, 50.0), "centred on the point");
    assert!(b.y > a.y + a.height + 10.0, "a blank line leaves a gap");
    // Longer than the width: wrapped, and no longer auto-sized.
    let mut ed = empty();
    ed.paste_text("one two three four five six", [0.0, 0.0], 100.0, false);
    let t = get(&ed, &ed.selection[0].clone()).clone();
    assert!(t.text.as_ref().unwrap().text.contains('\n'));
    assert_eq!(t.raw()["autoResize"], json!(false));
    assert!(!ed.paste_text("  \n ", [0.0, 0.0], 100.0, false), "nothing to paste");
}

#[test]
fn the_eraser_marks_what_it_passes_and_deletes_on_release() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    let b = rect(&mut ed, 100.0, 0.0, 50.0, 50.0);
    let c = rect(&mut ed, 200.0, 0.0, 50.0, 50.0);
    // a and b grouped: touching b takes a too.
    ed.selection = vec![a.clone(), b.clone()];
    ed.group();
    ed.key(Key::Char('e'), NONE);
    assert_eq!(ed.tool, Tool::Eraser);
    ed.pointer_down([150.0, 25.0], NONE);
    ed.pointer_move([150.0, 60.0], NONE);
    assert_eq!(ed.erasing, HashSet::from([a.clone(), b.clone()]), "the group, marked");
    ed.pointer_move([200.0, 25.0], NONE);
    assert!(ed.erasing.contains(&c));
    ed.pointer_move([210.0, 25.0], Modifiers { alt: true, ..NONE });
    assert!(!ed.erasing.contains(&c), "Alt takes it back");
    ed.pointer_up([210.0, 25.0], NONE);
    assert!(ed.erasing.is_empty());
    assert!(get(&ed, &a).is_deleted && get(&ed, &b).is_deleted);
    assert!(!get(&ed, &c).is_deleted);
    ed.undo();
    assert!(!get(&ed, &a).is_deleted, "one undo brings them back");

    // Escape erases nothing.
    ed.pointer_down([225.0, 0.0], NONE);
    assert!(ed.erasing.contains(&c));
    ed.key(Key::Escape, NONE);
    assert!(ed.erasing.is_empty());
    assert!(!get(&ed, &c).is_deleted);
}

#[test]
fn align_distribute_flip_and_lock() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    let b = rect(&mut ed, 100.0, 40.0, 30.0, 30.0);
    let c = rect(&mut ed, 300.0, 10.0, 50.0, 20.0);
    ed.selection = vec![a.clone(), b.clone(), c.clone()];
    ed.key(Key::Up, CTRL_SHIFT);
    assert_eq!([get(&ed, &a).y, get(&ed, &b).y, get(&ed, &c).y], [0.0, 0.0, 0.0], "aligned to the top");
    ed.align(Align::CenterY);
    assert_eq!(get(&ed, &b).y, 25.0 - 15.0);
    // Widths 50 + 30 + 50 across 0..350: gaps of 110.
    ed.key(Key::Char('h'), Modifiers { alt: true, ..NONE });
    assert_eq!(get(&ed, &b).x, 160.0);
    assert_eq!((get(&ed, &a).x, get(&ed, &c).x), (0.0, 300.0), "the outer ones stay");
    ed.undo();
    assert_eq!(get(&ed, &b).x, 100.0, "one undo step");

    // Flip: mirrored about the selection's middle, turns reversed.
    ed.selection = vec![a.clone(), c.clone()];
    ed.key(Key::Char('h'), SHIFT);
    assert_eq!((get(&ed, &a).x, get(&ed, &c).x), (300.0, 0.0));
    ed.tool = Tool::Line;
    drag(&mut ed, [0.0, 200.0], [100.0, 250.0], NONE);
    let l = ed.selection[0].clone();
    ed.flip(Axis::X);
    let e = get(&ed, &l);
    assert_eq!(e.linear.as_ref().unwrap().points, vec![[0.0, 0.0], [-100.0, 50.0]]);
    assert_eq!(e.x, 100.0, "the same place, mirrored");

    // Lock: cannot be picked or moved; unlock all brings it back selected.
    ed.selection = vec![a.clone()];
    ed.key(Key::Char('l'), CTRL_SHIFT);
    assert_eq!(get(&ed, &a).raw()["locked"], json!(true));
    ed.selection.clear();
    assert!(ed.element_at([310.0, 10.0]).is_none_or(|e| e.id != a));
    ed.select_all();
    assert!(!ed.selection.contains(&a));
    ed.selection.clear();
    ed.unlock_all();
    assert_eq!(ed.selection, vec![a.clone()]);
    assert_eq!(get(&ed, &a).raw()["locked"], json!(false));
}

#[test]
fn links_are_set_cleaned_and_found_by_their_icon() {
    assert_eq!(normalize_link("  https://example.com/a \"b\" "), "https://example.com/a %22b%22");
    assert_eq!(normalize_link("JavaScript:alert(1)"), "about:blank");
    assert_eq!(normalize_link(" java\tscript:alert(1)"), "about:blank");
    assert_eq!(normalize_link("mailto:someone@example.com"), "mailto:someone@example.com");

    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 100.0, 50.0);
    assert_eq!(ed.link_target(), Some((r.clone(), String::new())));
    ed.set_link("https://example.com");
    assert_eq!(get(&ed, &r).raw()["link"], json!("https://example.com"));
    // The icon sits above the top right corner; only when not selected.
    let [x, y, w, h] = link_handle(get(&ed, &r), 1.0);
    let icon = [x + w / 2.0, y + h / 2.0];
    assert!(icon[0] > 95.0 && icon[1] < 0.0, "{icon:?}");
    assert_eq!(ed.link_at(icon), None, "selected: no link to follow");
    ed.selection.clear();
    assert_eq!(ed.link_at(icon).as_deref(), Some("https://example.com"));
    assert_eq!(ed.link_at([50.0, 25.0]), None);
    ed.selection = vec![r.clone()];
    ed.set_link("   ");
    assert_eq!(get(&ed, &r).raw()["link"], Value::Null, "empty removes it");
    ed.undo();
    assert_eq!(get(&ed, &r).link.as_deref(), Some("https://example.com"));

    // Element links point inside the drawing.
    let other = rect(&mut ed, 300.0, 0.0, 10.0, 10.0);
    assert_eq!(ed.link_targets(&format!("https://excalidraw.com/?element={other}")), vec![other.clone()]);
    assert!(ed.link_targets("https://example.com/?q=1").is_empty());
}

#[test]
fn the_grid_snaps_new_shapes_moves_and_resizes() {
    let mut ed = empty();
    assert_eq!(ed.grid_size(), None);
    ed.toggle_grid();
    assert_eq!(ed.grid_size(), Some(20.0));
    assert_eq!(ed.scene.app_state("gridModeEnabled"), Some(&json!(true)), "kept with the drawing");
    let r = rect(&mut ed, 13.0, 27.0, 50.0, 50.0);
    let e = get(&ed, &r);
    assert_eq!((e.x, e.y, e.width, e.height), (20.0, 20.0, 40.0, 60.0), "corners on the grid: 13→20, 63→60, 27→20, 77→80");
    // A move lands the top left on the grid; Ctrl moves freely.
    drag(&mut ed, [30.0, 30.0], [37.0, 52.0], NONE);
    assert_eq!((get(&ed, &r).x, get(&ed, &r).y), (20.0, 40.0));
    drag(&mut ed, [30.0, 50.0], [33.0, 50.0], CTRL);
    assert_eq!(get(&ed, &r).x, 23.0);
    ed.toggle_grid();
    assert_eq!(ed.grid_size(), None);
    let free = rect(&mut ed, 13.0, 207.0, 50.0, 50.0);
    assert_eq!(get(&ed, &free).x, 13.0, "off: no snapping");
}

#[test]
fn frames_take_in_what_is_inside_and_carry_it() {
    let mut ed = empty();
    let inside = rect(&mut ed, 20.0, 20.0, 40.0, 40.0);
    let half = rect(&mut ed, 180.0, 20.0, 60.0, 40.0);
    let outside = rect(&mut ed, 400.0, 20.0, 40.0, 40.0);
    ed.key(Key::Char('f'), NONE);
    assert_eq!(ed.tool, Tool::Frame);
    drag(&mut ed, [0.0, 0.0], [200.0, 100.0], NONE);
    let f = ed.selection[0].clone();
    let fe = get(&ed, &f);
    assert_eq!(fe.kind, Kind::Frame);
    assert_eq!((fe.raw()["strokeColor"].clone(), fe.raw()["roughness"].clone(), fe.raw()["name"].clone()), (json!("#bbb"), json!(0), Value::Null));
    assert_eq!(get(&ed, &inside).frame_id.as_deref(), Some(f.as_str()), "wholly inside: taken in");
    assert_eq!(get(&ed, &half).frame_id, None, "half in: not");
    assert_eq!(ed.frame_title(&f), "Frame");

    // The frame moves what it holds.
    drag(&mut ed, [40.0, 0.0], [40.0, 200.0], NONE);
    assert_eq!(get(&ed, &f).y, 200.0);
    assert_eq!(get(&ed, &inside).y, 220.0);
    // Its name picks it.
    ed.selection.clear();
    assert_eq!(ed.frame_name_at([10.0, 195.0]), Some(f.clone()));

    // Dragged onto the frame, a shape joins it; dragged off, it leaves.
    ed.selection = vec![outside.clone()];
    drag(&mut ed, [410.0, 20.0], [110.0, 240.0], NONE);
    assert_eq!(get(&ed, &outside).frame_id.as_deref(), Some(f.as_str()));
    ed.selection = vec![inside.clone()];
    drag(&mut ed, [30.0, 220.0], [600.0, 600.0], NONE);
    assert_eq!(get(&ed, &inside).frame_id, None);

    // Renamed; deleting the frame deletes what it holds.
    ed.rename_frame(&f, "Login screen");
    assert_eq!(ed.frame_title(&f), "Login screen");
    ed.selection = vec![f.clone()];
    ed.key(Key::Delete, NONE);
    assert!(get(&ed, &outside).is_deleted);
    assert!(!get(&ed, &inside).is_deleted);
}

#[test]
fn elbow_arrows_route_bind_and_follow() {
    let orthogonal = |e: &Element| {
        let pts = &e.linear.as_ref().unwrap().points;
        pts.windows(2).all(|w| w[0][0] == w[1][0] || w[0][1] == w[1][1])
    };
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 100.0, 60.0);
    let b = rect(&mut ed, 300.0, 200.0, 100.0, 60.0);
    ed.set_prop(Prop::ArrowType(ArrowType::Elbow));
    ed.tool = Tool::Arrow;
    drag(&mut ed, [50.0, 30.0], [350.0, 230.0], NONE);
    let arrow = ed.selection[0].clone();
    let e = get(&ed, &arrow).clone();
    assert!(e.linear.as_ref().unwrap().elbowed);
    assert!(orthogonal(&e), "{:?}", e.linear.as_ref().unwrap().points);
    assert!(e.linear.as_ref().unwrap().points.len() >= 3, "it turns");
    assert_eq!(binding(&ed, &arrow, "startBinding").as_deref(), Some(a.as_str()));
    assert_eq!(binding(&ed, &arrow, "endBinding").as_deref(), Some(b.as_str()));
    assert!(e.raw()["endBinding"]["fixedPoint"].is_array(), "bound by fixed point");
    assert_eq!(e.raw()["fixedSegments"], Value::Null);

    // Moving a shape routes it again, still in right angles, to its new place.
    ed.selection = vec![b.clone()];
    ed.translate_selected(0.0, 200.0);
    let e = get(&ed, &arrow).clone();
    assert!(orthogonal(&e));
    let end = end_of(&ed, &arrow);
    assert!(end[1] > 380.0 && end[1] < 480.0, "near the moved shape: {end:?}");

    // Back to a straight arrow: two points, bound by focus and gap.
    ed.selection = vec![arrow.clone()];
    ed.set_prop(Prop::ArrowType(ArrowType::Sharp));
    let e = get(&ed, &arrow).clone();
    assert!(!e.linear.as_ref().unwrap().elbowed);
    assert_eq!(e.linear.as_ref().unwrap().points.len(), 2);
    assert!(e.raw()["endBinding"]["focus"].is_number());
    assert!(e.raw()["endBinding"].get("fixedPoint").is_none());
    assert!(ed.handles().is_some());
}

fn near(a: Point, b: Point) -> bool {
    geometry::distance(a, b) < 1e-6
}

#[test]
fn a_rotated_line_keeps_its_other_points_in_place() {
    let mut ed = empty();
    ed.tool = Tool::Line;
    drag(&mut ed, [0.0, 0.0], [200.0, 0.0], NONE);
    let l = ed.selection[0].clone();
    ed.change(&l, vec![update_num("angle", std::f64::consts::FRAC_PI_4)]);
    let (start, end) = (handle_point(&ed, 0), handle_point(&ed, 1));
    let to = [end[0] + 90.0, end[1] - 40.0];
    drag(&mut ed, end, to, NONE);
    assert!(near(handle_point(&ed, 0), start), "the other end stays");
    assert!(near(handle_point(&ed, 1), to), "the dragged one is under the pointer");
    // The start too, which is the element's origin.
    let from = [start[0] - 30.0, start[1] + 70.0];
    drag(&mut ed, start, from, NONE);
    assert!(near(handle_point(&ed, 0), from));
    assert!(near(handle_point(&ed, 1), to));
}

#[test]
fn a_rotated_bound_arrow_keeps_its_free_end_in_place() {
    let mut ed = empty();
    let r = rect(&mut ed, 200.0, 0.0, 100.0, 100.0);
    ed.tool = Tool::Arrow;
    drag(&mut ed, [0.0, 50.0], [195.0, 50.0], NONE);
    let a = ed.selection[0].clone();
    assert_eq!(binding(&ed, &a, "endBinding").as_deref(), Some(r.as_str()));
    ed.change(&a, vec![update_num("angle", 0.5)]);
    let start = handle_point(&ed, 0);
    ed.selection = vec![r];
    ed.translate_selected(40.0, 120.0);
    ed.selection = vec![a];
    assert!(near(handle_point(&ed, 0), start));
}

#[test]
fn a_shape_whose_label_was_deleted_can_have_another() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 300.0, 200.0);
    ed.double_click([0.0, 100.0]);
    ed.set_text("old");
    ed.finish_text();
    let old = ed.bound_text_of(&r).unwrap();
    ed.selection = vec![old.clone()];
    ed.delete_selected();
    assert!(ed.bound_text_of(&r).is_none());
    assert_eq!(get(&ed, &r).raw()["boundElements"], Value::Null);
    ed.undo();
    assert_eq!(ed.bound_text_of(&r), Some(old));
    ed.redo();
    assert!(ed.edit_at_element(&r));
    ed.set_text("new");
    ed.finish_text();
    assert_eq!(label_of(&ed, &r).text.unwrap().text, "new");
}

#[test]
fn undo_while_typing_takes_the_typing_back_and_nothing_else() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 100.0, 100.0);
    ed.start_text([300.0, 300.0]);
    ed.set_text("word");
    ed.undo();
    assert!(ed.editing.is_none());
    assert_eq!(ed.ids(), vec![r.clone()], "the text goes, the rectangle stays");
    ed.redo();
    assert_eq!(ed.ids().len(), 2);
    // Nothing typed: it is no action, and what was undone can be redone.
    ed.undo();
    ed.start_text([300.0, 300.0]);
    ed.redo();
    assert_eq!(ed.ids().len(), 2);
}

#[test]
fn copying_a_frame_brings_the_images_in_it() {
    let mut ed = empty();
    let file = ImageFile { id: "abc".into(), mime: "image/png".into(), data_url: "data:image/png;base64,AAAA".into(), width: 40.0, height: 20.0 };
    ed.insert_image(&file, [100.0, 100.0], 150.0).unwrap();
    ed.tool = Tool::Frame;
    drag(&mut ed, [0.0, 0.0], [200.0, 200.0], NONE);
    assert_eq!(ed.selection.len(), 1, "only the frame");
    let copied = ed.copy().unwrap();
    let mut other = empty();
    assert!(other.paste(&copied, [0.0, 0.0]));
    assert!(other.scene.file("abc").is_some());
}

const ALT: Modifiers = Modifiers { shift: false, alt: true, ctrl: false };

fn click(ed: &mut Editor, p: Point) {
    ed.pointer_move(p, NONE);
    ed.pointer_down(p, NONE);
    ed.pointer_up(p, NONE);
}

fn points(ed: &Editor, id: &str) -> Vec<Point> {
    get(ed, id).linear.as_ref().unwrap().points.clone()
}

#[test]
fn a_line_is_drawn_by_clicking_its_points() {
    for end in [Key::Escape, Key::Enter] {
        let mut ed = empty();
        ed.tool = Tool::Line;
        for p in [[0.0, 0.0], [100.0, -50.0], [200.0, 0.0]] {
            click(&mut ed, p);
        }
        ed.pointer_move([300.0, 90.0], NONE);
        assert_eq!(points(&ed, &ed.ids()[0]).len(), 4, "the next segment follows the pointer");
        assert!(ed.key(end, NONE));
        let id = ed.ids()[0].clone();
        assert_eq!(points(&ed, &id), [[0.0, 0.0], [100.0, -50.0], [200.0, 0.0]], "only what was clicked stays");
        assert_eq!((ed.tool, &ed.selection), (Tool::Selection, &vec![id]));
        ed.undo();
        assert!(ed.ids().is_empty(), "one undo step");
    }
}

#[test]
fn a_line_by_clicks_ends_on_its_last_point_or_its_first() {
    let mut ed = empty();
    ed.tool = Tool::Arrow;
    for p in [[0.0, 0.0], [100.0, 0.0], [100.0, 80.0], [102.0, 81.0]] {
        click(&mut ed, p);
    }
    let id = ed.ids()[0].clone();
    assert!(!ed.is_busy(), "a click on the last point ends it");
    assert_eq!(points(&ed, &id).len(), 3);

    ed.tool = Tool::Line;
    for p in [[0.0, 200.0], [100.0, 200.0], [100.0, 300.0], [3.0, 202.0]] {
        click(&mut ed, p);
    }
    assert!(!ed.is_busy(), "back at the first point, it closes");
    let line = points(&ed, &ed.ids()[1]);
    assert_eq!((line.len(), line[3]), (4, [0.0, 0.0]));
}

#[test]
fn a_line_left_after_one_click_is_nothing_and_any_action_ends_one() {
    let mut ed = empty();
    ed.tool = Tool::Line;
    click(&mut ed, [0.0, 0.0]);
    ed.pointer_move([50.0, 50.0], NONE);
    ed.key(Key::Escape, NONE);
    assert!(ed.ids().is_empty() && !ed.can_undo());

    ed.tool = Tool::Line;
    click(&mut ed, [0.0, 0.0]);
    click(&mut ed, [50.0, 50.0]);
    ed.pointer_move([90.0, 0.0], NONE);
    ed.undo();
    assert!(ed.ids().is_empty(), "undo ends the line, then takes it back");
    ed.redo();
    assert_eq!(points(&ed, &ed.ids()[0]).len(), 2);
}

#[test]
fn arrows_by_clicks_bind_and_elbow_arrows_end_on_the_second() {
    for elbow in [false, true] {
        let mut ed = empty();
        let a = rect(&mut ed, 0.0, 0.0, 100.0, 100.0);
        let b = rect(&mut ed, 300.0, 0.0, 100.0, 100.0);
        ed.style.elbow = elbow;
        ed.tool = Tool::Arrow;
        click(&mut ed, [105.0, 50.0]);
        click(&mut ed, [295.0, 50.0]);
        assert_eq!(ed.is_busy(), !elbow);
        ed.key(Key::Escape, NONE);
        let arrow = ed.ids()[2].clone();
        let bound = ed.bindings_of(get(&ed, &arrow));
        assert_eq!(bound, [(true, a), (false, b)], "elbow: {elbow}");
    }
}

#[test]
fn alt_drag_leaves_the_original_and_drags_a_copy() {
    let mut ed = empty();
    let id = rect(&mut ed, 0.0, 0.0, 100.0, 60.0);
    ed.edit_at_element(&id);
    ed.set_text("hi");
    ed.finish_text();
    let label = ed.bound_text_of(&id).unwrap();
    drag(&mut ed, [25.0, 0.0], [225.0, 100.0], ALT);
    assert_eq!((get(&ed, &id).x, get(&ed, &id).y), (0.0, 0.0));
    let [copy] = ed.selection.clone().try_into().unwrap();
    assert_ne!(copy, id);
    assert_eq!((get(&ed, &copy).x, get(&ed, &copy).y), (200.0, 100.0));
    let copied = ed.bound_text_of(&copy).unwrap();
    assert_ne!(copied, label, "its label is a copy too");
    assert_eq!(get(&ed, &copied).x - get(&ed, &label).x, 200.0);
    assert_eq!(ed.ids().len(), 4);
    ed.undo();
    assert_eq!(ed.ids().len(), 2, "one undo step");

    drag(&mut ed, [25.0, 0.0], [26.0, 0.0], ALT);
    assert_eq!(ed.ids().len(), 2, "a click with Alt copies nothing");
}

#[test]
fn double_click_enters_a_group() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 50.0, 50.0);
    let b = rect(&mut ed, 100.0, 0.0, 50.0, 50.0);
    let c = rect(&mut ed, 200.0, 0.0, 50.0, 50.0);
    ed.select(vec![a.clone(), b.clone()]);
    ed.group();
    ed.select(vec![a.clone(), c.clone()]);
    ed.group();
    ed.selection.clear();

    click(&mut ed, [0.0, 25.0]);
    assert_eq!(ed.selection.len(), 3, "a click picks the outermost group");
    ed.double_click([0.0, 25.0]);
    assert_eq!(ed.selection.len(), 2, "then the group inside it");
    assert!(ed.can_ungroup());
    ed.double_click([0.0, 25.0]);
    assert_eq!(ed.selection, std::slice::from_ref(&a), "then the shape");
    assert!(ed.editing.is_none() && !ed.can_ungroup());
    assert_eq!(ed.editing_group_bounds(), Some([0.0, 0.0, 150.0, 50.0]));

    drag(&mut ed, [14.0, 0.0], [14.0, 100.0], NONE);
    assert_eq!((get(&ed, &a).y, get(&ed, &b).y), (100.0, 0.0), "moved alone");
    click(&mut ed, [100.0, 25.0]);
    assert_eq!(ed.selection, [b], "a neighbour in the group is picked alone too");
    ed.duplicate();
    assert_eq!(get(&ed, &ed.selection[0]).group_ids.len(), 2, "a copy made in the group stays in it");

    click(&mut ed, [200.0, 25.0]);
    assert_eq!(ed.selection.len(), 4, "outside the group being edited: the whole again");
    click(&mut ed, [500.0, 500.0]);
    click(&mut ed, [0.0, 125.0]);
    assert_eq!(ed.selection.len(), 4, "a click on nothing leaves the group");
}

#[test]
fn grouping_inside_a_group_nests() {
    let mut ed = empty();
    let ids: Vec<String> = (0..3).map(|i| rect(&mut ed, f64::from(i) * 100.0, 0.0, 50.0, 50.0)).collect();
    ed.select_all();
    ed.group();
    let outer = get(&ed, &ids[0]).group_ids[0].clone();
    ed.double_click([0.0, 25.0]);
    ed.pointer_down([100.0, 25.0], SHIFT);
    ed.pointer_up([100.0, 25.0], SHIFT);
    ed.group();
    assert_eq!(get(&ed, &ids[0]).group_ids.len(), 2);
    assert_eq!(get(&ed, &ids[0]).group_ids[1], outer, "the new group is inside");
    ed.ungroup();
    assert_eq!(get(&ed, &ids[0]).group_ids, [outer], "only the inner one is undone");
}

#[test]
fn ctrl_arrow_adds_joined_shapes() {
    let mut ed = empty();
    let id = rect(&mut ed, 0.0, 0.0, 100.0, 60.0);
    assert!(ed.key(Key::Right, CTRL));
    assert_eq!((get(&ed, &id).x, ed.erasing.len()), (0.0, 2), "a faint shape and arrow, nothing nudged");
    assert!(ed.ctrl_released());
    let node = ed.selection[0].clone();
    assert_eq!((get(&ed, &node).x, get(&ed, &node).y, get(&ed, &node).width), (200.0, 0.0, 100.0));
    assert!(ed.erasing.is_empty());
    let arrow = ed.ids()[2].clone();
    assert_eq!(ed.bindings_of(get(&ed, &arrow)), [(true, id.clone()), (false, node.clone())]);
    assert!(get(&ed, &arrow).linear.as_ref().unwrap().elbowed);
    let p = points(&ed, &arrow);
    assert_eq!(p.len(), 2, "straight across: {p:?}");

    // The next on that side goes beside the first.
    ed.select(vec![id.clone()]);
    ed.key(Key::Right, CTRL);
    ed.ctrl_released();
    assert_eq!((get(&ed, &ed.selection[0]).x, get(&ed, &ed.selection[0]).y), (200.0, 160.0));
    ed.undo();
    assert_eq!(ed.ids().len(), 3, "one undo step");

    // Pressed twice: two, spread about the middle. Another arrow starts over.
    ed.select(vec![id.clone()]);
    ed.key(Key::Down, CTRL);
    ed.key(Key::Down, CTRL);
    assert_eq!(ed.ids().len(), 7);
    ed.key(Key::Up, CTRL);
    assert_eq!(ed.ids().len(), 5);
    ed.key(Key::Escape, CTRL);
    assert_eq!(ed.ids().len(), 3, "Escape drops them");
    assert!(!ed.ctrl_released());
    let bound = get(&ed, &id).raw()["boundElements"].as_array().unwrap().len();
    assert_eq!(bound, 1, "and the shape forgets their arrows");
}

#[test]
fn text_goes_into_a_shape_and_out_again() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 200.0, 100.0);
    ed.paste_text("hello there", [400.0, 300.0], 500.0, false);
    let t = ed.selection[0].clone();
    assert!(!ed.can_bind_text());
    ed.select(vec![r.clone(), t.clone()]);
    assert!(ed.can_bind_text());
    ed.bind_text();
    assert_eq!((ed.bound_text_of(&r), &ed.selection), (Some(t.clone()), &vec![r.clone()]));
    let e = get(&ed, &t);
    assert_eq!((e.x + e.width / 2.0, e.y + e.height / 2.0), (100.0, 50.0), "centred in it");
    assert!(ed.can_unbind_text());
    ed.unbind_text();
    assert_eq!(ed.bound_text_of(&r), None);
    assert!(get(&ed, &t).text.as_ref().unwrap().container_id.is_none());

    ed.select(vec![t.clone()]);
    ed.wrap_text();
    let shape = ed.selection[0].clone();
    assert_eq!(ed.bound_text_of(&shape), Some(t.clone()));
    assert_eq!(get(&ed, &shape).width, get(&ed, &t).width + 10.0);
    assert!(ed.scene.position(&shape) < ed.scene.position(&t));
}

#[test]
fn letters_with_alt_or_shift_pick_no_tool() {
    let mut ed = empty();
    for m in [ALT, SHIFT] {
        assert!(!ed.key(Key::Char('r'), m));
        assert_eq!(ed.tool, Tool::Selection);
    }
}

#[test]
fn plain_paste_keeps_the_lines_together() {
    let mut ed = empty();
    ed.paste_text("one\ntwo", [0.0, 0.0], 500.0, true);
    assert_eq!(ed.ids().len(), 1);
    assert_eq!(get(&ed, &ed.ids()[0]).text.as_ref().unwrap().text, "one\ntwo");
}

#[test]
fn a_rounded_line_of_three_points_has_its_handles() {
    let mut ed = empty();
    ed.style.round = true;
    ed.tool = Tool::Line;
    for p in [[0.0, 0.0], [200.0, 0.0], [200.0, 200.0]] {
        ed.pointer_move(p, NONE);
        ed.pointer_down(p, NONE);
        ed.pointer_up(p, NONE);
    }
    ed.key(Key::Escape, NONE);
    assert!(get(&ed, &ed.selection[0].clone()).roundness.is_some());
    assert_eq!(ed.point_handles().len(), 5, "three points, two middles");
}

#[test]
fn a_labelled_shape_is_picked_anywhere_inside() {
    let mut ed = empty();
    let r = rect(&mut ed, 0.0, 0.0, 200.0, 200.0);
    assert!(ed.element_at([30.0, 160.0]).is_none(), "empty and unfilled: only its outline");
    assert!(ed.edit_at_element(&r));
    ed.set_text("hi");
    ed.finish_text();
    assert_eq!(ed.element_at([30.0, 160.0]).map(|e| e.id.clone()), Some(r));
}

#[test]
fn a_side_is_resized_from_just_outside_and_moved_from_its_outline() {
    let mut ed = empty();
    let id = rect(&mut ed, 0.0, 0.0, 200.0, 100.0);
    let at = |ed: &Editor, p| ed.handles().unwrap().at(p, ed.zoom);
    assert_eq!(ed.handles().unwrap().handles.len(), 5, "no handles drawn on the sides");
    // All along the side, not only in its middle.
    assert_eq!(at(&ed, [-3.0, 50.0]), Some(Handle::W));
    assert_eq!(at(&ed, [-3.0, 30.0]), Some(Handle::W));
    assert_eq!(at(&ed, [100.0, 105.0]), Some(Handle::S));
    // On the outline, and too far out.
    assert_eq!(at(&ed, [0.0, 50.0]), None);
    assert_eq!(at(&ed, [-9.0, 50.0]), None);
    drag(&mut ed, [0.0, 50.0], [40.0, 70.0], NONE);
    let e = get(&ed, &id);
    assert_eq!((e.x, e.y, e.width, e.height), (40.0, 20.0, 200.0, 100.0), "moved");
    drag(&mut ed, [36.0, 70.0], [16.0, 70.0], NONE);
    let e = get(&ed, &id);
    assert!((e.x - 20.0).abs() < 1e-9 && (e.width - 220.0).abs() < 1e-9, "resized: {} {}", e.x, e.width);
    // Zoomed out, the reach is the same on screen.
    ed.zoom = 0.5;
    assert_eq!(at(&ed, [6.0, 70.0]), Some(Handle::W));
}

#[test]
fn a_text_pulled_by_its_side_wraps() {
    let mut ed = empty();
    ed.paste_text("one two three four", [0.0, 0.0], 1000.0, false);
    let id = ed.selection[0].clone();
    let before = get(&ed, &id).clone();
    let size = before.text.as_ref().unwrap().font_size;
    let (right, middle) = (before.x + before.width, before.y + before.height / 2.0);
    // The left side in by half: the right one stays.
    drag(&mut ed, [before.x - 4.0, middle], [before.x - 4.0 + before.width / 2.0, middle], NONE);
    let e = get(&ed, &id).clone();
    let t = e.text.as_ref().unwrap();
    assert!((e.width - before.width / 2.0).abs() < 1e-6, "{}", e.width);
    assert!((e.x + e.width - right).abs() < 1e-6);
    assert_eq!(e.y, before.y);
    assert!(t.text.contains('\n') && e.height > before.height);
    assert_eq!(t.font_size, size, "the letters keep their size");
    assert!(!auto_resize(&e));
    // Typing keeps the width.
    ed.edit_at_element(&id);
    ed.set_text("one two three four five six seven");
    ed.finish_text();
    let typed = get(&ed, &id).clone();
    assert_eq!((typed.width, typed.x), (e.width, e.x));
    assert!(typed.height > e.height);
    // And back to its own width, on one line.
    assert!(ed.can_auto_resize());
    ed.enable_auto_resize();
    let back = get(&ed, &id);
    assert_eq!(back.text.as_ref().unwrap().text, "one two three four five six seven");
    assert_eq!(back.height, before.height);
    assert!(!ed.can_auto_resize());
    ed.undo();
    assert!(ed.can_auto_resize());
}

/// A 400 x 200 picture shown at half that, from (0, 0) to (200, 100).
fn picture(ed: &mut Editor) -> String {
    let file = ImageFile { id: "p".into(), mime: "image/png".into(), data_url: "data:".into(), width: 400.0, height: 200.0 };
    ed.insert_image(&file, [100.0, 50.0], 100.0).unwrap()
}

fn crop_of(ed: &Editor, id: &str) -> Option<[f64; 6]> {
    get(ed, id).image.as_ref().unwrap().crop.map(|c| c.map(f64::round))
}

#[test]
fn cropping_an_image() {
    let mut ed = empty();
    let id = picture(&mut ed);
    ed.start_crop([400.0, 200.0]);
    assert!(ed.cropping().is_some() && ed.uncropped().is_none());
    // The left side in by 50: a quarter of the picture.
    drag(&mut ed, [-2.0, 50.0], [48.0, 50.0], NONE);
    let e = get(&ed, &id).clone();
    assert_eq!((e.x.round(), e.width.round()), (50.0, 150.0));
    assert_eq!(crop_of(&ed, &id), Some([100.0, 0.0, 300.0, 200.0, 400.0, 200.0]));
    let (centre, size) = ed.uncropped().unwrap();
    assert_eq!((centre.map(f64::round), size.map(f64::round)), ([100.0, 50.0], [200.0, 100.0]), "where it was");
    // Dragged inside: the picture moves by the same, no further than its edge.
    drag(&mut ed, [100.0, 50.0], [120.0, 50.0], NONE);
    assert_eq!(crop_of(&ed, &id), Some([60.0, 0.0, 300.0, 200.0, 400.0, 200.0]));
    assert_eq!(get(&ed, &id).x, e.x, "the image stays");
    drag(&mut ed, [100.0, 50.0], [190.0, 50.0], NONE);
    assert_eq!(crop_of(&ed, &id).unwrap()[0], 0.0);
    // The right side pulled out past the picture stops at its edge: all of
    // it shows, and the crop is gone.
    drag(&mut ed, [202.0, 50.0], [900.0, 50.0], NONE);
    assert_eq!(crop_of(&ed, &id), None);
    assert_eq!(get(&ed, &id).width.round(), 200.0);
    // Undo goes through the steps, and a press elsewhere ends it.
    ed.undo();
    assert!(crop_of(&ed, &id).is_some());
    ed.pointer_down([600.0, 600.0], NONE);
    ed.pointer_up([600.0, 600.0], NONE);
    assert!(ed.cropping().is_none());
}

#[test]
fn cropping_a_flipped_image_and_keeping_its_shape() {
    let mut ed = empty();
    let id = picture(&mut ed);
    ed.flip(Axis::X);
    ed.start_crop([400.0, 200.0]);
    // Shown mirrored, its left is the picture's right.
    drag(&mut ed, [-2.0, 50.0], [48.0, 50.0], NONE);
    assert_eq!(crop_of(&ed, &id), Some([0.0, 0.0, 300.0, 200.0, 400.0, 200.0]));
    ed.undo();
    // Shift: a corner keeps the proportions, down to ten at the least.
    drag(&mut ed, [204.0, 104.0], [104.0, 104.0], SHIFT);
    let e = get(&ed, &id).clone();
    assert!((e.width / e.height - 2.0).abs() < 1e-9, "{} x {}", e.width, e.height);
    drag(&mut ed, [e.x + e.width + 4.0, e.y + e.height + 4.0], [-900.0, -900.0], NONE);
    let e = get(&ed, &id);
    assert_eq!((e.width, e.height), (10.0, 10.0));
    assert!(ed.key(Key::Escape, NONE) && ed.cropping().is_none());
    assert_eq!(ed.selection.len(), 1, "still selected");
}

/// Three rectangles in a row, 100 wide, the last a little out of place.
fn snapping_row() -> Editor {
    let mut ed = empty();
    for (x, y) in [(0.0, 0.0), (150.0, 0.0), (400.0, 300.0)] {
        ed.tool = Tool::Rectangle;
        drag(&mut ed, [x, y], [x + 100.0, y + 100.0], NONE);
    }
    ed.snapping = true;
    ed
}

fn drag_with(ed: &mut Editor, a: Point, b: Point, m: Modifiers) -> Vec<SnapLine> {
    ed.pointer_down(a, m);
    ed.pointer_move(b, m);
    let lines = ed.snap_lines.clone();
    ed.pointer_up(b, m);
    assert!(ed.snap_lines.is_empty());
    lines
}

#[test]
fn a_dragged_shape_lines_up_with_the_others() {
    let mut ed = snapping_row();
    // Its left side 5 short of the second one's: they meet, with a line
    // through both sides' corners.
    let lines = drag_with(&mut ed, [400.0, 350.0], [145.0, 350.0], NONE);
    let last = ed.scene.elements[2].clone();
    assert_eq!((last.x, last.y), (150.0, 300.0));
    assert!(lines.contains(&SnapLine::Points(vec![[150.0, 0.0], [150.0, 100.0], [150.0, 300.0], [150.0, 400.0]])), "{lines:?}");
    // Ctrl leaves the lines; a click moves nothing.
    drag_with(&mut ed, [150.0, 350.0], [153.0, 350.0], Modifiers { ctrl: true, ..NONE });
    assert_eq!(ed.scene.elements[2].x, 153.0);
    drag_with(&mut ed, [153.0, 350.0], [153.0, 350.0], NONE);
    assert_eq!(ed.scene.elements[2].x, 153.0);
    // Off, nothing snaps, and Ctrl snaps instead.
    ed.snapping = false;
    drag_with(&mut ed, [153.0, 350.0], [154.0, 350.0], NONE);
    assert_eq!(ed.scene.elements[2].x, 154.0);
    drag_with(&mut ed, [154.0, 350.0], [155.0, 350.0], Modifiers { ctrl: true, ..NONE });
    assert_eq!(ed.scene.elements[2].x, 150.0);
}

#[test]
fn a_dragged_shape_keeps_the_distance_between_the_others() {
    let mut ed = snapping_row();
    // 50 between the first two: 50 after the second is 300.
    let lines = drag_with(&mut ed, [400.0, 350.0], [303.0, 83.0], NONE);
    let last = ed.scene.elements[2].clone();
    assert_eq!((last.x, last.y), (300.0, 33.0));
    let gap = |from: f64, to: f64| SnapLine::Gap { from: [from, 66.5], to: [to, 66.5], horizontal: true };
    assert_eq!(lines, vec![gap(100.0, 150.0), gap(250.0, 300.0)]);
}

#[test]
fn resizing_and_drawing_snap() {
    let mut ed = snapping_row();
    ed.selection = vec![ed.scene.elements[2].id.clone()];
    // The left side, out to the second one's right side at 250.
    drag_with(&mut ed, [396.0, 350.0], [250.0, 350.0], NONE);
    let last = ed.scene.elements[2].clone();
    assert_eq!((last.x, last.width), (250.0, 250.0));
    // A new shape starts and ends on the lines of the others.
    ed.tool = Tool::Ellipse;
    ed.pointer_move([3.0, 200.0], NONE);
    assert!(!ed.snap_lines.is_empty());
    drag_with(&mut ed, [3.0, 200.0], [97.0, 250.0], NONE);
    let new = ed.scene.elements[3].clone();
    assert_eq!((new.x, new.width), (0.0, 100.0));
}

#[test]
fn text_is_found_wherever_it_is_wrapped() {
    let mut ed = Editor::new(
        Scene::parse(
            r#"{"type":"excalidraw","elements":[
            {"id":"b","type":"text","x":0,"y":100,"width":60,"height":50,"fontSize":20,"fontFamily":5,"lineHeight":1.25,"textAlign":"center","text":"alpha\nbeta","originalText":"alpha beta"},
            {"id":"a","type":"text","x":0,"y":0,"width":100,"height":25,"fontSize":20,"fontFamily":5,"lineHeight":1.25,"textAlign":"left","text":"No Beta B","originalText":"No Beta B"}
        ]}"#,
        )
        .unwrap(),
    );
    let ids = |m: &[Match]| m.iter().map(|m| m.id.clone()).collect::<Vec<_>>();
    // From the top down, whatever the case. Each letter is 10 wide here.
    let found = ed.find(" beta ");
    assert_eq!(ids(&found), ["a", "b"]);
    assert_eq!(found[0].boxes, [[30.0, 0.0, 70.0, 25.0]]);
    assert_eq!(found[1].boxes, [[10.0, 25.0, 50.0, 50.0]]);
    // Over the break: a box on each line.
    let found = ed.find("ha be");
    assert_eq!(found[0].boxes, [[35.0, 0.0, 55.0, 25.0], [10.0, 25.0, 30.0, 50.0]]);
    assert!(ed.find("  ").is_empty() && ed.find("gamma").is_empty());
    ed.select(vec!["a".into()]);
    ed.delete_selected();
    assert_eq!(ids(&ed.find("beta")), ["b"]);
}

/// Two rectangles and an elbow arrow from one to the other, selected.
fn elbow_between() -> (Editor, String, String) {
    let mut ed = empty();
    rect(&mut ed, 0.0, 0.0, 100.0, 100.0);
    let b = rect(&mut ed, 400.0, 200.0, 100.0, 100.0);
    ed.tool = Tool::Arrow;
    ed.style.elbow = true;
    drag(&mut ed, [104.0, 50.0], [396.0, 250.0], NONE);
    let arrow = ed.selection[0].clone();
    (ed, b, arrow)
}

fn handle(ed: &Editor, want: impl Fn(&PointHandle) -> bool) -> Point {
    match ed.point_handles().into_iter().find(want) {
        Some(PointHandle::Point(_, p) | PointHandle::Mid(_, p) | PointHandle::Fixed(_, p)) => p,
        None => panic!("no such handle: {:?}", ed.point_handles()),
    }
}

fn scene_points(ed: &Editor, id: &str) -> Vec<Point> {
    let e = get(ed, id);
    e.linear.as_ref().unwrap().points.iter().map(|p| [e.x + p[0], e.y + p[1]]).collect()
}

#[test]
fn an_elbow_segment_stays_where_it_is_put() {
    let (mut ed, b, arrow) = elbow_between();
    let before = scene_points(&ed, &arrow);
    assert_eq!(before.len(), 4, "{before:?}");
    // The upright one in the middle, 60 to the left.
    let mid = handle(&ed, |h| matches!(h, PointHandle::Mid(1, _)));
    drag(&mut ed, mid, [mid[0] - 60.0, mid[1] + 7.0], NONE);
    let x = mid[0] - 60.0;
    assert_eq!(scene_points(&ed, &arrow)[1..3], [[x, before[1][1]], [x, before[2][1]]]);
    assert_eq!(get(&ed, &arrow).raw()["fixedSegments"][0]["index"], 2);
    // The shape it ends at moves: the end follows, the segment stays.
    ed.select(vec![b.clone()]);
    drag(&mut ed, [450.0, 210.0], [470.0, 310.0], NONE);
    let moved = scene_points(&ed, &arrow);
    assert_eq!((moved[1][0], moved[2][0]), (x, x));
    assert_eq!(moved[3], [before[3][0] + 20.0, before[3][1] + 100.0]);
    // A double click lets it go; undo puts it back.
    ed.select(vec![arrow.clone()]);
    let fixed = handle(&ed, |h| matches!(h, PointHandle::Fixed(1, _)));
    ed.double_click(fixed);
    assert_eq!(get(&ed, &arrow).raw()["fixedSegments"], Value::Null);
    assert_ne!(scene_points(&ed, &arrow)[1][0], x);
    assert!(ed.editing.is_none());
    ed.undo();
    assert_eq!(scene_points(&ed, &arrow), moved);
    // A click on a handle fixes nothing.
    ed.undo();
    ed.undo();
    ed.select(vec![arrow.clone()]);
    let mid = handle(&ed, |h| matches!(h, PointHandle::Mid(1, _)));
    drag(&mut ed, mid, mid, NONE);
    assert_eq!(scene_points(&ed, &arrow), before);
    assert_eq!(get(&ed, &arrow).raw()["fixedSegments"], Value::Null);
}

#[test]
fn an_elbow_arrows_end_is_dragged_off_and_on() {
    let (mut ed, b, arrow) = elbow_between();
    let bound = |ed: &Editor| get(ed, &arrow).raw()["endBinding"]["elementId"].as_str().map(str::to_owned);
    assert_eq!(bound(&ed), Some(b.clone()));
    let end = handle(&ed, |h| matches!(h, PointHandle::Point(3, _)));
    drag(&mut ed, end, [300.0, 500.0], NONE);
    assert_eq!(bound(&ed), None);
    assert_eq!(scene_points(&ed, &arrow).last(), Some(&[300.0, 500.0]));
    let last = scene_points(&ed, &arrow).len() - 1;
    let end = handle(&ed, |h| matches!(h, PointHandle::Point(i, _) if *i == last));
    drag(&mut ed, end, [396.0, 250.0], NONE);
    assert_eq!(bound(&ed), Some(b.clone()));
    // Elbow again on an elbow arrow changes nothing.
    let before = scene_points(&ed, &arrow);
    ed.set_prop(Prop::ArrowType(ArrowType::Elbow));
    assert_eq!(scene_points(&ed, &arrow), before);
}

#[test]
fn a_click_with_the_grid_on_moves_nothing() {
    let mut ed = empty();
    let id = rect(&mut ed, 3.0, 7.0, 50.0, 50.0);
    ed.toggle_grid();
    drag(&mut ed, [3.0, 30.0], [3.0, 30.0], NONE);
    assert_eq!((get(&ed, &id).x, get(&ed, &id).y), (3.0, 7.0));
    drag(&mut ed, [3.0, 30.0], [13.0, 30.0], NONE);
    assert_eq!((get(&ed, &id).x, get(&ed, &id).y), (20.0, 0.0));
}

#[test]
fn a_frame_is_filled_emptied_and_put_round_a_selection() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 100.0, 60.0);
    let b = rect(&mut ed, 200.0, 40.0, 50.0, 60.0);
    let out = rect(&mut ed, 600.0, 0.0, 50.0, 50.0);
    ed.edit_at_element(&a);
    ed.set_text("label");
    ed.finish_text();
    let label = label_of(&ed, &a).id;
    ed.select(vec![a.clone(), b.clone()]);
    assert!(ed.can_wrap_in_frame() && ed.selected_frame().is_none());
    ed.wrap_in_frame();
    let f = ed.selected_frame().expect("the frame is selected");
    let fe = get(&ed, &f);
    assert_eq!([fe.x, fe.y, fe.width, fe.height], [-16.0, -16.0, 282.0, 132.0]);
    assert!(!ed.can_wrap_in_frame(), "not a frame in a frame");
    let mut held = ed.frame_children(&f);
    held.sort();
    let mut want = vec![a.clone(), b.clone(), label.clone()];
    want.sort();
    assert_eq!(held, want);
    assert_eq!(get(&ed, &out).frame_id, None);

    ed.select_in_frame();
    assert_eq!(ed.selection, vec![a.clone(), b.clone()], "the label goes with its shape");
    ed.select(vec![f.clone()]);
    ed.empty_frame();
    assert!(ed.frame_children(&f).is_empty());
    assert_eq!(ed.selection, vec![f.clone()]);
    ed.undo();
    assert_eq!(ed.frame_children(&f).len(), 3);
    ed.undo();
    assert!(ed.visible(&f).is_none(), "wrapping is one undo step");
    assert_eq!(get(&ed, &a).frame_id, None);
}

#[test]
fn wrapping_part_of_a_group_takes_it_out_of_the_group() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 100.0, 60.0);
    let b = rect(&mut ed, 200.0, 0.0, 100.0, 60.0);
    ed.select(vec![a.clone(), b.clone()]);
    ed.group();
    ed.double_click([0.0, 30.0]);
    ed.select(vec![a.clone()]);
    assert_eq!(ed.selection, vec![a.clone()]);
    ed.wrap_in_frame();
    assert!(get(&ed, &a).group_ids.is_empty());
    assert_eq!(get(&ed, &b).group_ids.len(), 1);
    assert_eq!(get(&ed, &a).frame_id, ed.selected_frame());
}

#[test]
fn clearing_the_canvas_is_one_undo_step() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 100.0, 60.0);
    rect(&mut ed, 200.0, 0.0, 100.0, 60.0);
    ed.select(vec![a.clone()]);
    ed.toggle_lock();
    ed.toggle_grid();
    ed.style.stroke_width = 4.0;
    ed.clear();
    assert!(ed.ids().is_empty() && ed.selection.is_empty());
    assert_eq!(ed.style.stroke_width, Style::default().stroke_width);
    assert!(ed.grid_size().is_some(), "the grid stays");
    ed.undo();
    assert_eq!(ed.ids().len(), 2);
}

#[test]
fn alt_arrow_goes_from_shape_to_shape() {
    const ALT: Modifiers = Modifiers { shift: false, alt: true, ctrl: false };
    let mut ed = empty();
    let start = rect(&mut ed, 0.0, 0.0, 100.0, 60.0);
    let add = |ed: &mut Editor, from: &str, key: Key| {
        ed.select(vec![from.to_owned()]);
        ed.key(key, CTRL);
        ed.ctrl_released();
        ed.selection[0].clone()
    };
    let r1 = add(&mut ed, &start, Key::Right);
    let r2 = add(&mut ed, &start, Key::Right);
    let above = add(&mut ed, &r1, Key::Up);
    ed.select(vec![start.clone()]);
    let go = |ed: &mut Editor, key: Key| {
        assert!(ed.key(key, ALT));
        assert_eq!(ed.selection.len(), 1);
        ed.selection[0].clone()
    };
    // Round the two on the right.
    assert_eq!(go(&mut ed, Key::Right), r1);
    assert_eq!(go(&mut ed, Key::Right), r2);
    assert_eq!(go(&mut ed, Key::Right), r1);
    // Alt let go: on from there, and with nothing on that side, to one
    // joined on another that it has not come from.
    ed.alt_released();
    assert_eq!(go(&mut ed, Key::Up), above);
    ed.alt_released();
    ed.select(vec![start.clone()]);
    assert_eq!(go(&mut ed, Key::Down), r1, "nothing below: the first joined at all");
    assert_eq!(go(&mut ed, Key::Down), above, "and on, not back");
    assert_eq!(go(&mut ed, Key::Down), r1, "which is below it");
    assert_eq!((get(&ed, &start).x, get(&ed, &above).y), (0.0, -160.0), "nothing is moved");
    // Several selected: a nudge, as before.
    ed.select(vec![start.clone(), r1.clone()]);
    ed.key(Key::Right, ALT);
    assert_eq!(get(&ed, &start).x, 1.0);
}

#[test]
fn alt_arrow_goes_between_groups_along_straight_arrows() {
    const ALT: Modifiers = Modifiers { shift: false, alt: true, ctrl: false };
    let mut ed = empty();
    // As library items are: a shape with others inside it, in one group.
    let mut item = |x: f64| {
        let ids = vec![rect(&mut ed, x, 0.0, 140.0, 80.0), rect(&mut ed, x + 10.0, 10.0, 120.0, 60.0)];
        ed.select(ids.clone());
        ed.group();
        ids
    };
    let (a, b, c) = (item(0.0), item(300.0), item(600.0));
    let mut arrow = |from: Point, to: Point| {
        ed.tool = Tool::Arrow;
        drag(&mut ed, from, to, NONE);
        let id = ed.selection[0].clone();
        assert!(!get(&ed, &id).linear.as_ref().unwrap().elbowed);
        assert!(binding(&ed, &id, "startBinding").is_some() && binding(&ed, &id, "endBinding").is_some());
    };
    arrow([143.0, 40.0], [297.0, 45.0]);
    arrow([443.0, 40.0], [597.0, 35.0]);
    ed.tool = Tool::Selection;
    ed.select(vec![a[0].clone()]);
    let mut go = |key: Key, want: &[String]| {
        assert!(ed.key(key, ALT));
        assert_eq!(ed.selection, want);
        ed.alt_released();
    };
    go(Key::Right, &b);
    go(Key::Right, &c);
    go(Key::Left, &b);
    go(Key::Left, &a);
    // In one go, Alt held.
    ed.key(Key::Right, ALT);
    ed.key(Key::Right, ALT);
    assert_eq!(ed.selection, c);
    ed.alt_released();
    // More than one group: a nudge, as before.
    ed.select(vec![a[0].clone(), b[0].clone()]);
    ed.key(Key::Right, ALT);
    assert_eq!(get(&ed, &a[0]).x, 1.0);
}

#[test]
fn a_previewed_colour_leaves_nothing_behind() {
    let mut ed = empty();
    let id = rect(&mut ed, 0.0, 0.0, 100.0, 60.0);
    ed.undo();
    ed.redo();
    ed.select(vec![id.clone()]);
    ed.mark_saved();
    let (was, style) = (get(&ed, &id).raw().clone(), ed.style.stroke_color.clone());
    ed.preview_prop(Prop::StrokeColor("#e03131".into()));
    ed.preview_prop(Prop::BackgroundColor("#ffffff".into()));
    assert_eq!(get(&ed, &id).background_color, "#ffffff");
    assert_ne!(get(&ed, &id).stroke_color, "#e03131", "one at a time");
    ed.take_changes();
    ed.drop_preview();
    assert!(ed.take_changes().ids.contains(&id), "drawn again");
    assert_eq!(*get(&ed, &id).raw(), was);
    assert_eq!(ed.style.stroke_color, style);
    assert!(!ed.is_dirty());
    ed.set_prop(Prop::StrokeColor("#e03131".into()));
    ed.undo();
    assert_eq!(get(&ed, &id).stroke_color, style, "one undo step for the one kept");
}

#[test]
fn library_items_go_down_in_a_square_grid() {
    let mut ed = empty();
    // The same id in both: each keeps its own.
    let item = |w: f64, h: f64| {
        let mut e = new_element("rectangle", 500.0, 40.0, &Style::default());
        e.insert("id".into(), json!("same"));
        e.insert("width".into(), json!(w));
        e.insert("height".into(), json!(h));
        vec![Value::Object(e)]
    };
    assert!(ed.insert_grid(&[item(100.0, 40.0), item(60.0, 80.0), item(20.0, 20.0)], [0.0, 0.0]));
    assert_eq!(ed.selection.len(), 3);
    let at: Vec<Point> = ed.selection.iter().map(|id| [get(&ed, id).x, get(&ed, id).y]).collect();
    // Two to a row, 50 apart; each in the middle of its column and row.
    let rel = |i: usize| [at[i][0] - at[0][0], at[i][1] - at[0][1]];
    assert_eq!((rel(1), rel(2)), ([150.0, -20.0], [40.0, 110.0]));
    let b = ed.selection_bounds().unwrap();
    assert_eq!([b[0] + b[2], b[1] + b[3]], [0.0, 0.0], "centred");
    ed.undo();
    assert!(ed.ids().is_empty(), "one undo step");
}

fn stat(ed: &Editor, stat: Stat) -> Option<f64> {
    ed.stats().unwrap().rows.iter().find(|r| r.stat == stat).unwrap().value
}

#[test]
fn stats_of_one_shape_are_read_and_typed() {
    let mut ed = empty();
    assert_eq!(ed.stats(), None);
    let id = rect(&mut ed, 10.0, 20.0, 100.0, 50.0);
    assert_eq!(ed.stats().unwrap().kind, Some("Rectangle"));
    assert_eq!([Stat::X, Stat::Y, Stat::Width, Stat::Height, Stat::Angle].map(|s| stat(&ed, s)), [10.0, 20.0, 100.0, 50.0, 0.0].map(Some));
    assert!(ed.stats().unwrap().rows.iter().all(|r| r.stat != Stat::FontSize), "no text, no text size");
    ed.set_stat(Stat::Width, 240.5);
    ed.set_stat(Stat::X, -33.3);
    let e = get(&ed, &id);
    assert_eq!((e.x, e.y, e.width, e.height), (-33.3, 20.0, 240.5, 50.0));
    ed.undo();
    ed.undo();
    assert_eq!((get(&ed, &id).x, get(&ed, &id).width), (10.0, 100.0), "a step each");
    // Turned, X and Y are its own corner's, and stay what was typed.
    ed.set_stat(Stat::Angle, -90.0);
    assert_eq!(stat(&ed, Stat::Angle), Some(270.0));
    let c = geometry::rotation_center(get(&ed, &id));
    assert!((c[0] - 60.0).abs() < 1e-9 && (c[1] - 45.0).abs() < 1e-9, "about its middle");
    ed.set_stat(Stat::X, 5.0);
    ed.set_stat(Stat::Y, 7.0);
    assert_eq!((stat(&ed, Stat::X), stat(&ed, Stat::Y)), (Some(5.0), Some(7.0)));
    ed.set_stat(Stat::Height, 80.0);
    assert_eq!((stat(&ed, Stat::X), stat(&ed, Stat::Y), stat(&ed, Stat::Height)), (Some(5.0), Some(7.0), Some(80.0)));
    ed.set_stat(Stat::Height, -4.0);
    assert_eq!(stat(&ed, Stat::Height), Some(1.0));
    // The number it has already is no step.
    let mut ed = empty();
    rect(&mut ed, 0.0, 0.0, 10.0, 10.0);
    ed.undo();
    ed.redo();
    ed.select_all();
    ed.set_stat(Stat::Width, 10.0);
    ed.undo();
    assert_eq!(ed.scene.visible().count(), 0);
}

#[test]
fn stats_of_several_are_mixed_until_typed() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 100.0, 50.0);
    let b = rect(&mut ed, 200.0, 0.0, 60.0, 50.0);
    ed.select(vec![a.clone(), b.clone()]);
    let s = ed.stats().unwrap();
    assert_eq!((s.kind, s.shapes), (None, 2));
    assert_eq!((stat(&ed, Stat::X), stat(&ed, Stat::Y), stat(&ed, Stat::Width), stat(&ed, Stat::Height)), (None, Some(0.0), None, Some(50.0)));
    ed.set_stat(Stat::Width, 80.0);
    assert_eq!((get(&ed, &a).width, get(&ed, &b).width), (80.0, 80.0));
    ed.undo();
    assert_eq!((get(&ed, &a).width, get(&ed, &b).width), (100.0, 60.0));
    // Grouped they are one thing, scaled from its top left.
    ed.group();
    assert_eq!(ed.stats().unwrap().kind, Some("Group"));
    assert_eq!((stat(&ed, Stat::Width), stat(&ed, Stat::Height)), (Some(260.0), Some(50.0)));
    assert!(ed.stats().unwrap().rows.iter().all(|r| r.stat != Stat::Angle));
    ed.set_stat(Stat::Width, 520.0);
    assert_eq!((stat(&ed, Stat::X), stat(&ed, Stat::Width), stat(&ed, Stat::Height)), (Some(0.0), Some(520.0), Some(100.0)));
    assert_eq!((get(&ed, &b).x, get(&ed, &b).width), (400.0, 120.0));
    ed.set_stat(Stat::X, 1000.0);
    assert_eq!((get(&ed, &a).x, get(&ed, &b).x), (1000.0, 1400.0));
}

#[test]
fn stats_are_dragged_in_one_step() {
    let mut ed = empty();
    let id = rect(&mut ed, 3.4, 0.0, 100.0, 50.0);
    ed.stat_start(Stat::X);
    ed.stat_drag(5.0, false);
    assert_eq!(get(&ed, &id).x, 8.0, "whole numbers");
    ed.stat_drag(12.0, true);
    assert_eq!(get(&ed, &id).x, 20.0, "tens with Shift");
    // The pointer passes over the drawing: nothing to do with it.
    ed.pointer_move([500.0, 500.0], NONE);
    ed.stat_drag(31.0, false);
    ed.stat_end();
    assert_eq!(get(&ed, &id).x, 34.0);
    ed.undo();
    assert_eq!(get(&ed, &id).x, 3.4);
    ed.select(vec![id.clone()]);
    ed.stat_start(Stat::Width);
    ed.stat_drag(-300.0, false);
    assert_eq!(get(&ed, &id).width, 1.0);
    ed.cancel_gesture();
    assert_eq!(get(&ed, &id).width, 100.0);
    assert!(!ed.is_busy());
}

#[test]
fn stats_take_labels_arrows_and_frames_along() {
    let mut ed = empty();
    let a = rect(&mut ed, 0.0, 0.0, 200.0, 100.0);
    ed.edit_at_element(&a);
    ed.set_text("label");
    ed.finish_text();
    let label = ed.bound_text_of(&a).unwrap();
    let b = rect(&mut ed, 400.0, 0.0, 100.0, 100.0);
    ed.tool = Tool::Arrow;
    drag(&mut ed, [205.0, 50.0], [395.0, 50.0], NONE);
    let arrow = ed.selection[0].clone();
    let end = |ed: &Editor| {
        let e = get(ed, &arrow);
        geometry::to_scene(e, *e.linear.as_ref().unwrap().points.last().unwrap())
    };
    let before = end(&ed);
    ed.select(vec![b.clone()]);
    ed.set_stat(Stat::X, 500.0);
    assert!((end(&ed)[0] - before[0] - 100.0).abs() < 1.0, "the arrow follows");
    // The label keeps to the middle, and its size is the shape's to set.
    ed.select(vec![a.clone()]);
    let middle = |ed: &Editor| get(ed, &label).x + get(ed, &label).width / 2.0;
    let was = middle(&ed);
    ed.set_stat(Stat::Width, 300.0);
    assert!((middle(&ed) - was - 50.0).abs() < 1e-6);
    assert_eq!(stat(&ed, Stat::FontSize), Some(20.0));
    ed.set_stat(Stat::FontSize, 32.4);
    assert_eq!(get(&ed, &label).text.as_ref().unwrap().font_size, 32.0);
    // A group's labels are scaled with it.
    ed.select(vec![a.clone(), b.clone()]);
    ed.group();
    let width = stat(&ed, Stat::Width).unwrap();
    ed.set_stat(Stat::Width, width / 2.0);
    assert_eq!(get(&ed, &label).text.as_ref().unwrap().font_size, 16.0);
    ed.undo();
    ed.ungroup();
    // A frame moves with what is in it.
    ed.tool = Tool::Frame;
    drag(&mut ed, [-50.0, -50.0], [320.0, 220.0], NONE);
    let frame = ed.selection[0].clone();
    assert_eq!(get(&ed, &a).frame_id.as_ref(), Some(&frame));
    let (x, lx) = (get(&ed, &a).x, get(&ed, &label).x);
    ed.set_stat(Stat::X, 50.0);
    assert_eq!((get(&ed, &a).x, get(&ed, &label).x), (x + 100.0, lx + 100.0));
    assert!(ed.stats().unwrap().rows.iter().all(|r| r.stat != Stat::Angle), "frames do not turn");
    ed.select(vec![frame, a]);
    assert_eq!(ed.stats(), None);
}

#[test]
fn a_texts_size_is_its_fonts() {
    let mut ed = empty();
    ed.start_text([0.0, 0.0]);
    ed.set_text("some words");
    ed.finish_text();
    ed.select_all();
    let id = ed.selection[0].clone();
    let width = stat(&ed, Stat::Width).unwrap();
    let rows = ed.stats().unwrap().rows;
    assert!(rows.iter().all(|r| r.editable != matches!(r.stat, Stat::Width | Stat::Height)));
    ed.set_stat(Stat::Width, 500.0);
    assert_eq!(stat(&ed, Stat::Width), Some(width));
    // Dragged there and back it is where it was.
    let (x, y) = (get(&ed, &id).x, get(&ed, &id).y);
    ed.stat_start(Stat::FontSize);
    ed.stat_drag(20.0, false);
    assert!(stat(&ed, Stat::Width).unwrap() > width * 1.9);
    ed.stat_drag(0.0, false);
    ed.stat_end();
    assert_eq!((get(&ed, &id).x, get(&ed, &id).y, stat(&ed, Stat::Width)), (x, y, Some(width)));
}
