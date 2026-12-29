use std::fs;

use rune::{
    Env, Key, KeyEvent, MagnifyEvent, Mods, PhysicalInput, PointerButton, Runtime, WheelEvent,
};
use tempfile::TempDir;

use super::*;
use crate::board::{Camera, Point};
use crate::model::Closet;

const SIZE: (f32, f32) = (1260.0, 820.0);

fn fixture() -> (TempDir, State) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("closet.json");
    let images = dir.path().join("processed");
    fs::create_dir(&images).unwrap();
    // Synthetic lossless WebP, a purple square with a transparent 14px border.
    const SAMPLE: &[u8] = &[
        82, 73, 70, 70, 50, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 76, 38, 0, 0, 0, 47, 127, 192, 31,
        16, 15, 48, 90, 3, 56, 190, 243, 31, 240, 6, 37, 1, 208, 48, 156, 254, 157, 104, 134, 155,
        69, 205, 68, 244, 127, 2, 176, 111, 122, 246, 199, 48, 47,
    ];
    fs::write(images.join("test.webp"), SAMPLE).unwrap();
    fs::write(
        &path,
        r#"{
        "items": [
            {"key":"a", "category":"outerwear", "image":"test.webp", "source":"GU"},
            {"key":"b", "category":"outerwear", "image":"test.webp"},
            {"key":"c", "category":"top", "image":"test.webp"},
            {"key":"d", "category":"top", "image":"test.webp"},
            {"key":"e", "category":"bottom", "image":"test.webp"}
        ],
        "collections": [{"name":"All","items":[
            {"key":"a", "x":-200,"y":-100}, {"key":"b", "x":0,"y":-100},
            {"key":"c", "x":200,"y":-100}, {"key":"d", "x":-200,"y":100},
            {"key":"e", "x":0,"y":100}
        ]}]
    }"#,
    )
    .unwrap();
    let (store, db) = Store::open(path).unwrap();
    (dir, State::new(store, db))
}

fn window() -> (TempDir, Runtime<State>) {
    let (dir, state) = fixture();
    let mut rt = app(state).headless_runtime(SIZE, Env::new(false, 2.0));
    for picture in rt.state.photos.values() {
        picture.wait().unwrap();
    }
    rt.frame(0.0);
    (dir, rt)
}

fn read(dir: &TempDir) -> Closet {
    Store::open(dir.path().join("closet.json")).unwrap().1
}

fn point(rt: &Runtime<State>, key: &str) -> (f32, f32) {
    rt.find(key)
        .unwrap_or_else(|| panic!("Missing control {key}"))
}

fn click(rt: &mut Runtime<State>, key: &str) {
    let (x, y) = point(rt, key);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}

fn modified_click(rt: &mut Runtime<State>, name: &str, mods: Mods) {
    rt.physical_input(PhysicalInput::Modifiers(mods));
    click(rt, name);
    rt.physical_input(PhysicalInput::Modifiers(Mods::NONE));
    rt.frame(0.02);
}

fn context(rt: &mut Runtime<State>, name: &str) {
    let (x, y) = point(rt, name);
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.02);
}

fn drag(rt: &mut Runtime<State>, start: (f32, f32), end: (f32, f32)) {
    rt.pointer_down(start.0, start.1);
    rt.frame(0.02);
    rt.pointer_move(end.0, end.1);
    rt.frame(0.02);
    rt.pointer_up(end.0, end.1);
    rt.frame(0.02);
}

fn press(rt: &mut Runtime<State>, key: Key) {
    let mods = if matches!(key, Key::Command(_)) {
        Mods::CMD
    } else {
        Mods::NONE
    };
    rt.key(KeyEvent { key, mods });
    rt.frame(0.02);
}

fn create(rt: &mut Runtime<State>) {
    click(rt, "new");
    press(rt, Key::Text("Winter".to_string()));
    press(rt, Key::Enter);
    assert_eq!(rt.state.db.current().name, "Winter");
    assert!(rt.state.db.current().items.is_empty());
}

#[test]
fn range_and_control_click_drop_a_group_once_and_remove_without_touching_all() {
    let (dir, mut rt) = window();
    let all = rt.state.db.current().clone();
    create(&mut rt);
    click(&mut rt, "shelf-b");
    modified_click(&mut rt, "shelf-d", Mods::SHIFT);
    assert_eq!(rt.state.selection.len(), 3);
    modified_click(&mut rt, "shelf-c", Mods::CTRL);
    assert_eq!(rt.state.selection.len(), 2);
    modified_click(&mut rt, "shelf-a", Mods::CMD);
    let from = point(&rt, "shelf-d");
    drag(&mut rt, from, (610.0, 420.0));
    assert_eq!(rt.state.db.current().items.len(), 3);
    assert_eq!(
        rt.state
            .db
            .available()
            .iter()
            .map(|i| i.key.as_str())
            .collect::<Vec<_>>(),
        ["c", "e"]
    );
    assert!(rt.find("shelf-d").is_none());
    assert_eq!(read(&dir), rt.state.db);
    context(&mut rt, "piece-b");
    click(&mut rt, "remove");
    assert_eq!(rt.state.db.available().len(), 5);
    assert_eq!(read(&dir).collections[0], all);
    press(&mut rt, Key::Command('z'));
    assert_eq!(read(&dir).current().items.len(), 3);
    click(&mut rt, "tab-0");
    assert!(rt.find("shelf").is_none());
    context(&mut rt, "piece-a");
    assert!(rt.find("remove").is_none());
    press(&mut rt, Key::Escape);
    press(&mut rt, Key::Delete);
    assert_eq!(read(&dir).current(), &all);
}

#[test]
fn marquee_drag_preserves_distances_and_cancel_restores_the_board() {
    let (dir, mut rt) = window();
    let (ax, ay) = point(&rt, "piece-a");
    let (bx, by) = point(&rt, "piece-b");
    drag(&mut rt, (ax - 120.0, ay - 120.0), (bx + 20.0, by + 20.0));
    assert_eq!(rt.state.selection.len(), 2);
    drag(&mut rt, (ax, ay), (ax + 56.0, ay + 44.0));
    let (x, y) = point(&rt, "piece-b");
    assert!((x - bx - 56.0).abs() < 0.2 && (y - by - 44.0).abs() < 0.2);
    let saved = read(&dir);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 60.0, y + 30.0);
    rt.frame(0.02);
    rt.cancel_pointer();
    rt.frame(0.02);
    assert!(rt.state.gesture.is_none());
    assert_eq!(rt.state.db, saved);
    assert_eq!(point(&rt, "piece-b"), (x, y));
}

#[test]
fn context_editor_saves_all_fields_and_preserves_references_and_filenames() {
    let (dir, mut rt) = window();
    create(&mut rt);
    click(&mut rt, "shelf-a");
    press(&mut rt, Key::Enter);
    context(&mut rt, "piece-a");
    click(&mut rt, "edit");
    press(&mut rt, Key::Text("Store".into()));
    click(&mut rt, "name");
    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Text("b".into()));
    assert!(rt.state.duplicate());
    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Text("plum".into()));
    click(&mut rt, "Top");
    click(&mut rt, "note");
    press(&mut rt, Key::Text("Size L".into()));
    press(&mut rt, Key::Enter);
    press(&mut rt, Key::Text("Warm".into()));
    click(&mut rt, "confirm");
    let db = read(&dir);
    let item = db.item("plum");
    assert_eq!(item.image, "test.webp");
    assert_eq!(item.category, model::Category::Top);
    assert_eq!(item.source, "Store");
    assert_eq!(item.note, "Size L\nWarm");
    assert!(
        db.collections
            .iter()
            .all(|c| c.contains("plum") && !c.contains("a"))
    );
    assert!(rt.find("shelf-plum").is_none());
    assert_eq!(rt.state.db, db);
}

#[test]
fn views_follow_the_pointer_and_persist_after_scroll_stops() {
    let (dir, mut rt) = window();
    let size = rt.state.layout(SIZE).size;
    let (x, y) = point(&rt, "piece-a");
    let before = rt.state.camera(size);
    rt.magnify_event(MagnifyEvent::new(0.5).at(x, y));
    rt.frame(0.02);
    let (zx, zy) = point(&rt, "piece-a");
    assert!((x - zx).abs() < 0.5 && (y - zy).abs() < 0.5);
    assert!((rt.state.camera(size).zoom - before.zoom * 1.5).abs() < 0.001);
    rt.wheel_event(WheelEvent::new(55.0, 23.0).precise(true).at(x, y));
    rt.frame(0.02);
    let (px, py) = point(&rt, "piece-a");
    assert!((px - zx - 55.0).abs() < 0.5 && (py - zy - 23.0).abs() < 0.5);
    for _ in 0..18 {
        rt.frame(0.02);
    }
    assert_eq!(read(&dir).current().view, rt.state.db.current().view);
    let previous = rt.state.db.current().items.clone();
    rt.button_down(px, py, PointerButton::Middle);
    rt.pointer_move(px + 32.0, py);
    rt.button_up(px + 32.0, py, PointerButton::Middle);
    rt.frame(0.02);
    assert_eq!(previous, rt.state.db.current().items);
    assert!((point(&rt, "piece-a").0 - px - 32.0).abs() < 0.5);
    click(&mut rt, "fit");
    assert_eq!(rt.state.camera(size), before);
}

mod render;

#[test]
fn catalog_fits_in_the_gpu_cache_even_as_it_grows() {
    assert_eq!(state::photo_side(22), 1024.0);
    for count in 1..=5000 {
        let side = state::photo_side(count) as u64;
        assert!(count as u64 * side * side * 16 / 3 <= state::PHOTO_BUDGET);
    }
}

#[test]
fn transparent_margins_pass_through_and_zoom_keeps_its_anchor() {
    let (_dir, rt) = window();
    let size = rt.state.layout(SIZE).size;
    let mut cam = Camera::fit(&rt.state.db, size);
    let center = rt.state.db.current().items[0].at;
    let anchor = cam.screen(center, size);
    assert_eq!(
        rt.state.hit(anchor, size).map(|p| p.key.as_str()),
        Some("a")
    );
    let margin = cam.screen(center + Point::new(-78.0, -78.0), size);
    assert_eq!(rt.state.hit(margin, size), None);
    for factor in [0.1, 0.7, 2.0, 6.0] {
        cam.zoom_to(factor, anchor, size);
        let delta = cam.world(anchor, size) - center;
        assert!(delta.x.abs() < 0.001 && delta.y.abs() < 0.001);
    }
}

#[test]
fn all_is_permanent_and_collection_changes_are_reversible() {
    let (dir, mut rt) = window();
    let all = rt.state.db.current().clone();
    context(&mut rt, "tab-0");
    assert!(rt.find("menu").is_none());
    create(&mut rt);
    click(&mut rt, "new");
    press(&mut rt, Key::Text(" winter ".into()));
    press(&mut rt, Key::Enter);
    assert!(rt.state.duplicate());
    assert_eq!(rt.state.db.collections.len(), 2);
    press(&mut rt, Key::Escape);
    context(&mut rt, "tab-1");
    click(&mut rt, "rename");
    press(&mut rt, Key::Text("Rain".into()));
    press(&mut rt, Key::Enter);
    assert_eq!(read(&dir).current().name, "Rain");
    context(&mut rt, "tab-1");
    click(&mut rt, "delete");
    click(&mut rt, "cancel");
    assert_eq!(rt.state.db.collections.len(), 2);
    context(&mut rt, "tab-1");
    click(&mut rt, "delete");
    click(&mut rt, "confirm");
    assert_eq!(read(&dir).collections, std::slice::from_ref(&all));
    press(&mut rt, Key::Command('z'));
    assert_eq!(read(&dir).current().name, "Rain");
    rt.key(KeyEvent {
        key: Key::Command('z'),
        mods: Mods {
            cmd: true,
            shift: true,
            ..Mods::NONE
        },
    });
    rt.frame(0.02);
    assert_eq!(read(&dir).collections, [all]);
}

#[test]
fn cancelled_and_outside_drops_dont_add_items() {
    let (dir, mut rt) = window();
    create(&mut rt);
    let (x, y) = point(&rt, "shelf-a");
    drag(&mut rt, (x, y), (85.0, 450.0));
    assert!(rt.state.db.current().items.is_empty());
    rt.pointer_down(x, y);
    rt.pointer_move(610.0, 400.0);
    rt.frame(0.02);
    assert!(rt.find("drop-a").is_some());
    rt.cancel_pointer();
    rt.frame(0.02);
    assert!(rt.state.gesture.is_none());
    assert!(read(&dir).current().items.is_empty());
    context(&mut rt, "shelf-a");
    click(&mut rt, "add");
    assert!(read(&dir).current().contains("a"));
    assert!(rt.find("shelf-a").is_none());
    click(&mut rt, "tab-0");
    click(&mut rt, "tab-1");
    assert_eq!(rt.state.db, read(&dir));
    assert!(rt.find("piece-a").is_some());
}

#[test]
fn a_new_item_joins_all_and_an_external_edit_is_preserved() {
    let (dir, mut state) = fixture();
    let path = dir.path().join("closet.json");
    let mut extension = state.db.items[0].clone();
    extension.key = "cream-jacket".into();
    state.db.items.push(extension);
    state.save();
    let db = read(&dir);
    assert!(db.current().contains("cream-jacket"));
    assert_eq!(
        &db.current().items[..5],
        state.db.current().items.as_slice()
    );
    let mut other = db;
    other.items[0].note = "From another editor".into();
    let external = serde_json::to_vec(&other).unwrap();
    fs::write(&path, &external).unwrap();
    state.db.items[0].note = "In the app".into();
    state.save();
    assert!(state.save_error);
    assert_eq!(fs::read(path).unwrap(), external);
}

#[test]
fn a_large_first_drop_fits_the_collection_on_a_small_canvas() {
    let (dir, state) = fixture();
    let window = (740.0, 480.0);
    let mut rt = app(state).headless_runtime(window, Env::new(false, 2.0));
    for photo in rt.state.photos.values() {
        photo.wait().unwrap();
    }
    rt.frame(0.0);
    create(&mut rt);
    click(&mut rt, "shelf-a");
    press(&mut rt, Key::Command('a'));
    let start = point(&rt, "shelf-a");
    drag(&mut rt, start, (480.0, 120.0));
    let db = read(&dir);
    assert_eq!(db.current().items.len(), 5);
    let layout = rt.state.layout(window);
    let cam = rt.state.camera(layout.size);
    for placement in &db.current().items {
        let center = cam.screen(placement.at, layout.size);
        let half = board::extent(db.item(&placement.key).category) * cam.zoom;
        assert!(layout.inside(center - half) && layout.inside(center + half));
    }
}

mod outfits;
