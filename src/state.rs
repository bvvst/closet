use std::collections::HashMap;
use std::mem;

use crate::board::{Camera, Layout, Point, side};
use crate::model::{Category, Closet, Collection, Item, Object, Placement, Selection, Store};
use crate::outfits::{Outfits, Panel};
use rune::{Image, ImageCache, TextEdit, Tx, WakeKey, Waker};

// A board can show the entire catalog. Keep every image and its mip chain resident
// together so Rune doesn't cycle visible textures in and out on successive frames.
pub const PHOTO_BUDGET: u64 = 128 * 1024 * 1024;

pub fn photo_side(count: usize) -> f32 {
    // RGBA costs four bytes per pixel, plus one third for mip levels.
    let pixels = PHOTO_BUDGET * 3 / 16 / count.max(1) as u64;
    pixels.isqrt().clamp(1, 1024) as f32
}

pub enum Gesture {
    Move {
        object: Object,
        key: String,
        delta: Point,
        collapse: bool,
    },
    Select {
        start: Point,
        end: Point,
        base: Selection,
    },
    Pan {
        from: Camera,
        delta: Point,
    },
    Add {
        key: String,
        pointer: Option<Point>,
        collapse: bool,
    },
    Outfit {
        index: usize,
        pointer: Option<Point>,
    },
}

pub enum Target {
    Selection(Option<String>),
    Collection(usize),
}

pub struct Menu {
    pub at: Point,
    pub target: Target,
}

#[derive(Clone)]
pub enum Dialog {
    New,
    Rename(usize),
    Delete(usize),
    Edit(String),
}

pub struct Draft {
    pub name: TextEdit,
    pub source: TextEdit,
    pub note: TextEdit,
    pub category: Category,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: TextEdit::default(),
            source: TextEdit::default(),
            note: TextEdit::default(),
            category: Category::Top,
        }
    }
}

pub struct State {
    pub db: Closet,
    pub store: Store,
    pub photos: HashMap<String, Image>,
    pub selection: Selection,
    pub panel: Panel,
    pub outfits: Outfits,
    pub anchor: Option<String>,
    pub gesture: Option<Gesture>,
    pub hand: bool,
    pub over_item: bool,
    pub dialog: Option<Dialog>,
    pub draft: Draft,
    pub menu: Option<Menu>,
    pub save_error: bool,
    undo: Vec<Closet>,
    redo: Vec<Closet>,
    save_due: Option<f64>,
}

impl State {
    pub fn new(store: Store, db: Closet) -> Self {
        let mut outfits = Outfits::default();
        outfits.refresh(&db);
        Self {
            panel: Panel::initial(&db),
            outfits,
            db,
            store,
            photos: HashMap::new(),
            selection: Selection::new(),
            anchor: None,
            gesture: None,
            hand: false,
            over_item: false,
            dialog: None,
            draft: Draft::default(),
            menu: None,
            save_error: false,
            undo: vec![],
            redo: vec![],
            save_due: None,
        }
    }

    pub fn load_photos(&mut self, wake: Waker) {
        let cache = ImageCache::new(wake);
        let dir = self.store.images();
        let side = photo_side(self.db.items.len());
        for i in &self.db.items {
            let image = cache.file_scaled(dir.join(&i.image), side, 1.0);
            self.photos.insert(i.image.clone(), image);
        }
    }

    pub fn save(&mut self) {
        self.save_due = None;
        self.save_error = match self.store.save(&self.db) {
            Ok(()) => false,
            Err(e) => {
                eprintln!("Saving closet.json: {e:#}");
                true
            }
        };
    }

    pub fn poll(&mut self, now: f64, _: &mut Tx) -> bool {
        if self.save_due.is_some_and(|deadline| deadline <= now) {
            self.save();
            return true;
        }
        false
    }

    pub fn flush(&mut self, _: &mut Tx) {
        if self.save_due.is_some() {
            self.save();
        }
    }

    pub fn set_view(&mut self, cam: Option<Camera>, tx: &mut Tx) {
        self.db.current_mut().view = cam;
        let due = tx.clock() + 0.24;
        self.save_due = Some(due);
        tx.wake_at_key(WakeKey::new(1), due);
        tx.instant();
    }

    pub fn camera(&self, size: Point) -> Camera {
        if let Some(Gesture::Pan { from, delta }) = self.gesture {
            return Camera {
                center: from.center - delta * (1.0 / from.zoom),
                ..from
            };
        }
        self.db
            .current()
            .view
            .unwrap_or_else(|| Camera::fit(&self.db, size))
    }

    pub fn layout(&self, window: (f32, f32)) -> Layout {
        Layout::new(window)
    }

    pub fn change(&mut self, f: impl FnOnce(&mut Closet)) {
        let before = self.db.clone();
        f(&mut self.db);
        if self.db != before {
            if self.db.active != before.active {
                self.panel = Panel::initial(&self.db);
            }
            self.outfits.refresh(&self.db);
            if self.undo.len() == 64 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
            self.save();
        }
    }

    pub fn history(&mut self, redo: bool) {
        let (from, to) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(snapshot) = from.pop() {
            if self.db.active != snapshot.active {
                self.panel = Panel::initial(&snapshot);
            }
            to.push(mem::replace(&mut self.db, snapshot));
            self.outfits.refresh(&self.db);
            self.clear_selection();
            self.save();
        }
    }

    pub fn clear_selection(&mut self) {
        self.gesture = None;
        self.selection.clear();
        self.anchor = None;
        self.over_item = false;
    }

    pub fn switch(&mut self, index: usize) {
        if self.db.active != index {
            self.clear_selection();
            let entering_or_leaving_all = index == 0 || self.db.active == 0;
            self.db.active = index;
            if entering_or_leaving_all {
                self.panel = Panel::initial(&self.db);
            }
            self.outfits.refresh(&self.db);
            self.save();
        }
    }

    pub fn on_shelf(&self) -> bool {
        matches!(self.selection.first(), Some(Object::Item(key)) if !self.db.current().contains(key))
    }

    // In All, selecting both an outfit made from originals and a dropped
    // outfit must only remove the latter.
    fn removable(&self) -> impl Iterator<Item = Object> + '_ {
        self.db
            .current()
            .items
            .iter()
            .filter(|p| self.db.active != 0 || p.copy.is_some())
            .map(Placement::object)
            .filter(|object| self.selection.contains(object))
    }

    pub fn can_remove(&self) -> bool {
        self.removable().next().is_some()
    }

    pub fn remove_selected(&mut self, size: Point) {
        let keys = self.removable().collect::<Selection>();
        if keys.is_empty() {
            return;
        }
        let camera = self.camera(size);
        self.change(|db| {
            db.current_mut().view = Some(camera);
            db.remove(&keys);
        });
        self.clear_selection();
    }

    pub fn move_selected(&mut self, delta: Point, size: Point) {
        if self.selection.is_empty() || self.on_shelf() {
            return;
        }
        let selected = self.selection.clone();
        let camera = self.camera(size);
        self.change(|db| {
            let collection = db.current_mut();
            collection.view = Some(camera);
            for p in &mut collection.items {
                if selected.contains(&p.object()) {
                    p.at = p.at + delta;
                }
            }
            // The last placement paints on top. Keep the selected group's internal order.
            collection
                .items
                .sort_by_key(|p| selected.contains(&p.object()));
        });
    }

    pub fn hit(&self, local: Point, size: Point) -> Option<&Placement> {
        let cam = self.camera(size);
        let world = cam.world(local, size);
        for p in self.db.current().items.iter().rev() {
            let item = self.db.item(&p.key);
            let offset = (world - p.at) * (1.0 / side(item.category));
            if offset.x.abs() >= 0.5 || offset.y.abs() >= 0.5 {
                continue;
            }
            // Transparent margins and gaps between sleeves pass clicks to the item behind.
            let covered = self.photos.get(&item.image).and_then(|image| {
                image.with_mip(2, |w, h, bytes| {
                    let x = ((offset.x + 0.5) * w as f32) as usize;
                    let y = ((offset.y + 0.5) * h as f32) as usize;
                    bytes
                        .get((y * w as usize + x) * 4 + 3)
                        .is_some_and(|&a| a >= 32)
                })
            });
            if covered.unwrap_or(true) {
                return Some(p);
            }
        }
        None
    }

    pub fn selection_menu(&mut self, hit: Option<(Object, String)>, at: Point) {
        let key = if let Some((object, key)) = hit {
            if !self.selection.contains(&object) {
                self.clear_selection();
                self.selection.insert(object);
            }
            Some(key)
        } else if self.can_group() || self.can_ungroup() {
            None
        } else {
            return;
        };
        self.menu = Some(Menu {
            at,
            target: Target::Selection(key),
        });
    }

    pub fn open_dialog(&mut self, dialog: Dialog, tx: &mut Tx) {
        self.menu = None;
        self.gesture = None;
        self.hand = false;
        self.draft = Draft::default();
        match &dialog {
            Dialog::Edit(key) => {
                let item = self.db.item(key);
                self.draft = Draft {
                    name: TextEdit::new(key),
                    source: TextEdit::new(&item.source),
                    note: TextEdit::new(&item.note),
                    category: item.category,
                };
                self.draft.source.set_selection(0, item.source.len());
                tx.focus("source", false);
            }
            Dialog::New => tx.focus("name", false),
            Dialog::Rename(index) => {
                let name = &self.db.collections[*index].name;
                self.draft.name = TextEdit::new(name);
                self.draft.name.set_selection(0, name.len());
                tx.focus("name", false);
            }
            Dialog::Delete(_) => tx.focus("cancel", false),
        }
        self.dialog = Some(dialog);
    }

    pub fn duplicate(&self) -> bool {
        let name = self.draft.name.text.trim();
        match &self.dialog {
            Some(Dialog::Edit(key)) => self.db.items.iter().any(|i| i.key != *key && i.key == name),
            Some(Dialog::New | Dialog::Rename(_)) => {
                self.db.collections.iter().enumerate().any(|(i, c)| {
                    !matches!(self.dialog, Some(Dialog::Rename(index)) if index == i)
                        && c.name.to_lowercase() == name.to_lowercase()
                })
            }
            _ => false,
        }
    }

    pub fn submit(&mut self, tx: &mut Tx) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let name = self.draft.name.text.trim().to_owned();
        if !matches!(dialog, Dialog::Delete(_)) && (name.is_empty() || self.duplicate()) {
            return;
        }
        match dialog {
            Dialog::New => {
                self.change(|db| {
                    db.collections.push(Collection::new(name));
                    db.active = db.collections.len() - 1;
                });
                self.clear_selection();
                tx.scroll_to_bottom_instant("tabs");
                tx.scroll_to_instant("shelf", 0.0, 0.0);
            }
            Dialog::Rename(i) if i != 0 => self.change(|db| db.collections[i].name = name),
            Dialog::Delete(i) if i != 0 => {
                self.change(|db| {
                    db.collections.remove(i);
                    if db.active == i {
                        db.active = 0;
                    } else if db.active > i {
                        db.active -= 1;
                    }
                });
                self.clear_selection();
            }
            Dialog::Edit(key) => {
                let item = Item {
                    key: name.clone(),
                    image: self.db.item(&key).image.clone(),
                    category: self.draft.category,
                    source: self.draft.source.text.trim().to_owned(),
                    note: self.draft.note.text.to_string(),
                };
                self.change(|db| db.replace_item(&key, item));
                if self.selection.remove(&Object::Item(key)) {
                    self.selection.insert(Object::Item(name));
                }
                self.anchor = None;
            }
            _ => {}
        }
        self.dialog = None;
        tx.instant();
    }
}
