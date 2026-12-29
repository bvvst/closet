mod dialogs;
mod panes;

use rune::{
    Color, Cursor, Cx, El, LineCap, PointerButton, Shape, SurfaceFit, TextStyle, canvas, el, row,
    text,
};

use crate::board::{Layout, Point, extent, side};
use crate::model::{Item, Object};
use crate::outfits::row_positions;
use crate::state::{Gesture, State};
use std::collections::BTreeMap;

fn ink() -> Color {
    Color::srgb(0x282827)
}
fn muted() -> Color {
    Color::srgb(0x70716e)
}
fn line() -> Color {
    Color::srgb(0xe1e1de)
}
fn rail() -> Color {
    Color::srgb(0xf7f7f5)
}
fn accent() -> Color {
    Color::srgb(0x387ae5)
}
fn hover() -> Color {
    Color::BLACK.alpha(0.047)
}

fn label(value: impl Into<String>, size: f32, weight: f32, color: Color) -> El {
    text(value.into())
        .font(TextStyle::new(size, weight))
        .color(color)
}

fn icon(path: &str, color: Color) -> El {
    canvas(
        Shape::new()
            .view_box(16.0, 16.0)
            .stroke_svg(path, 1.35, LineCap::Round, color),
    )
    .size(16.0, 16.0)
}

fn button(key: &str, title: &str) -> El {
    el().key(key.to_owned())
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .press_on_return()
        .cursor(Cursor::Pointer)
        .center()
        .radius(6.0)
        .hover(hover())
        .press(Color::BLACK.alpha(0.09))
        .focus_ring(1.5, 1.0, accent())
}

fn photo(s: &State, item: &Item, width: f32) -> El {
    let image = el().size(width, width).role("img").label(item.key.clone());
    match s.photos.get(&item.image) {
        Some(picture) if picture.error().is_none() => {
            image.pixels_fit(picture.pixels(), SurfaceFit::Fit)
        }
        _ => image
            .center()
            .child(label(&item.key, 11.0, 450.0, muted()).truncate()),
    }
}

fn outfit_images(mut parent: El, s: &State, keys: &[String], center: Point, scale: f32) -> El {
    for (key, offset) in keys.iter().zip(row_positions(&s.db, keys)) {
        let item = s.db.item(key);
        let width = side(item.category) * scale;
        let at = center + offset * scale;
        parent =
            parent.child(photo(s, item, width).absolute(at.x - width * 0.5, at.y - width * 0.5));
    }
    parent
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let layout = s.layout(cx.window_size());
    let mut root = row()
        .key("closet")
        .w_full()
        .h_full()
        .fill(Color::WHITE)
        .key_layer(move |s: &mut State, e, tx| s.keyboard(e, tx, layout.size))
        .child(panes::collections(s, layout))
        .child(board(s, layout))
        .child(panes::shelf(s, layout));
    if let Some(Gesture::Add {
        ref key,
        pointer: Some(at),
        ..
    }) = s.gesture
        && !layout.inside(at)
    {
        root = root.child(
            photo(s, s.db.item(key), 84.0)
                .opacity(0.84)
                .absolute(layout.left + at.x - 42.0, at.y - 42.0),
        );
    }
    if let Some(Gesture::Outfit {
        index,
        pointer: Some(at),
    }) = s.gesture
    {
        let scale = if layout.inside(at) {
            s.camera(layout.size).zoom
        } else {
            0.4
        };
        let center = Point::new(layout.left + at.x, at.y);
        root = root.child(outfit_images(
            el().key("outfit-preview")
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .opacity(0.78),
            s,
            &s.outfits.ideas[index],
            center,
            scale,
        ));
    }
    if let Some(menu) = &s.menu {
        root = root.child(dialogs::menu(s, menu, layout));
    }
    if let Some(dialog) = &s.dialog {
        root = root.child(dialogs::dialog(s, dialog));
    }
    root
}

fn board(s: &State, layout: Layout) -> El {
    let size = layout.size;
    let cam = s.camera(size);
    let cursor = match &s.gesture {
        Some(Gesture::Pan { .. } | Gesture::Move { .. }) => Cursor::Grabbing,
        _ if s.hand || s.over_item => Cursor::Grab,
        _ => Cursor::Default,
    };
    let mut plane = el()
        .key("canvas")
        .size(size.x, size.y)
        .clip_soft(0.0)
        .fill(Color::WHITE)
        .cursor(cursor)
        .control_click_presses()
        .pointer_buttons([PointerButton::Middle, PointerButton::Secondary])
        .on_drag(State::canvas_drag)
        .on_pointer_move_local(move |s: &mut State, p, tx| {
            let over = s.hit(Point::new(p.x, p.y), size).is_some();
            if over == s.over_item {
                tx.live_only();
            }
            s.over_item = over;
        })
        .on_secondary_press_local(move |s: &mut State, p, _| {
            let hit = s
                .hit(Point::new(p.x, p.y), size)
                .map(|p| (p.object(), p.key.clone()));
            let point = p.window();
            s.selection_menu(hit, Point::new(point.x, point.y));
        })
        .on_wheel(move |s: &mut State, ev, tx| s.wheel(ev, size, tx))
        .on_magnify(move |s: &mut State, ev, tx| {
            s.zoom(1.0 + ev.delta, Point::new(ev.x, ev.y), size, tx);
            true
        })
        .on_smart_magnify(move |s: &mut State, x, y, tx| {
            if s.db.current().view.is_some() {
                s.set_view(None, tx);
            } else {
                s.zoom(2.0, Point::new(x, y), size, tx);
            }
            true
        });

    let moving = match s.gesture {
        Some(Gesture::Move { delta, .. }) if delta.moved() => Some(delta),
        _ => None,
    };
    // Keep the picked group above the rest while dragging, without changing the saved order.
    let mut lifted = Vec::new();
    let mut bounds = BTreeMap::<Object, (Point, Point)>::new();
    for placement in &s.db.current().items {
        let item = s.db.item(&placement.key);
        let object = placement.object();
        let selected = s.selection.contains(&object);
        let mut at = cam.screen(placement.at, size);
        let width = side(item.category) * cam.zoom;
        if selected && let Some(delta) = moving {
            at = at + delta;
        }
        if selected {
            let half = extent(item.category) * cam.zoom + Point::new(5.0, 5.0);
            let (min, max) = bounds.entry(object).or_insert((at, at));
            min.x = min.x.min(at.x - half.x);
            min.y = min.y.min(at.y - half.y);
            max.x = max.x.max(at.x + half.x);
            max.y = max.y.max(at.y + half.y);
        }
        if at.x < -width || at.x > size.x + width || at.y < -width || at.y > size.y + width {
            continue;
        }
        let id = match placement.copy {
            Some(id) => format!("copy-{id}"),
            None => format!("piece-{}", item.key),
        };
        let image = photo(s, item, width)
            .key(id)
            .absolute(at.x - width / 2.0, at.y - width / 2.0);
        if selected && moving.is_some() {
            lifted.push(image);
        } else {
            plane = plane.child(image);
        }
    }
    for item in lifted {
        plane = plane.child(item);
    }
    for (object, (min, max)) in bounds {
        plane = plane.child(
            el().key(format!("selection-{object:?}"))
                .size(max.x - min.x, max.y - min.y)
                .absolute(min.x, min.y)
                .radius(5.0)
                .fill(accent().alpha(0.045))
                .border(1.5, accent()),
        );
    }
    if let Some(Gesture::Select { start, end, .. }) = s.gesture
        && (end - start).moved()
    {
        plane = plane.child(
            el().key("marquee")
                .absolute(start.x.min(end.x), start.y.min(end.y))
                .size((end.x - start.x).abs(), (end.y - start.y).abs())
                .fill(accent().alpha(0.10))
                .border(1.0, accent()),
        );
    }
    if let Some(Gesture::Add {
        pointer: Some(pos), ..
    }) = s.gesture
        && layout.inside(pos)
    {
        for p in s.preview(size, Some(pos)) {
            let item = s.db.item(&p.key);
            let at = cam.screen(p.at, size);
            let width = side(item.category) * cam.zoom;
            plane = plane.child(
                photo(s, item, width)
                    .opacity(0.77)
                    .key(format!("drop-{}", item.key))
                    .absolute(at.x - width * 0.5, at.y - width * 0.5),
            );
        }
    }
    plane
}
