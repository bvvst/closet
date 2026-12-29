use rune::{Drag, Key, KeyEvent, Mods, Phase, PointerButton, Tx, WheelEvent};

use crate::board::{Layout, Point, arrange, extent};
use crate::model::{Object, Placement, Selection};
use crate::state::{Dialog, Gesture, State};

fn modified(mods: Mods) -> bool {
    mods.shift || mods.ctrl || mods.cmd
}

impl State {
    fn pick(&mut self, object: Object, mods: Mods, shelf: bool) -> bool {
        if self.on_shelf() != shelf {
            self.clear_selection();
        }
        if shelf
            && mods.shift
            && let Object::Item(key) = &object
            && let Some(anchor) = &self.anchor
        {
            let available = self.db.available();
            let position = |k: &str| available.iter().position(|item| item.key == k);
            if let (Some(a), Some(b)) = (position(anchor), position(key)) {
                let range = available[a.min(b)..=a.max(b)]
                    .iter()
                    .map(|i| Object::Item(i.key.clone()));
                if !mods.ctrl && !mods.cmd {
                    self.selection.clear();
                }
                self.selection.extend(range);
                return false;
            }
        }
        if shelf && let Object::Item(key) = &object {
            self.anchor = Some(key.clone());
        }
        if modified(mods) {
            if !self.selection.remove(&object) {
                self.selection.insert(object);
            }
            return false;
        }
        // Keep the group intact until release, in case this press becomes a drag.
        if self.selection.contains(&object) {
            return true;
        }
        self.selection = Selection::from([object]);
        false
    }

    pub fn canvas_drag(&mut self, d: &mut Drag, tx: &mut Tx) {
        let size = Point::new(d.w, d.h);
        let pos = Point::new(d.x, d.y);
        let delta = Point::new(d.dx, d.dy);
        tx.instant();
        if d.cancelled() {
            if let Some(Gesture::Select { base, .. }) = self.gesture.take() {
                self.selection = base;
            }
            return;
        }
        if d.phase == Phase::Down {
            let mods = d.press_mods();
            self.gesture = if self.hand || tx.button() != PointerButton::Primary {
                Some(Gesture::Pan {
                    from: self.camera(size),
                    delta,
                })
            } else if let Some(hit) = self.hit(pos, size) {
                let (object, key) = (hit.object(), hit.key.clone());
                let collapse = self.pick(object.clone(), mods, false);
                self.selection.contains(&object).then_some(Gesture::Move {
                    object,
                    key,
                    delta,
                    collapse,
                })
            } else {
                if !modified(mods) || self.on_shelf() {
                    self.clear_selection();
                }
                Some(Gesture::Select {
                    start: pos,
                    end: pos,
                    base: self.selection.clone(),
                })
            };
            return;
        }

        let cam = self.camera(size);
        match &mut self.gesture {
            Some(Gesture::Move { delta: offset, .. } | Gesture::Pan { delta: offset, .. }) => {
                *offset = delta;
            }
            Some(Gesture::Select { start, end, base }) => {
                *end = pos;
                self.selection.clone_from(base);
                if delta.moved() {
                    for p in &self.db.current().items {
                        let at = cam.screen(p.at, size);
                        let e = extent(self.db.item(&p.key).category) * cam.zoom;
                        if at.x + e.x >= start.x.min(pos.x)
                            && at.x - e.x <= start.x.max(pos.x)
                            && at.y + e.y >= start.y.min(pos.y)
                            && at.y - e.y <= start.y.max(pos.y)
                        {
                            self.selection.insert(p.object());
                        }
                    }
                }
            }
            _ => {}
        }
        if d.phase != Phase::Up {
            return;
        }

        let camera = self.camera(size);
        match self.gesture.take() {
            Some(Gesture::Move {
                object,
                key,
                collapse,
                ..
            }) => {
                if delta.moved() {
                    self.move_selected(delta * (1.0 / cam.zoom), size);
                } else if d.clicks == 2 && !modified(d.press_mods()) {
                    self.open_dialog(Dialog::Edit(key), tx);
                } else if collapse {
                    self.selection = Selection::from([object]);
                }
            }
            Some(Gesture::Pan { .. }) if delta.moved() => self.set_view(Some(camera), tx),
            _ => {}
        }
    }

    pub fn shelf_drag(&mut self, key: &str, layout: Layout, d: &mut Drag, tx: &mut Tx) {
        tx.instant();
        if d.cancelled() {
            self.gesture = None;
            return;
        }
        if d.phase == Phase::Down {
            let object = Object::Item(key.to_owned());
            let collapse = self.pick(object.clone(), d.press_mods(), true);
            self.gesture = self.selection.contains(&object).then(|| Gesture::Add {
                key: key.to_owned(),
                pointer: None,
                collapse,
            });
            return;
        }
        let point = layout.local(d.window_point());
        let moved = Point::new(d.dx, d.dy).moved();
        if d.phase == Phase::Move {
            if let Some(Gesture::Add { pointer, .. }) = &mut self.gesture {
                *pointer = moved.then_some(point);
            }
        } else if let Some(Gesture::Add { key, collapse, .. }) = self.gesture.take() {
            if moved {
                if layout.inside(point) {
                    self.add_selected(layout.size, Some(point));
                }
            } else if d.clicks == 2 && !modified(d.press_mods()) {
                self.add_selected(layout.size, None);
            } else if collapse {
                self.selection = Selection::from([Object::Item(key)]);
            }
        }
    }

    pub fn preview(&self, size: Point, pointer: Option<Point>) -> Vec<Placement> {
        let keys = self
            .db
            .available()
            .iter()
            .filter(|i| self.selection.contains(&Object::Item(i.key.clone())))
            .map(|i| i.key.clone())
            .collect::<Vec<_>>();
        let cam = self.camera(size);
        let center = pointer.map_or(cam.center, |p| cam.world(p, size));
        let mut proposed = arrange(&keys, center, size);
        if pointer.is_none() {
            // Keyboard and double-click additions look for free space near the viewport center.
            let mut offsets = (-6..=6)
                .flat_map(|y: i32| (-6..=6).map(move |x: i32| (x, y)))
                .collect::<Vec<_>>();
            offsets.sort_by_key(|(x, y)| x * x + y * y);
            if let Some(offset) = offsets
                .into_iter()
                .map(|(x, y)| Point::new(x as f32, y as f32) * 200.0)
                .find(|&offset| {
                    proposed.iter().all(|candidate| {
                        self.db.current().items.iter().all(|other| {
                            let dist = candidate.at + offset - other.at;
                            dist.x.abs() >= 165.0 || dist.y.abs() >= 190.0
                        })
                    })
                })
            {
                for p in &mut proposed {
                    p.at = p.at + offset;
                }
            }
        }
        proposed
    }

    pub fn add_selected(&mut self, size: Point, pointer: Option<Point>) {
        if !self.on_shelf() || self.db.active == 0 {
            return;
        }
        let added = self.preview(size, pointer);
        let camera = self.camera(size);
        // An oversized first drop can put entire rows offscreen on a blank board.
        // Preserve deliberate pointer placement on an already arranged canvas.
        let fit = (pointer.is_none() || (added.len() > 1 && self.db.current().items.is_empty()))
            && added.iter().any(|p| {
                let at = camera.screen(p.at, size);
                let e = extent(self.db.item(&p.key).category) * camera.zoom;
                at.x < e.x || at.x > size.x - e.x || at.y < e.y || at.y > size.y - e.y
            });
        self.change(|db| {
            let collection = db.current_mut();
            collection.items.extend(added);
            collection.view = (!fit).then_some(camera);
        });
        self.gesture = None;
        self.anchor = None;
    }

    pub fn zoom(&mut self, factor: f32, pos: Point, size: Point, tx: &mut Tx) {
        if self.gesture.is_some() {
            return;
        }
        let mut cam = self.camera(size);
        cam.zoom_to(cam.zoom * factor, pos, size);
        self.set_view(Some(cam), tx);
    }

    pub fn wheel(&mut self, ev: WheelEvent, size: Point, tx: &mut Tx) -> bool {
        if self.gesture.is_some() || (ev.dx == 0.0 && ev.dy == 0.0) {
            return true;
        }
        let mut cam = self.camera(size);
        if ev.mods.ctrl
            || ev.mods.cmd
            || (!ev.precise && !ev.touch && !ev.mods.shift && ev.dy != 0.0)
        {
            let factor = ev
                .ticks
                .map_or_else(|| (ev.dy * 0.005).exp(), |t| 1.18_f32.powf(t));
            cam.zoom_to(cam.zoom * factor, Point::new(ev.x, ev.y), size);
        } else {
            cam.center = cam.center - Point::new(ev.dx, ev.dy) * (1.0 / cam.zoom);
        }
        self.set_view(Some(cam), tx);
        true
    }

    pub fn keyboard(&mut self, ev: &KeyEvent, tx: &mut Tx, size: Point) -> bool {
        if self.dialog.is_some() || self.menu.is_some() || tx.text_focused() {
            return false;
        }
        if self.gesture.is_some() {
            return false;
        }
        let step = if ev.mods.shift { 10.0 } else { 1.0 };
        match &ev.key {
            Key::Text(c) if c == " " && !tx.focus_visible() => self.hand = true,
            Key::Command('n') => self.open_dialog(Dialog::New, tx),
            Key::Command('z') => self.history(ev.mods.shift),
            Key::Command('a') => {
                self.selection = if self.on_shelf() {
                    self.db
                        .available()
                        .iter()
                        .map(|i| Object::Item(i.key.clone()))
                        .collect()
                } else {
                    self.db
                        .current()
                        .items
                        .iter()
                        .map(Placement::object)
                        .collect()
                };
            }
            Key::Command('0') => self.set_view(None, tx),
            Key::Command('1') => self.zoom(1.0 / self.camera(size).zoom, size * 0.5, size, tx),
            Key::Command('=' | '+') => self.zoom(1.2, size * 0.5, size, tx),
            Key::Command('-') => self.zoom(1.0 / 1.2, size * 0.5, size, tx),
            Key::Delete | Key::Backspace => self.remove_selected(size),
            Key::Escape => self.clear_selection(),
            Key::Enter if self.on_shelf() => self.add_selected(size, None),
            Key::Enter if self.selection.len() == 1 && !self.can_ungroup() => {
                if let Some(p) = self
                    .db
                    .current()
                    .items
                    .iter()
                    .find(|p| self.selection.contains(&p.object()))
                {
                    self.open_dialog(Dialog::Edit(p.key.clone()), tx);
                }
            }
            Key::Left | Key::Right | Key::Up | Key::Down
                if !self.selection.is_empty() && !self.on_shelf() =>
            {
                let delta = match ev.key {
                    Key::Left => Point::new(-step, 0.0),
                    Key::Right => Point::new(step, 0.0),
                    Key::Up => Point::new(0.0, -step),
                    _ => Point::new(0.0, step),
                };
                self.move_selected(delta, size);
            }
            _ => return false,
        }
        true
    }
}
