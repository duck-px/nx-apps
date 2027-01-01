//! "Фото": folders on top, the newest pictures under them. A open, X delete, START one after another,
//! Y turns the picture, A in the picture makes it larger.
use kit::*;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const EXTS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
const SHOW: Duration = Duration::from_secs(4);

struct Look {
    at: usize,
    turn: u8,
    zoom: bool,
    pan: (i32, i32),
    show: Option<Instant>, // one after another since
    bars: bool,
    big: Option<(usize, u8, Arc<Img>)>, // the picture in its own size, for the zoom
}
struct Photos {
    root: PathBuf,
    main: Gallery,
    folder: Option<(String, Gallery)>,
    look: Option<Look>,
    ask: Option<(Menu, PathBuf)>,
    load: Loader,
}

fn ru(n: &str) -> String {
    match n {
        "Screenshots" => "Скриншоты",
        "Wallpapers" => "Обои",
        "Camera" | "DCIM" => "Камера",
        n => n,
    }
    .into()
}
/// The console's own screenshots are in Images/Screenshots, those made in a game's menu in Screenshots.
fn read(root: &Path) -> Gallery {
    Gallery::read(root, &[card().join("Screenshots")], &EXTS, ru)
}
fn shots(n: usize) -> String {
    count(n as u64, "снимок", "снимка", "снимков")
}

impl Photos {
    fn new(_g: &mut G) -> Photos {
        let root = card().join("Images");
        Photos { main: read(&root), root, folder: None, look: None, ask: None, load: Loader::new() }
    }
    fn gal(&mut self) -> &mut Gallery {
        self.folder.as_mut().map_or(&mut self.main, |f| &mut f.1)
    }
    fn open(&mut self, at: usize) {
        self.look = Some(Look { at, turn: 0, zoom: false, pan: (0, 0), show: None, bars: true, big: None });
    }
    fn step(&mut self, by: isize) {
        let n = self.gal().items.len();
        if let Some(l) = &mut self.look {
            l.at = (l.at as isize + by).rem_euclid(n as isize) as usize;
            (l.turn, l.zoom, l.big) = (0, false, None);
        }
    }
    fn delete(&mut self, p: &Path) {
        if std::fs::remove_file(p).is_err() && p.exists() {
            self.ask = Some((Menu::new("Снимок не удаляется: карта защищена от записи", &["Понятно"]), PathBuf::new()));
            return;
        }
        self.load.forget(p);
        let at = self.main.at;
        self.main = read(&self.root);
        self.main.at = at;
        if let Some((n, g)) = &mut self.folder {
            g.items.retain(|i| i.path != p);
            if g.items.is_empty() {
                self.folder = None;
            } else {
                let _ = n;
            }
        }
        let n = self.gal().items.len();
        if n == 0 {
            self.look = None;
        } else if let Some(l) = &mut self.look {
            (l.at, l.turn, l.zoom, l.big) = (l.at.min(n - 1), 0, false, None);
        }
    }
    fn ask(&mut self, p: PathBuf) {
        self.ask = Some((Menu::new("Удалить этот снимок?", &["Нет", "Да, удалить"]), p));
    }
    fn key_look(&mut self, k: K) {
        let at = self.look.as_ref().unwrap().at;
        let path = self.gal().items[at].path.clone();
        let l = self.look.as_mut().unwrap();
        l.show = None;
        if l.zoom {
            match k {
                K::Left => l.pan.0 -= 160,
                K::Right => l.pan.0 += 160,
                K::Up => l.pan.1 -= 160,
                K::Down => l.pan.1 += 160,
                K::A | K::B => l.zoom = false,
                _ => {}
            }
            return;
        }
        match k {
            K::Left | K::L1 => self.step(-1),
            K::Right | K::R1 => self.step(1),
            K::X => self.ask(path),
            K::Y => l.turn = (l.turn + 1) % 4,
            K::Start => {
                (l.show, l.bars) = (Some(Instant::now()), false);
                stay_awake(true);
                return;
            }
            K::Select | K::Up | K::Down => l.bars = !l.bars,
            K::A => {
                if l.big.as_ref().map(|b| (b.0, b.1)) != Some((l.at, l.turn)) {
                    l.big = Img::open(&path).map(|i| {
                        // small ones twice as large as on the screen, others in their own size
                        let i = i.turned(l.turn);
                        let k = (2048. / i.w as f32).min(1536. / i.h as f32);
                        let i = if k > 1. { i.inside(2048, 1536, 16.) } else { i };
                        (l.at, l.turn, Arc::new(i))
                    });
                }
                if let Some((_, _, b)) = &l.big {
                    l.pan = (b.w as i32 / 2 - 512, b.h as i32 / 2 - 384);
                    l.zoom = true;
                }
            }
            K::B => {
                let at = l.at;
                self.look = None;
                self.gal().select(at);
            }
            _ => {}
        }
        stay_awake(false);
    }
    fn draw_look(&mut self, g: &mut G) {
        let l = self.look.as_mut().unwrap();
        let items = &self.folder.as_ref().map_or(&self.main, |f| &f.1).items;
        let it = &items[l.at];
        g.clear(0);
        if let (true, Some((_, _, b))) = (l.zoom, &l.big) {
            let lim = |v: i32, size: usize, room: i32| v.clamp(0, (size as i32 - room).max(0));
            l.pan = (lim(l.pan.0, b.w, 1024), lim(l.pan.1, b.h, 768));
            let (x, y) = (((1024 - b.w as i32) / 2).max(0) - l.pan.0, ((768 - b.h as i32) / 2).max(0) - l.pan.1);
            return g.img(b, x, y);
        }
        let (w, h) = if l.turn % 2 == 1 { (H, W) } else { (W, H) };
        match self.load.get(&it.path, w, h, Fit::Zoom) {
            Some(Some(i)) => {
                let t;
                let i = if l.turn > 0 {
                    t = i.turned(l.turn);
                    &t
                } else {
                    &*i
                };
                g.img(i, (W as i32 - i.w as i32) / 2, (H as i32 - i.h as i32) / 2);
            }
            Some(None) => {
                g.text(28, "Снимок не открывается: файл повреждён", 512., 384., rgb(0xC9C5BB), Al::C);
            }
            None => {}
        }
        // the neighbours are ready before they are asked for
        for d in [items.len() - 1, 1] {
            let _ = self.load.get(&items[(l.at + d) % items.len()].path, W, H, Fit::Zoom);
        }
        if l.bars {
            let (n, all, at) = (l.at + 1, items.len(), it.at);
            g.dark(|g| {
                g.veil();
                g.head(&when(at), &format!("{n} из{NB}{all}"));
                g.foot(&[("b", "Назад")], &[("x", "Удалить"), ("y", "Повернуть"), ("start", "Показ подряд"), ("a", "Крупнее")]);
            });
        }
    }
}

impl App for Photos {
    fn key(&mut self, g: &mut G, k: K) {
        if let Some((m, p)) = &mut self.ask {
            if let Some(r) = m.key(k) {
                let p = std::mem::take(p);
                self.ask = None;
                if r == Some(1) {
                    self.delete(&p);
                }
            }
            return;
        }
        if self.look.is_some() {
            return self.key_look(k);
        }
        let gal = self.gal();
        match k {
            K::A => {
                if let Some(f) = gal.folder().cloned() {
                    self.folder = Some((f.name, Gallery::flat(f.items)));
                } else if let Some(i) = gal.item() {
                    self.open(i);
                }
            }
            K::X => {
                if let Some(i) = gal.item() {
                    let p = gal.items[i].path.clone();
                    self.ask(p);
                }
            }
            K::Start if !gal.items.is_empty() => {
                let at = gal.item().unwrap_or(0);
                self.open(at);
                self.key_look(K::Start);
            }
            K::B => {
                if self.folder.take().is_none() {
                    g.quit = true;
                }
            }
            k => gal.key(k),
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let new = self.load.poll();
        if let Some(l) = &mut self.look {
            if l.show.is_some_and(|t| t.elapsed() >= SHOW) {
                l.show = Some(Instant::now());
                self.step(1);
                return true;
            }
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        if self.look.is_some() {
            self.draw_look(g);
            if let Some((m, _)) = &self.ask {
                g.dark(|g| g.menu(m));
            }
            return;
        }
        g.glow();
        let name = self.folder.as_ref().map(|f| f.0.clone());
        let n = self.gal().items.len();
        g.head(name.as_deref().unwrap_or("Фото"), &if n > 0 { shots(n) } else { String::new() });
        if n == 0 {
            g.empty("Здесь пока пусто", "Снимок экрана: включите снимки в Настройках. Свои картинки кладите на карту, в папку Images.");
            return g.foot(&[("b", "Выйти")], &[]);
        }
        let gal = self.folder.as_mut().map_or(&mut self.main, |f| &mut f.1);
        let (fs, is) = gal.layout();
        let at = gal.at;
        for (i, x, y) in fs {
            let f = &gal.folders[i];
            let pics: Vec<Option<Arc<Img>>> = f
                .items
                .iter()
                .take(3)
                .map(|p| self.load.get(&p.path, 140, 104, Fit::Cover).flatten())
                .collect();
            g.folder(x, y, &pics, &f.name, &shots(f.items.len()), i == at);
        }
        let base = gal.folders.len();
        for (i, x, y) in is {
            let p = self.load.get(&gal.items[i].path, 301, 144, Fit::Cover).flatten();
            g.cell(x, y, p.as_deref(), "", base + i == at);
        }
        let back = [("b", if self.folder.is_some() { "Назад" } else { "Выйти" })];
        if at < base {
            g.foot(&back, &[("start", "Показ подряд"), ("a", "Открыть")]);
        } else {
            g.foot(&back, &[("start", "Показ подряд"), ("x", "Удалить"), ("a", "Открыть")]);
        }
        if let Some((m, _)) = &self.ask {
            g.menu(m);
        }
    }
}

app!(Photos::new);
