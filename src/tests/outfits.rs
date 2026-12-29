use super::*;
use crate::model::Object;
use crate::outfits::Panel;

fn add_all(rt: &mut Runtime<State>) {
    create(rt);
    click(rt, "shelf-a");
    press(rt, Key::Command('a'));
    press(rt, Key::Enter);
    press(rt, Key::Escape);
    click(rt, "outfits-tab");
}

#[test]
fn shuffle_uses_the_current_wardrobe_and_allows_previous_outfits() {
    let (dir, mut rt) = window();
    // Two jackets, two tops and one bottom give exactly six choices,
    // so every shuffle must be free to repeat the previous six.
    let mut expected = vec![
        vec!["a", "c", "e"],
        vec!["a", "d", "e"],
        vec!["b", "c", "e"],
        vec!["b", "d", "e"],
        vec!["c", "e"],
        vec!["d", "e"],
    ];
    expected.sort();
    let db = read(&dir);
    for _ in 0..8 {
        click(&mut rt, "shuffle");
        let mut batch = rt.state.outfits.ideas.clone();
        batch.sort();
        assert_eq!(batch, expected);
        for i in 0..6 {
            assert!(rt.find(&format!("outfit-{i}")).is_some());
        }
    }
    assert_eq!(db, read(&dir));
    let last = rt.state.outfits.ideas.clone();
    click(&mut rt, "library-tab");
    click(&mut rt, "outfits-tab");
    assert_eq!(rt.state.outfits.ideas, last);

    create(&mut rt);
    assert_eq!(rt.state.panel, Panel::Library);
    click(&mut rt, "outfits-tab");
    assert!(rt.state.outfits.ideas.is_empty());
    assert!(rt.find("shuffle").is_none());
    click(&mut rt, "library-tab");
    click(&mut rt, "shelf-c");
    modified_click(&mut rt, "shelf-e", Mods::CTRL);
    press(&mut rt, Key::Enter);
    click(&mut rt, "outfits-tab");
    assert_eq!(rt.state.outfits.ideas, [vec!["c", "e"]]);
    assert!(rt.find("outfit-1").is_none());
    context(&mut rt, "piece-c");
    click(&mut rt, "remove");
    assert!(rt.state.outfits.ideas.is_empty());
    press(&mut rt, Key::Command('z'));
    assert_eq!(rt.state.outfits.ideas, [vec!["c", "e"]]);
    click(&mut rt, "tab-0");
    assert_eq!(rt.state.outfits.ideas.len(), 6);
}

#[test]
fn make_outfit_preserves_positions_and_moves_as_one_until_ungrouped() {
    let (dir, mut rt) = window();
    let a = point(&rt, "piece-a");
    let b = point(&rt, "piece-b");
    let c = point(&rt, "piece-c");
    let ideas = rt.state.outfits.ideas.clone();
    drag(
        &mut rt,
        (a.0 - 120.0, a.1 - 120.0),
        (b.0 + 15.0, b.1 + 15.0),
    );
    assert_eq!(rt.state.selection.len(), 2);
    context(&mut rt, "piece-b");
    click(&mut rt, "make-outfit");
    assert_eq!(rt.state.selection.len(), 1);
    assert!(rt.state.can_ungroup());
    assert_eq!(a, point(&rt, "piece-a"));
    assert_eq!(b, point(&rt, "piece-b"));
    let grouped = read(&dir);
    assert_eq!(
        grouped
            .current()
            .items
            .iter()
            .filter(|p| p.outfit.is_some())
            .count(),
        2
    );
    assert_eq!(grouped.current().garment_count(), 5);
    assert_eq!(rt.state.db, grouped);
    press(&mut rt, Key::Escape);
    drag(&mut rt, a, (a.0 + 42.0, a.1 + 55.0));
    let after = point(&rt, "piece-b");
    assert!((after.0 - b.0 - 42.0).abs() < 0.5 && (after.1 - b.1 - 55.0).abs() < 0.5);
    assert_eq!(point(&rt, "piece-c"), c);
    assert_eq!(ideas, rt.state.outfits.ideas);
    let moved = read(&dir);
    context(&mut rt, "piece-b");
    assert!(rt.find("remove").is_none());
    click(&mut rt, "ungroup");
    assert!(
        read(&dir)
            .current()
            .items
            .iter()
            .all(|p| p.outfit.is_none())
    );
    assert_eq!(rt.state.selection.len(), 2);
    press(&mut rt, Key::Escape);
    drag(&mut rt, after, (after.0 + 18.0, after.1 + 15.0));
    assert!((point(&rt, "piece-a").0 - a.0 - 42.0).abs() < 0.5);
    press(&mut rt, Key::Command('z'));
    press(&mut rt, Key::Command('z'));
    assert_eq!(read(&dir), moved);
    press(&mut rt, Key::Command('z'));
    assert_eq!(read(&dir), grouped);
}

#[test]
fn outfits_survive_reopening_and_bulk_delete_keeps_grouped_originals_in_all() {
    let (dir, mut rt) = window();
    click(&mut rt, "piece-a");
    modified_click(&mut rt, "piece-b", Mods::CMD);
    let (ax, ay) = point(&rt, "piece-a");
    let (bx, _) = point(&rt, "piece-b");
    // Secondary click in the gap acts on the selection, with no garment to edit.
    rt.secondary_down((ax + bx) / 2.0, ay);
    rt.secondary_up((ax + bx) / 2.0, ay);
    rt.frame(0.02);
    assert!(rt.find("edit").is_none());
    click(&mut rt, "make-outfit");
    let originals = read(&dir).current().items.clone();
    let start = point(&rt, "outfit-0");
    drag(&mut rt, start, (620.0, 690.0));
    let saved = rt.state.db.clone();
    drop(rt);

    let (store, db) = Store::open(dir.path().join("closet.json")).unwrap();
    assert_eq!(db, saved);
    let mut rt = app(State::new(store, db)).headless_runtime(SIZE, Env::new(false, 2.0));
    rt.frame(0.0);
    click(&mut rt, "piece-b");
    assert!(rt.state.can_ungroup());
    press(&mut rt, Key::Right);
    assert!(point(&rt, "piece-a").0 > ax);
    assert!(point(&rt, "piece-b").0 > bx);
    press(&mut rt, Key::Command('z'));
    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Delete);
    assert_eq!(read(&dir).current().items, originals);
}

#[test]
fn suggested_outfits_can_share_pieces_and_be_moved_edited_and_removed_independently() {
    let (dir, mut rt) = window();
    add_all(&mut rt);
    let orig = rt.state.db.current().items.clone();
    let ideas = rt.state.outfits.ideas.clone();
    let row = ideas.iter().position(|look| look.len() == 3).unwrap();
    let source = point(&rt, &format!("outfit-{row}"));
    drag(&mut rt, source, (602.0, 676.0));
    let first = read(&dir);
    assert_eq!(first.current().items.len(), 8);
    assert_eq!(first.current().garment_count(), 5);
    assert_eq!(&first.current().items[..5], &orig);
    assert_eq!(rt.state.outfits.ideas, ideas);
    assert!(rt.state.db.available().is_empty());
    let mut group = first.current().items[5..].iter();
    assert!(group.all(|p| p.outfit == Some(1) && p.copy.is_some()));
    assert_eq!(rt.state.selection.first(), Some(&Object::Outfit(1)));
    drag(&mut rt, source, (607.0, 140.0));
    assert_eq!(read(&dir).current().items.len(), 11);
    let second = point(&rt, "copy-6");
    let a = point(&rt, "copy-2");
    let b = point(&rt, "copy-3");
    drag(&mut rt, a, (a.0 + 35.0, a.1 - 15.0));
    assert!((point(&rt, "copy-3").0 - b.0 - 35.0).abs() < 0.5);
    assert_eq!(second, point(&rt, "copy-6"));
    assert_eq!(&read(&dir).current().items[..5], &orig);
    let original_key = ideas[row][0].clone();
    context(&mut rt, "copy-2");
    click(&mut rt, "edit");
    click(&mut rt, "name");
    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Text("renamed".into()));
    click(&mut rt, "confirm");
    let db = read(&dir);
    assert!(!db.current().contains(&original_key));
    assert_eq!(
        db.current()
            .items
            .iter()
            .filter(|p| p.key == "renamed")
            .count(),
        3
    );
    assert!(db.collections[0].contains("renamed"));
    context(&mut rt, "copy-3");
    click(&mut rt, "remove");
    assert_eq!(read(&dir).current().items.len(), 8);
    assert!(rt.find("copy-2").is_none());
    assert!(rt.find("piece-renamed").is_some());
    assert_eq!(second, point(&rt, "copy-6"));
    press(&mut rt, Key::Command('z'));
    assert_eq!(read(&dir), db);
}

#[test]
fn outside_and_cancelled_outfit_drags_are_no_ops_and_all_protects_originals() {
    let (dir, mut rt) = window();
    let original = read(&dir);
    let start = point(&rt, "outfit-0");
    drag(&mut rt, start, (100.0, 360.0));
    assert_eq!(rt.state.db, original);
    rt.pointer_down(start.0, start.1);
    rt.pointer_move(600.0, 600.0);
    rt.frame(0.02);
    assert!(rt.find("outfit-preview").is_some());
    rt.cancel_pointer();
    rt.frame(0.02);
    assert!(rt.find("outfit-preview").is_none());
    assert_eq!(read(&dir), original);
    drag(&mut rt, start, (600.0, 600.0));
    let after = read(&dir);
    assert!(after.current().items.len() > 5);
    context(&mut rt, "copy-2");
    click(&mut rt, "ungroup");
    press(&mut rt, Key::Escape);
    let second = point(&rt, "copy-3");
    let first = point(&rt, "copy-2");
    drag(&mut rt, first, (first.0 + 30.0, first.1));
    assert_eq!(second, point(&rt, "copy-3"));
    press(&mut rt, Key::Command('a'));
    press(&mut rt, Key::Delete);
    assert_eq!(read(&dir).current().items, original.current().items);
}
