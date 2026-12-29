use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

use crate::board::{Camera, Point};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Outerwear,
    Top,
    Bottom,
}

impl Category {
    pub const ALL: [Self; 3] = [Self::Outerwear, Self::Top, Self::Bottom];

    pub fn section(self) -> &'static str {
        match self {
            Self::Outerwear => "Jackets",
            Self::Top => "Tops",
            Self::Bottom => "Bottoms",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Outerwear => "Outerwear",
            Self::Top => "Top",
            Self::Bottom => "Bottom",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub key: String,
    pub image: String,
    pub category: Category,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub key: String,
    // Original placements need only a garment key. Dragged outfits reuse the
    // same garment photos with independent positions, even after ungrouping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copy: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outfit: Option<u64>,
    #[serde(flatten)]
    pub at: Point,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Object {
    Item(String),
    Copy(u64),
    Outfit(u64),
}

pub type Selection = BTreeSet<Object>;

impl Placement {
    pub fn single(key: String, at: Point) -> Self {
        Self {
            key,
            at,
            copy: None,
            outfit: None,
        }
    }

    pub fn object(&self) -> Object {
        match (self.outfit, self.copy) {
            (Some(id), _) => Object::Outfit(id),
            (_, Some(id)) => Object::Copy(id),
            _ => Object::Item(self.key.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Collection {
    pub name: String,
    pub items: Vec<Placement>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<Camera>,
}

impl Collection {
    pub fn new(name: String) -> Self {
        Self {
            name,
            items: Vec::new(),
            view: None,
        }
    }

    pub fn contains(&self, key: &str) -> bool {
        self.items.iter().any(|p| p.key == key)
    }

    pub fn garment_count(&self) -> usize {
        self.items
            .iter()
            .map(|p| &p.key)
            .collect::<HashSet<_>>()
            .len()
    }

    pub fn next_id(&self) -> u64 {
        self.items
            .iter()
            .flat_map(|p| [p.copy, p.outfit])
            .flatten()
            .max()
            .unwrap_or(0)
            + 1
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Closet {
    pub items: Vec<Item>,
    pub collections: Vec<Collection>,
    #[serde(default)]
    pub active: usize,
}

impl Closet {
    pub fn current(&self) -> &Collection {
        &self.collections[self.active]
    }

    pub fn current_mut(&mut self) -> &mut Collection {
        &mut self.collections[self.active]
    }

    pub fn item(&self, key: &str) -> &Item {
        self.items
            .iter()
            .find(|i| i.key == key)
            .expect("validated item key")
    }

    pub fn available(&self) -> Vec<&Item> {
        Category::ALL
            .into_iter()
            .flat_map(|category| {
                self.items
                    .iter()
                    .filter(move |i| i.category == category && !self.current().contains(&i.key))
            })
            .collect()
    }

    pub fn replace_item(&mut self, old: &str, item: Item) {
        if old != item.key {
            for collection in &mut self.collections {
                for p in &mut collection.items {
                    if p.key == old {
                        p.key.clone_from(&item.key);
                    }
                }
            }
        }
        *self.items.iter_mut().find(|i| i.key == old).unwrap() = item;
    }

    pub fn remove(&mut self, selected: &Selection) {
        let all = self.active == 0;
        let collection = self.current_mut();
        collection.items.retain_mut(|p| {
            if !selected.contains(&p.object()) {
                return true;
            }
            if all && p.copy.is_none() {
                p.outfit = None;
                return true;
            }
            false
        });
        if collection.items.is_empty() {
            collection.view = None;
        }
    }

    // Keep hand-edited catalogs usable. New items join All without disturbing existing positions.
    fn validate(&mut self) -> Result<()> {
        let mut keys = HashSet::new();
        for i in &self.items {
            ensure!(
                !i.key.trim().is_empty() && keys.insert(i.key.as_str()),
                "Invalid or duplicate key {:?}",
                i.key
            );
            ensure!(
                Path::new(&i.image)
                    .file_name()
                    .is_some_and(|n| n == i.image.as_str()),
                "Invalid image filename {:?}",
                i.image
            );
        }
        ensure!(
            self.collections.first().is_some_and(|c| c.name == "All"),
            "Missing All collection"
        );
        ensure!(
            self.active < self.collections.len(),
            "Unknown active collection"
        );
        let mut names = HashSet::new();
        for c in &self.collections {
            ensure!(
                !c.name.trim().is_empty() && names.insert(c.name.to_lowercase()),
                "Invalid or duplicate collection {:?}",
                c.name
            );
            let mut seen = HashSet::new();
            let mut copies = HashSet::new();
            for p in &c.items {
                let unique = match p.copy {
                    Some(id) => copies.insert(id),
                    None => seen.insert(&p.key),
                };
                ensure!(
                    keys.contains(p.key.as_str()) && unique,
                    "Unknown or duplicate item {:?} in {:?}",
                    p.key,
                    c.name
                );
                ensure!(p.at.valid(), "Invalid position for {:?}", p.key);
            }
            if let Some(v) = c.view {
                ensure!(
                    v.center.valid() && v.zoom.is_finite() && v.zoom > 0.0,
                    "Invalid view for {:?}",
                    c.name
                );
            }
        }

        let all = &mut self.collections[0];
        let start_y = all
            .items
            .iter()
            .map(|p| p.at.y)
            .reduce(f32::max)
            .unwrap_or(-200.0)
            + 200.0;
        let mut n = 0;
        for item in &self.items {
            if !all
                .items
                .iter()
                .any(|p| p.copy.is_none() && p.key == item.key)
            {
                let at = Point::new(
                    (n % 5) as f32 * 192.0 - 384.0,
                    start_y + (n / 5) as f32 * 200.0,
                );
                all.items.push(Placement::single(item.key.clone(), at));
                all.view = None;
                n += 1;
            }
        }
        Ok(())
    }
}

pub struct Store {
    path: PathBuf,
    last: Vec<u8>,
}

impl Store {
    pub fn path() -> Result<PathBuf> {
        if let Some(file) = std::env::var_os("CLOSET_FILE") {
            return Ok(fs::canonicalize(file)?);
        }
        // Same workspace for cargo run, the standalone binary and the local macOS bundle.
        let exe = std::env::current_exe()?;
        if let Some(contents) = exe.ancestors().nth(2) {
            let seed = contents.join("Resources/Wardrobe");
            if seed.join("closet.json").is_file() {
                let home = std::env::home_dir().context("Missing home directory")?;
                return Self::initialize(&seed, &home.join("Library/Application Support/Closet"));
            }
        }
        for dir in exe.ancestors().skip(1) {
            let path = dir.join("closet.json");
            if path.is_file() {
                return Ok(path);
            }
        }
        Ok(std::env::current_dir()?.join("closet.json"))
    }

    fn initialize(seed: &Path, dest: &Path) -> Result<PathBuf> {
        let path = dest.join("closet.json");
        if path.is_file() {
            return Ok(path);
        }
        let (_, db) = Self::open(seed.join("closet.json"))?;
        let images = dest.join("processed");
        fs::create_dir_all(&images)?;
        // Publish the catalog last, so interrupted installs can resume safely.
        let copy = |relative: &Path| -> Result<()> {
            let target = dest.join(relative);
            if !target.is_file() {
                let tmp = tempfile::NamedTempFile::new_in(dest)?;
                fs::copy(seed.join(relative), tmp.path())?;
                if let Err(err) = tmp.persist_noclobber(&target) {
                    ensure!(target.is_file(), "Installing {}: {err}", target.display());
                }
            }
            Ok(())
        };
        for item in db.items {
            copy(&Path::new("processed").join(item.image))?;
        }
        copy(Path::new("closet.json"))?;
        Ok(path)
    }

    pub fn open(path: PathBuf) -> Result<(Self, Closet)> {
        let last = fs::read(&path).with_context(|| format!("Opening {}", path.display()))?;
        let mut db: Closet = serde_json::from_slice(&last)?;
        db.validate()?;
        Ok((Self { path, last }, db))
    }

    pub fn images(&self) -> PathBuf {
        self.path.parent().unwrap().join("processed")
    }

    pub fn save(&mut self, db: &Closet) -> Result<()> {
        let mut bytes = serde_json::to_vec_pretty(db)?;
        bytes.push(b'\n');
        if bytes == self.last {
            return Ok(());
        }
        ensure!(
            fs::read(&self.path)? == self.last,
            "closet.json changed on disk"
        );
        let mut temp = tempfile::Builder::new()
            .prefix(".closet-")
            .suffix(".tmp")
            .tempfile_in(self.path.parent().unwrap())?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(&self.path)?;
        self.last = bytes;
        Ok(())
    }
}

#[test]
fn installed_wardrobe_survives_relaunch() -> Result<()> {
    let root = tempfile::tempdir()?;
    let seed = root.path().join("seed");
    let dest = root.path().join("user");
    fs::create_dir_all(seed.join("processed"))?;
    fs::write(
        seed.join("closet.json"),
        r#"{"items":[{"key":"a","category":"top","image":"a.webp"}],"collections":[{"name":"All","items":[]}]}"#,
    )?;
    assert!(Store::initialize(&seed, &dest).is_err());
    assert!(!dest.join("closet.json").exists());
    fs::write(seed.join("processed/a.webp"), b"photo")?;
    let path = Store::initialize(&seed, &dest)?;
    assert_eq!(fs::read(dest.join("processed/a.webp"))?, b"photo");
    let (mut store, mut db) = Store::open(path)?;
    db.items[0].note = "edited".into();
    store.save(&db)?;
    let (_, reopened) = Store::open(Store::initialize(&seed, &dest)?)?;
    assert_eq!(reopened, db);
    Ok(())
}
