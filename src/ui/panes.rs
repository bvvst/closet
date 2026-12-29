use super::*;
use crate::model::Category;
use crate::outfits::Panel;
use crate::state::{Dialog, Menu, Target};
use rune::{ScrollSpec, col};

const PLUS: &str = "M2.5 8H13.5M8 2.5V13.5";
const MINUS: &str = "M2.5 8H13.5";
const SHUFFLE: &str = "M2 4H3.5C7 4 8.5 12 12 12H14 M11.5 9.5L14 12L11.5 14.5 M2 12H3.5C4.8 12 5.7 10.9 6.5 9.7 M9 6.2C10 4.7 10.8 4 12 4H14 M11.5 1.5L14 4L11.5 6.5";
const FIT: &str = "M2 6V2H6M10 2H14V6M14 10V14H10M6 14H2V10";
const GRID: &str = "M2 2H6V6H2ZM10 2H14V6H10ZM2 10H6V14H2ZM10 10H14V14H10Z";
const FOLDER: &str = "M1.5 4Q1.5 2.8 2.7 2.8H6L7.7 4.6H13.3Q14.5 4.6 14.5 5.8V12Q14.5 13.2 13.3 13.2H2.7Q1.5 13.2 1.5 12Z";

pub fn collections(s: &State, layout: Layout) -> El {
    let heading = row()
        .w_full()
        .h(32.0)
        .pl(10.0)
        .pr(3.0)
        .items_center()
        .justify_between()
        .child(label("Collections", 13.0, 580.0, muted()))
        .child(
            button("new", "New collection")
                .size(26.0, 26.0)
                .child(icon(PLUS, ink()))
                .on_press(|s: &mut State, tx: &mut rune::Tx| s.open_dialog(Dialog::New, tx)),
        );
    let mut tabs = col()
        .key("tabs")
        .role("tablist")
        .label("Collections")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(2.0)
        .scroll(ScrollSpec::default());
    for index in 1..s.db.collections.len() {
        tabs = tabs.child(tab(s, index));
    }
    let mut pane = col()
        .key("collections")
        .w(layout.left)
        .h_full()
        .px(10.0)
        .pb(12.0)
        .fill(rail())
        .border_sides([0.0, 1.0, 0.0, 0.0], line())
        .child(
            el().key("window-drag")
                .w_full()
                .h(if cfg!(target_os = "macos") {
                    44.0
                } else {
                    12.0
                })
                .window_drag(),
        )
        .child(heading)
        .child(tab(s, 0))
        .child(tabs.pt(2.0));
    if s.save_error {
        pane = pane.child(
            row()
                .w_full()
                .center_y()
                .justify_between()
                .px(6.0)
                .child(label("Save failed", 12.0, 500.0, Color::srgb(0xb2362f)))
                .child(
                    button("retry", "Retry")
                        .h(28.0)
                        .px(6.0)
                        .child(label("Retry", 12.0, 500.0, ink()))
                        .on_press(State::save),
                ),
        );
    }
    pane.child(zoom_controls(s, layout.size))
}

fn tab(s: &State, index: usize) -> El {
    let c = &s.db.collections[index];
    let active = s.db.active == index;
    let mut tab = row()
        .key(format!("tab-{index}"))
        .role("tab")
        .label(c.name.clone())
        .a11y_selected(active)
        .w_full()
        .h(33.0)
        .px(10.0)
        .gap(9.0)
        .center_y()
        .radius(6.0)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .press_on_return()
        .focus_ring(1.5, -1.0, accent())
        .fill(if active {
            Color::srgb(0xe7e7e4)
        } else {
            Color::BLACK.alpha(0.0)
        })
        .hover(if active {
            Color::srgb(0xe4e4e1)
        } else {
            hover()
        })
        .child(icon(
            if index == 0 { GRID } else { FOLDER },
            if active { ink() } else { muted() },
        ))
        .child(
            label(&c.name, 13.0, if active { 540.0 } else { 450.0 }, ink())
                .truncate()
                .grow(1.0),
        )
        .child(label(c.garment_count().to_string(), 12.0, 430.0, muted()))
        .on_press(move |s: &mut State, tx: &mut rune::Tx| {
            s.switch(index);
            tx.scroll_to_instant("shelf", 0.0, 0.0);
            tx.instant();
        });
    if index > 0 {
        tab = tab.on_secondary_press(move |s: &mut State, p, _| {
            s.menu = Some(Menu {
                at: Point::new(p.x, p.y),
                target: Target::Collection(index),
            });
        });
    }
    tab
}

fn zoom_controls(s: &State, size: Point) -> El {
    let cam = s.camera(size);
    let step = |key, title, path, factor| {
        button(key, title)
            .size(28.0, 28.0)
            .child(icon(path, muted()))
            .on_press(move |s: &mut State, tx: &mut rune::Tx| s.zoom(factor, size * 0.5, size, tx))
    };
    row()
        .key("zoom")
        .w_full()
        .h(34.0)
        .px(2.0)
        .center_y()
        .child(step("out", "Zoom out", MINUS, 1.0 / 1.2))
        .child(
            button("actual", "Actual size")
                .size(48.0, 28.0)
                .child(label(
                    format!("{:.0}%", cam.zoom * 100.0),
                    12.0,
                    480.0,
                    muted(),
                ))
                .on_press(move |s: &mut State, tx: &mut rune::Tx| {
                    s.zoom(1.0 / cam.zoom, size * 0.5, size, tx)
                }),
        )
        .child(step("in", "Zoom in", PLUS, 1.2))
        .child(el().grow(1.0))
        .child(
            button("fit", "Zoom to fit")
                .size(28.0, 28.0)
                .child(icon(FIT, muted()))
                .on_press(|s: &mut State, tx: &mut rune::Tx| s.set_view(None, tx)),
        )
}

pub fn shelf(s: &State, layout: Layout) -> El {
    let mut tabs = row()
        .key("panels")
        .role("tablist")
        .label("Items")
        .w_full()
        .h(31.0)
        .padding(3.0)
        .gap(2.0)
        .radius(7.0)
        .fill(Color::srgb(0xe9e9e6));
    for (panel, key, title) in [
        (Panel::Library, "library-tab", "Library"),
        (Panel::Outfits, "outfits-tab", "Outfits"),
    ] {
        let active = panel == s.panel;
        let mut tab = button(key, title)
            .role("tab")
            .a11y_selected(active)
            .w(0.0)
            .grow(1.0)
            .h(25.0)
            .radius(5.0)
            .child(label(
                title,
                12.5,
                if active { 560.0 } else { 480.0 },
                if active { ink() } else { muted() },
            ))
            .on_press(move |s: &mut State, tx: &mut rune::Tx| s.show_panel(panel, tx));
        if active {
            tab = tab.fill(Color::WHITE).hover(Color::WHITE).shadow(
                1.0,
                2.0,
                Color::BLACK.alpha(0.10),
            );
        }
        tabs = tabs.child(tab);
    }
    let pane = col()
        .key("right-pane")
        .w(layout.right)
        .h_full()
        .pt(12.0)
        .fill(rail())
        .border_sides([0.0, 0.0, 0.0, 1.0], line())
        .child(el().w_full().px(12.0).pb(9.0).child(tabs));
    match s.panel {
        Panel::Library => pane.child(library(s, layout)),
        Panel::Outfits => pane.child(suggestions(s, layout)),
    }
}

fn suggestions(s: &State, layout: Layout) -> El {
    let mut list = col()
        .key("outfits")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(12.0)
        .pb(14.0);
    if s.outfits.ideas.is_empty() {
        return list
            .center()
            .child(label("No outfits", 13.0, 450.0, muted()));
    }
    let width = layout.right - 25.0;
    let height = ((layout.size.y - 112.0) / 6.0).min(width * 0.56).floor();
    let scale = ((width - 12.0) / 445.0).min((height - 12.0) / 195.0);
    for (index, keys) in s.outfits.ideas.iter().enumerate() {
        if index > 0 {
            list = list.child(el().w_full().h(1.0).fill(line()));
        }
        let tile = el()
            .key(format!("outfit-{index}"))
            .role("group")
            .label(keys.join(", "))
            .size(width, height)
            .cursor(Cursor::Grab)
            .radius(6.0)
            .hover(hover())
            .on_drag(move |s: &mut State, d, tx| s.outfit_drag(index, layout, d, tx));
        list = list.child(outfit_images(
            tile,
            s,
            keys,
            Point::new(width * 0.5, height * 0.5),
            scale,
        ));
    }
    let shuffle = button("shuffle", "Shuffle")
        .w_full()
        .h(32.0)
        .fill(Color::srgb(0xe9e9e6))
        .hover(Color::srgb(0xe2e2df))
        .child(
            row()
                .center_y()
                .gap(7.0)
                .child(icon(SHUFFLE, ink()))
                .child(label("Shuffle", 13.0, 520.0, ink())),
        )
        .disabled(s.outfits.ideas.len() < 2)
        .on_press(|s: &mut State, tx: &mut rune::Tx| {
            s.outfits.shuffle();
            tx.instant();
        });
    list.child(el().grow(1.0)).child(shuffle)
}

fn library(s: &State, layout: Layout) -> El {
    let items = s.db.available();
    let gap = 5.0;
    let tile = ((layout.right - 28.0 - 2.0 * gap) / 3.0).floor();
    let mut pane = col()
        .key("shelf")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(14.0)
        .pt(3.0)
        .pb(16.0)
        .gap(17.0)
        .scroll(ScrollSpec::default());
    for category in Category::ALL {
        let section: Vec<_> = items.iter().filter(|i| i.category == category).collect();
        let mut group = col().key(category.section()).w_full().gap(gap).child(
            row()
                .h(28.0)
                .w_full()
                .px(5.0)
                .center_y()
                .justify_between()
                .child(label(category.section(), 13.0, 580.0, ink()))
                .child(label(section.len().to_string(), 12.0, 430.0, muted())),
        );
        for chunk in section.chunks(3) {
            let mut line = row().w_full().gap(gap);
            for item in chunk {
                let key = item.key.clone();
                let context_key = key.clone();
                let selected = s.selection.contains(&Object::Item(key.clone()));
                let mut thumb = el()
                    .key(format!("shelf-{key}"))
                    .role("option")
                    .label(key.clone())
                    .a11y_selected(selected)
                    .size(tile, tile)
                    .radius(6.0)
                    .center()
                    .cursor(Cursor::Grab)
                    .control_click_presses()
                    .child(photo(s, item, tile - 6.0))
                    .on_drag(move |s: &mut State, d, tx| s.shelf_drag(&key, layout, d, tx))
                    .on_secondary_press(move |s: &mut State, p, _| {
                        s.selection_menu(
                            Some((Object::Item(context_key.clone()), context_key.clone())),
                            Point::new(p.x, p.y),
                        );
                    });
                if selected {
                    thumb = thumb.fill(accent().alpha(0.09)).border(1.5, accent());
                } else {
                    thumb = thumb.hover(hover());
                }
                line = line.child(thumb);
            }
            group = group.child(line);
        }
        pane = pane.child(group);
    }
    pane
}
