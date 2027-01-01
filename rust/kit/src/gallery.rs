//! Folders and the newest pictures of a place on the card, and a cursor that walks over both.
use crate::{unix, K};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    pub at: i64,
    pub size: u64,
}
#[derive(Clone, Debug)]
pub struct Folder {
    pub path: PathBuf,
    pub name: String,
    /// Newest first; from its own folders too.
    pub items: Vec<Item>,
}
#[derive(Default)]
pub struct Gallery {
    pub folders: Vec<Folder>,
    pub items: Vec<Item>, // everything, newest first
    pub at: usize,        // folders first, then the items
    top: usize,           // the first row shown
}

fn walk(dir: &Path, exts: &[&str], deep: u8, out: &mut Vec<Item>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name();
        let n = n.to_string_lossy();
        if n.starts_with('.') {
            continue;
        }
        let Ok(m) = std::fs::metadata(e.path()) else { continue };
        if m.is_dir() {
            if deep > 0 {
                walk(&e.path(), exts, deep - 1, out);
            }
        } else if n.rsplit_once('.').is_some_and(|(_, x)| exts.contains(&x.to_lowercase().as_str())) {
            out.push(Item { path: e.path(), at: m.modified().map_or(0, unix), size: m.len() });
        }
    }
}
fn newest(v: &mut [Item]) {
    v.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| b.path.cmp(&a.path)));
}

impl Gallery {
    /// All of `root` and of `more`: folders outside it, shown among its own; two of one name are one on the screen.
    pub fn read(root: &Path, more: &[PathBuf], exts: &[&str], name: impl Fn(&str) -> String) -> Gallery {
        let mut g = Gallery::default();
        walk(root, exts, 0, &mut g.items);
        let own = std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
        for path in own.chain(more.iter().cloned()) {
            let n = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if n.starts_with('.') {
                continue;
            }
            let mut items = Vec::new();
            walk(&path, exts, 4, &mut items);
            if items.is_empty() {
                continue;
            }
            g.items.extend(items.iter().cloned());
            let name = name(&n);
            match g.folders.iter_mut().find(|f| f.name == name) {
                Some(f) => f.items.extend(items),
                None => g.folders.push(Folder { path, name, items }),
            }
        }
        g.folders.iter_mut().for_each(|f| newest(&mut f.items));
        newest(&mut g.items);
        g.folders.sort_by_key(|f| -f.items[0].at);
        g
    }
    /// The same without folders.
    pub fn flat(items: Vec<Item>) -> Gallery {
        Gallery { items, ..Default::default() }
    }
    pub fn folder(&self) -> Option<&Folder> {
        self.folders.get(self.at)
    }
    pub fn item(&self) -> Option<usize> {
        self.at.checked_sub(self.folders.len()).filter(|i| *i < self.items.len())
    }
    pub fn select(&mut self, item: usize) {
        self.at = self.folders.len() + item.min(self.items.len().saturating_sub(1));
    }
    pub fn key(&mut self, k: K) {
        let (f, n) = (self.folders.len(), self.items.len());
        let all = f + n;
        if all == 0 {
            return;
        }
        let at = self.at;
        self.at = match k {
            K::Left => at.saturating_sub(1),
            K::Right => (at + 1).min(all - 1),
            // two columns over three
            K::Down if at < f => {
                if at + 2 < f {
                    at + 2
                } else if at / 2 < (f - 1) / 2 {
                    f - 1
                } else if n > 0 {
                    f + if at % 2 == 1 { 2.min(n - 1) } else { 0 }
                } else {
                    at
                }
            }
            K::Down if at + 3 < all => at + 3,
            K::Down if (at - f) / 3 < (n - 1) / 3 => all - 1,
            K::Up if at < f => at.saturating_sub(if at >= 2 { 2 } else { 0 }),
            K::Up if at - f >= 3 => at - 3,
            K::Up if f > 0 => {
                let last = (f - 1) / 2 * 2;
                if (at - f) % 3 == 2 { (last + 1).min(f - 1) } else { last }
            }
            K::R1 => (at + 9).min(all - 1),
            K::L1 => at.saturating_sub(9),
            _ => at,
        };
    }
    /// What is on the screen: (index, x, y) of folders and of items. From y 86 to 690.
    pub fn layout(&mut self) -> (Vec<(usize, i32, i32)>, Vec<(usize, i32, i32)>) {
        let (f, n) = (self.folders.len(), self.items.len());
        self.at = self.at.min((f + n).saturating_sub(1));
        let fr = f.div_ceil(2);
        let rows = fr + n.div_ceil(3);
        // without folders on the screen four rows of pictures fit
        let y0 = |top: usize| if top < fr { 86 } else { 74 };
        let h = |top: usize, r: usize| if r < fr { 134 } else if top < fr { 156 } else { 154 };
        let cur = if self.at < f { self.at / 2 } else { fr + (self.at - f) / 3 };
        let bottom = |top: usize, r: usize| y0(top) + (top..=r).map(|i| h(top, i)).sum::<i32>() - if r < fr { 14 } else { 10 };
        self.top = self.top.min(cur);
        while bottom(self.top, cur) > 690 {
            self.top += 1;
        }
        while self.top > 0 && bottom(self.top - 1, rows - 1) <= 690 {
            self.top -= 1;
        }
        let (mut a, mut b, mut y) = (Vec::new(), Vec::new(), y0(self.top));
        for r in self.top..rows {
            if bottom(self.top, r) > 690 {
                break;
            }
            if r < fr {
                a.extend((r * 2..f.min(r * 2 + 2)).map(|i| (i, 48 + 472 * (i % 2) as i32, y)));
            } else {
                let r = r - fr;
                b.extend((r * 3..n.min(r * 3 + 3)).map(|i| (i, 48 + 313 * (i % 3) as i32, y)));
            }
            y += h(self.top, r);
        }
        (a, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn g(f: usize, n: usize) -> Gallery {
        let it = Item { path: "x".into(), at: 0, size: 0 };
        let fo = Folder { path: "f".into(), name: "f".into(), items: vec![it.clone()] };
        Gallery { folders: vec![fo; f], items: vec![it; n], ..Default::default() }
    }
    #[test]
    fn first_screen_is_folders_and_nine() {
        let (a, b) = g(2, 30).layout();
        assert_eq!((a.len(), b.len(), b[8]), (2, 9, (8, 48 + 626, 220 + 312)));
    }
    #[test]
    fn every_key_stays_inside() {
        for f in 0..6 {
            for n in 0..14 {
                for start in 0..(f + n).max(1) {
                    for k in [K::Up, K::Down, K::Left, K::Right, K::L1, K::R1] {
                        let mut x = g(f, n);
                        x.at = start;
                        x.key(k);
                        assert!(x.at < (f + n).max(1), "{f} {n} {start} {k:?}");
                        let (a, b) = x.layout();
                        let seen = a.iter().any(|v| v.0 == x.at) || b.iter().any(|v| v.0 + f == x.at);
                        assert!(seen || f + n == 0, "not shown: {f} {n} {start} {k:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn down_reaches_the_end() {
        let mut x = g(3, 11);
        for _ in 0..8 {
            x.key(K::Down);
        }
        assert_eq!(x.at, 12);
    }
}

#[cfg(test)]
mod more_folders {
    use super::*;
    #[test]
    fn two_folders_of_one_name_are_one() {
        let d = std::env::temp_dir().join(format!("kit-gallery-{}", std::process::id()));
        for f in ["Images/Screenshots/a.png", "Images/Trip/b.png", "Screenshots/c.png", "Screenshots/.d.png"] {
            std::fs::create_dir_all(d.join(f).parent().unwrap()).unwrap();
            std::fs::write(d.join(f), "x").unwrap();
        }
        let g = Gallery::read(&d.join("Images"), &[d.join("Screenshots"), d.join("None")], &["png"], str::to_string);
        let mut v: Vec<_> = g.folders.iter().map(|f| (f.name.as_str(), f.items.len())).collect();
        v.sort();
        assert_eq!((v, g.items.len()), (vec![("Screenshots", 2), ("Trip", 1)], 3));
        let _ = std::fs::remove_dir_all(&d);
    }
}
