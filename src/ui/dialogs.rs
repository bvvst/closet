use super::*;
use crate::model::Category;
use crate::state::{Dialog, Menu, Target};
use rune::{TextEdit, Tx, col, text_input};

fn menu_item(key: &str, title: &str, action: impl Fn(&mut State, &mut Tx) + 'static) -> El {
    row()
        .key(key.to_owned())
        .role("menuitem")
        .label(title.to_owned())
        .w_full()
        .h(28.0)
        .px(9.0)
        .radius(5.0)
        .center_y()
        .hover(hover())
        .focusable(true)
        .press_on_return()
        .focus_ring(1.5, -1.0, accent())
        .child(label(title, 13.0, 450.0, ink()))
        .on_press(move |s: &mut State, tx: &mut Tx| {
            tx.instant();
            s.menu = None;
            action(s, tx);
        })
}

pub fn menu(s: &State, menu: &Menu, layout: Layout) -> El {
    let mut rows = Vec::new();
    match &menu.target {
        Target::Collection(i) => {
            let index = *i;
            rows.push(menu_item("rename", "Rename", move |s, tx| {
                s.open_dialog(Dialog::Rename(index), tx)
            }));
            rows.push(menu_item("delete", "Delete", move |s, tx| {
                s.open_dialog(Dialog::Delete(index), tx)
            }));
        }
        Target::Selection(key) => {
            if s.can_group() {
                rows.push(menu_item("make-outfit", "Make outfit", |s, _| {
                    s.make_outfit()
                }));
            }
            if s.can_ungroup() {
                rows.push(menu_item("ungroup", "Ungroup", |s, _| s.ungroup()));
            }
            if let Some(key) = key.clone() {
                rows.push(menu_item("edit", "Edit", move |s, tx| {
                    s.open_dialog(Dialog::Edit(key.clone()), tx)
                }));
            }
            if s.on_shelf() {
                rows.push(menu_item("add", "Add", move |s, _| {
                    s.add_selected(layout.size, None)
                }));
            } else if s.can_remove() {
                rows.push(menu_item("remove", "Remove", move |s, _| {
                    s.remove_selected(layout.size)
                }));
            }
        }
    }
    let window = layout.window();
    col()
        .key("menu")
        .role("menu")
        .w(144.0)
        .padding(4.0)
        .gap(1.0)
        .absolute(
            menu.at.x.min(window.x - 150.0),
            menu.at.y.min(window.y - (14.0 + rows.len() as f32 * 29.0)),
        )
        .radius(9.0)
        .fill(Color::WHITE)
        .border(1.0, line())
        .shadow(4.0, 16.0, Color::BLACK.alpha(0.15))
        .modal_tx(true, |s: &mut State, tx| {
            tx.instant();
            s.menu = None;
        })
        .children(rows)
}

fn field(key: &str, title: &str, edit: &TextEdit) -> El {
    let input = text_input(edit, TextStyle::new(13.0, 420.0).lh(18.0))
        .key(key.to_owned())
        .label(title.to_owned())
        .w_full()
        .px(9.0)
        .color(ink())
        .radius(6.0)
        .fill(Color::WHITE)
        .border(1.0, Color::srgb(0xd2d2cf))
        .focus_border(accent())
        .on_submit(State::submit);
    match key {
        "source" => input
            .single_line()
            .h(32.0)
            .py(7.0)
            .on_edit(|s: &mut State| &mut s.draft.source),
        "note" => input
            .h(76.0)
            .py(6.0)
            .return_inserts_newline(true)
            .indent_with_tab(false)
            .on_edit(|s: &mut State| &mut s.draft.note),
        _ => input
            .single_line()
            .h(32.0)
            .py(7.0)
            .on_edit(|s: &mut State| &mut s.draft.name),
    }
}

fn caption(title: &str) -> El {
    label(title, 12.0, 520.0, muted())
}

fn editor(s: &State, key: &str) -> El {
    let mut category = row()
        .key("category")
        .role("radiogroup")
        .label("Category")
        .w_full()
        .gap(3.0)
        .padding(3.0)
        .radius(7.0)
        .fill(Color::srgb(0xefefed));
    for c in Category::ALL {
        let active = c == s.draft.category;
        let mut option = button(c.label(), c.label())
            .role("radio")
            .checked(active)
            .grow(1.0)
            .h(26.0)
            .radius(5.0)
            .child(label(c.label(), 12.0, 500.0, ink()))
            .on_press(move |s: &mut State| s.draft.category = c);
        if active {
            option = option.fill(Color::WHITE).hover(Color::WHITE).shadow(
                1.0,
                3.0,
                Color::BLACK.alpha(0.11),
            );
        }
        category = category.child(option);
    }
    let mut fields =
        col()
            .grow(1.0)
            .gap(6.0)
            .child(caption("Key"))
            .child(field("name", "Key", &s.draft.name));
    if s.duplicate() {
        fields = fields.child(label("Key in use", 12.0, 480.0, Color::srgb(0xb2362f)));
    }
    fields = fields
        .child(caption("Source").pt(5.0))
        .child(field("source", "Source", &s.draft.source))
        .child(caption("Category").pt(5.0))
        .child(category)
        .child(caption("Note").pt(5.0))
        .child(field("note", "Note", &s.draft.note));
    row()
        .w_full()
        .gap(20.0)
        .items_center()
        .child(photo(s, s.db.item(key), 188.0))
        .child(fields)
}

pub fn dialog(s: &State, kind: &Dialog) -> El {
    let (title, action) = match kind {
        Dialog::New => ("New collection", "Create"),
        Dialog::Rename(_) => ("Rename collection", "Save"),
        Dialog::Delete(_) => ("Delete collection", "Delete"),
        Dialog::Edit(_) => ("Edit item", "Save"),
    };
    let deleting = matches!(kind, Dialog::Delete(_));
    let valid = deleting || (!s.draft.name.text.trim().is_empty() && !s.duplicate());
    let mut dialog = col()
        .key("dialog")
        .role("dialog")
        .label(title)
        .padding(20.0)
        .w(if matches!(kind, Dialog::Edit(_)) {
            540.0
        } else {
            328.0
        })
        .gap(14.0)
        .radius(13.0)
        .fill(Color::WHITE)
        .shadow(8.0, 40.0, Color::BLACK.alpha(0.16))
        .modal(true, |s: &mut State| s.dialog = None);
    match kind {
        Dialog::Edit(key) => dialog = dialog.child(editor(s, key)),
        Dialog::Delete(i) => {
            dialog = dialog.child(label(&s.db.collections[*i].name, 15.0, 570.0, ink()).truncate());
        }
        _ => {
            dialog = dialog.child(label(title, 15.0, 580.0, ink())).child(field(
                "name",
                "Name",
                &s.draft.name,
            ));
            if s.duplicate() {
                dialog = dialog.child(label("Name in use", 12.0, 480.0, Color::srgb(0xb2362f)));
            }
        }
    }
    let mut confirm = button("confirm", action)
        .h(30.0)
        .px(14.0)
        .child(label(action, 13.0, 520.0, Color::WHITE))
        .fill(if deleting {
            Color::srgb(0xc33b34)
        } else {
            ink()
        })
        .hover(if deleting {
            Color::srgb(0xb3322c)
        } else {
            Color::srgb(0x424240)
        })
        .press(Color::BLACK)
        .on_press(State::submit);
    if !deleting {
        confirm = confirm.default_button();
    }
    if !valid {
        confirm = confirm.opacity(0.4).disabled(true);
    }
    dialog = dialog.child(
        row()
            .w_full()
            .justify_end()
            .gap(7.0)
            .pt(3.0)
            .child(
                button("cancel", "Cancel")
                    .h(30.0)
                    .px(12.0)
                    .child(label("Cancel", 13.0, 480.0, ink()))
                    .on_press(|s: &mut State| s.dialog = None),
            )
            .child(confirm),
    );
    el().key("backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(Color::BLACK.alpha(0.16))
        .child(dialog)
}
