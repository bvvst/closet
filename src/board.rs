use crate::model::{Category, Closet, Placement};
use serde::{Deserialize, Serialize};
use std::ops::{Add, Mul, Sub};

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn valid(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
    pub fn moved(self) -> bool {
        self.x.hypot(self.y) >= 4.0
    }
}

impl Add for Point {
    type Output = Self;
    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}
impl Sub for Point {
    type Output = Self;
    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}
impl Mul<f32> for Point {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub center: Point,
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            center: Point::default(),
            zoom: 1.0,
        }
    }
}

impl Camera {
    pub fn fit(db: &Closet, size: Point) -> Self {
        let Some(first) = db.current().items.first() else {
            return Self::default();
        };
        let mut min = first.at;
        let mut max = first.at;
        for p in &db.current().items {
            let extent = extent(db.item(&p.key).category);
            min.x = min.x.min(p.at.x - extent.x);
            min.y = min.y.min(p.at.y - extent.y);
            max.x = max.x.max(p.at.x + extent.x);
            max.y = max.y.max(p.at.y + extent.y);
        }
        let bounds = max - min;
        let zoom = ((size.x - 96.0) / bounds.x).min((size.y - 80.0) / bounds.y);
        Self {
            center: (min + max) * 0.5,
            zoom: zoom.clamp(0.01, 1.6),
        }
    }

    pub fn screen(self, at: Point, size: Point) -> Point {
        size * 0.5 + (at - self.center) * self.zoom
    }

    pub fn world(self, screen: Point, size: Point) -> Point {
        self.center + (screen - size * 0.5) * (1.0 / self.zoom)
    }

    pub fn zoom_to(&mut self, scale: f32, anchor: Point, size: Point) {
        let before = self.world(anchor, size);
        self.zoom = scale.clamp(0.05, 5.0);
        self.center = self.center + (before - self.world(anchor, size));
    }
}

pub fn side(category: Category) -> f32 {
    if category == Category::Bottom {
        208.0
    } else {
        174.0
    }
}

// Half of the occupied area. Pants have substantially more transparent padding on the sides.
pub fn extent(category: Category) -> Point {
    let half = side(category) * 0.46;
    Point::new(
        if category == Category::Bottom {
            half * 0.54
        } else {
            half
        },
        half,
    )
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub left: f32,
    pub right: f32,
    pub size: Point,
}

impl Layout {
    pub fn new(window: (f32, f32)) -> Self {
        let (w, h) = window;
        let left = (w * 0.16).round().clamp(156.0, 208.0);
        let right = (w * 0.2).round().clamp(195.0, 260.0);
        Self {
            left,
            right,
            size: Point::new((w - left - right).max(1.0), h),
        }
    }

    pub fn local(self, [x, y]: [f32; 2]) -> Point {
        Point::new(x - self.left, y)
    }

    pub fn inside(self, p: Point) -> bool {
        p.x >= 0.0 && p.x < self.size.x && p.y >= 0.0 && p.y < self.size.y
    }

    pub fn window(self) -> Point {
        Point::new(self.size.x + self.left + self.right, self.size.y)
    }
}

pub fn arrange(keys: &[String], center: Point, viewport: Point) -> Vec<Placement> {
    let count = keys.len();
    if count == 0 {
        return Vec::new();
    }
    let aspect = (viewport.x / viewport.y).clamp(0.5, 2.0);
    let columns = ((count as f32 * aspect).sqrt().round() as usize).clamp(1, count);
    let rows = count.div_ceil(columns);
    keys.iter()
        .enumerate()
        .map(|(i, key)| {
            let line = i / columns;
            let across = columns.min(count - line * columns);
            let offset = Point::new(
                (i % columns) as f32 - (across - 1) as f32 * 0.5,
                line as f32 - (rows - 1) as f32 * 0.5,
            );
            Placement::single(key.clone(), center + offset * 200.0)
        })
        .collect()
}
