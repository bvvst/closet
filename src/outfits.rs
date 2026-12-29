use crate::board::{Layout, Point, extent};
use crate::model::{Category, Closet, Object, Placement, Selection};
use crate::state::{Gesture, State};
use rune::{Drag, Phase, Tx};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Library,
    Outfits,
}

impl Panel {
    pub fn initial(db: &Closet) -> Self {
        if db.active == 0 {
            Self::Outfits
        } else {
            Self::Library
        }
    }
}

#[derive(Default)]
pub struct Outfits {
    wardrobe: [Vec<String>; 3],
    pub ideas: Vec<Vec<String>>,
}

impl Outfits {
    // Use catalog order so moving a garment, raising it, or dropping a copy
    // can't reshuffle suggestions or give that garment extra weight.
    pub fn refresh(&mut self, db: &Closet) {
        let wardrobe = Category::ALL.map(|category| {
            db.items
                .iter()
                .filter(|i| i.category == category && db.current().contains(&i.key))
                .map(|i| i.key.clone())
                .collect::<Vec<_>>()
        });
        if self.wardrobe != wardrobe {
            self.wardrobe = wardrobe;
            self.shuffle();
        }
    }

    pub fn shuffle(&mut self) {
        let [jackets, tops, bottoms] = &self.wardrobe;
        let layers = self
            .wardrobe
            .iter()
            .filter(|group| !group.is_empty())
            .count();
        self.ideas.clear();
        if layers < 2 {
            return;
        }

        // Each index represents one possible combination. A top and bottom
        // can be worn with or without a jacket. Every draw uses the whole pool.
        let width = bottoms.len().max(1);
        let stride = width * tops.len().max(1);
        let count = stride * (jackets.len() + usize::from(!tops.is_empty() && !bottoms.is_empty()));
        let mut picks = fastrand::choose_multiple(0..count, 6.min(count));
        fastrand::shuffle(&mut picks);
        self.ideas = picks
            .into_iter()
            .map(|i| {
                [
                    jackets.get(i / stride),
                    tops.get((i % stride) / width),
                    bottoms.get(i % width),
                ]
                .into_iter()
                .flatten()
                .cloned()
                .collect()
            })
            .collect();
    }
}

// The same horizontal arrangement is used for the shelf, drag preview, and drop.
pub fn row_positions(db: &Closet, keys: &[String]) -> Vec<Point> {
    let mut next = 0.0;
    let mut centers = Vec::with_capacity(keys.len());
    for key in keys {
        let half = extent(db.item(key).category).x;
        centers.push(Point::new(next + half, 0.0));
        next += 2.0 * half + 10.0;
    }
    for at in &mut centers {
        at.x -= (next - 10.0) * 0.5;
    }
    centers
}

impl State {
    pub fn show_panel(&mut self, panel: Panel, tx: &mut Tx) {
        if self.panel != panel {
            if self.on_shelf() {
                self.clear_selection();
            }
            self.panel = panel;
            tx.instant();
        }
    }

    pub fn can_group(&self) -> bool {
        !self.on_shelf() && self.selection.len() > 1
    }

    pub fn can_ungroup(&self) -> bool {
        self.selection
            .iter()
            .any(|k| matches!(k, Object::Outfit(_)))
    }

    pub fn make_outfit(&mut self) {
        if !self.can_group() {
            return;
        }
        let id = self.db.current().next_id();
        let members = std::mem::take(&mut self.selection);
        self.change(|db| {
            let items = &mut db.current_mut().items;
            items.sort_by_key(|p| members.contains(&p.object()));
            for p in items {
                if members.contains(&p.object()) {
                    p.outfit = Some(id);
                }
            }
        });
        self.selection.insert(Object::Outfit(id));
    }

    pub fn ungroup(&mut self) {
        let groups = std::mem::take(&mut self.selection);
        let mut pieces = Selection::new();
        self.change(|db| {
            for p in &mut db.current_mut().items {
                if groups.contains(&p.object()) {
                    p.outfit = None;
                    pieces.insert(p.object());
                }
            }
        });
        self.selection = pieces;
    }

    pub fn outfit_drag(&mut self, index: usize, layout: Layout, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.cancelled() {
            self.gesture = None;
            return;
        }
        let pointer = layout.local(d.window_point());
        let moved = Point::new(d.dx, d.dy).moved();
        match d.phase {
            Phase::Down => {
                self.gesture = Some(Gesture::Outfit {
                    index,
                    pointer: None,
                })
            }
            Phase::Move => {
                if let Some(Gesture::Outfit { pointer: at, .. }) = &mut self.gesture {
                    *at = moved.then_some(pointer);
                }
            }
            Phase::Up => {
                if let Some(Gesture::Outfit { index, .. }) = self.gesture.take()
                    && moved
                    && layout.inside(pointer)
                {
                    self.drop_outfit(index, pointer, layout.size);
                }
            }
        }
    }

    fn drop_outfit(&mut self, index: usize, pointer: Point, size: Point) {
        let Some(keys) = self.outfits.ideas.get(index) else {
            return;
        };
        let camera = self.camera(size);
        let center = camera.world(pointer, size);
        let id = self.db.current().next_id();
        let positions = row_positions(&self.db, keys);
        let group = keys
            .iter()
            .zip(positions)
            .enumerate()
            .map(|(i, (key, offset))| Placement {
                key: key.clone(),
                at: center + offset,
                outfit: Some(id),
                copy: Some(id + 1 + i as u64),
            })
            .collect::<Vec<_>>();
        self.change(|db| {
            let board = db.current_mut();
            board.view = Some(camera);
            board.items.extend(group);
        });
        self.clear_selection();
        self.selection.insert(Object::Outfit(id));
    }
}
