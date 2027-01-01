//! "База читов": takes the cheats of the games on the card from libretro-database.
mod base;
use base::*;
use kit::*;
use roms::{dir_of, Game};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use tune::net::Miss;

struct Item {
    game: Game,
    hit: Option<Hit>,
    count: u32, // cheats on the card
}
enum Msg {
    Start(usize),
    End(usize, Result<(PathBuf, u32), Bad>),
}
#[derive(Clone, Copy, PartialEq)]
enum Bad {
    None, // not in the base any more
    Net,
    Card,
}
struct Work {
    rx: Receiver<Msg>,
    stop: Arc<AtomicBool>,
    all: usize,
    done: usize,
    bad: usize,
    row: usize, // failures one after another
    now: String,
}
struct Cheats {
    base: Arc<Base>,
    items: Vec<Item>,
    l: List,
    work: Option<Work>,
    fail: Option<Bad>,
    ask: Option<Menu>,
    toast: String,

}

fn manifest() -> PathBuf {
    shared().join("xtras/cheatdb.manifest")
}
/// The files this program has brought; hand-made ones are not there.
fn brought() -> BTreeSet<PathBuf> {
    let dir = card().join("Cheats");
    let t = std::fs::read_to_string(manifest()).unwrap_or_default();
    t.lines().map(PathBuf::from).filter(|p| p.starts_with(&dir) && !p.components().any(|c| c.as_os_str() == "..")).collect()
}
fn keep(s: &BTreeSet<PathBuf>) -> bool {
    let m = manifest();
    let _ = std::fs::create_dir_all(m.parent().unwrap());
    let t: String = s.iter().map(|p| format!("{}\n", p.display())).collect();
    let new = m.with_extension("new");
    std::fs::write(&new, t).and_then(|_| std::fs::rename(&new, &m)).is_ok()
}
/// Older versions put the files where the emulator of today does not look (Cheats/MGBA instead of Cheats/GBA).
fn move_old() {
    let old = brought();
    let mut now = BTreeSet::new();
    for p in &old {
        let tag = p.parent().and_then(Path::file_name).unwrap_or_default().to_string_lossy().into_owned();
        let to = dir_of(&tag, Path::new("x"));
        let mut q = p.clone();
        if to != tag && p.is_file() {
            let d = card().join("Cheats").join(to);
            let n = d.join(p.file_name().unwrap_or_default());
            if !n.exists() && std::fs::create_dir_all(&d).is_ok() && std::fs::rename(p, &n).is_ok() {
                q = n;
                let _ = std::fs::remove_dir(p.parent().unwrap());
            }
        }
        now.insert(q);
    }
    if now != old {
        keep(&now);
    }
}
fn fetch(base: &Base, hit: &Hit, to: &Path, stop: &AtomicBool) -> Result<(PathBuf, u32), Bad> {
    let one = |at: &str| {
        let root = std::env::var("NX_CHEATS_URL").unwrap_or_else(|_| "https://raw.githubusercontent.com/libretro/libretro-database".into());
        tune::net::fetch(&format!("{root}/{at}/cht/{}/{}", tune::net::escape(hit.folder), tune::net::escape(&hit.file)), 4 << 20)
    };
    // the newest one; a file renamed since then is still in the state the list was made from
    let b = match one("master") {
        Err(Miss::Gone) if !stop.load(Relaxed) => one(&base.commit),
        r => r,
    };
    let b = b.map_err(|m| if m == Miss::Gone { Bad::None } else { Bad::Net })?;
    if cheats(&b) == 0 {
        return Err(Bad::None);
    }
    let new = to.with_extension("new");
    let ok = std::fs::create_dir_all(to.parent().unwrap()).and_then(|_| std::fs::write(&new, &b)).and_then(|_| std::fs::rename(&new, to));
    if ok.is_err() {
        let _ = std::fs::remove_file(&new);
        return Err(Bad::Card);
    }
    Ok((to.into(), cheats(&b)))
}

impl Cheats {
    fn new(_g: &mut G) -> Cheats {
        move_old();
        let mut c = Cheats {
            base: Arc::new(Base::read(include_str!("../cheats.idx"))),
            items: vec![],
            l: List::default(),
            work: None,
            fail: None,
            ask: None,
            toast: String::new(),

        };
        c.scan();
        c
    }
    fn scan(&mut self) {
        let look = |game: Game| {
            let hit = self.base.find(&game);
            let count = have(&game, hit.as_ref()).and_then(|p| std::fs::read(p).ok()).map_or(0, |b| cheats(&b));
            Item { game, hit, count }
        };
        self.items = roms::all().into_iter().filter(|g| Base::knows(&g.tag, &g.path)).map(look).collect();
        self.sort();
    }
    /// Those with cheats first, by name.
    fn sort(&mut self) {
        self.items.sort_by_key(|i| (i.count == 0, i.hit.is_none())); // stable: the names stay in order
    }
    fn with(&self) -> usize {
        self.items.iter().filter(|i| i.count > 0).count()
    }
    /// What can still be taken; when all of it is here, everything once more: the base may have become newer.
    fn todo(&self) -> (Vec<usize>, bool) {
        let v: Vec<usize> = (0..self.items.len()).filter(|i| self.items[*i].count == 0 && self.items[*i].hit.is_some()).collect();
        if !v.is_empty() {
            return (v, true);
        }
        let mine = brought();
        let again = |i: &usize| {
            let x = &self.items[*i];
            x.hit.is_some() && have(&x.game, x.hit.as_ref()).is_some_and(|p| mine.contains(&p))
        };
        ((0..self.items.len()).filter(again).collect(), false)
    }
    fn begin(&mut self) {
        self.fail = None;
        let (todo, new) = self.todo();
        if todo.is_empty() {
            return;
        }
        let jobs: Vec<(usize, Hit, PathBuf)> = todo
            .iter()
            .map(|&i| {
                let x = &self.items[i];
                let hit = x.hit.clone().unwrap();
                let to = if new { place(&x.game) } else { have(&x.game, Some(&hit)).unwrap_or_else(|| place(&x.game)) };
                (i, hit, to)
            })
            .collect();
        let all = jobs.len();
        let (jobs, next, stop, base) = (Arc::new(jobs), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)), self.base.clone());
        let (tx, rx) = channel();
        for _ in 0..4 {
            let (jobs, next, stop, base, tx) = (jobs.clone(), next.clone(), stop.clone(), base.clone(), tx.clone());
            std::thread::spawn(move || {
                while !stop.load(Relaxed) {
                    let Some((i, hit, to)) = jobs.get(next.fetch_add(1, Relaxed)) else { return };
                    if tx.send(Msg::Start(*i)).is_err() || tx.send(Msg::End(*i, fetch(&base, hit, to, &stop))).is_err() {
                        return;
                    }
                }
            });
        }
        stay_awake(true);
        self.work = Some(Work { rx, stop, all, done: 0, bad: 0, row: 0, now: String::new() });
    }
    fn end(&mut self, why: Option<Bad>) {
        stay_awake(false);
        if let Some(w) = self.work.take() {
            w.stop.store(true, Relaxed);
            // files that were on their way are counted too
            let mut b = brought();
            for m in w.rx.iter() {
                if let Msg::End(i, Ok((p, n))) = m {
                    self.items[i].count = n;
                    b.insert(p);
                }
            }
            keep(&b);
            if why.is_none() && w.bad > 0 {
                self.toast = format!("Не скачалось: {}. Нажмите A ещё раз", count(w.bad as u64, "игра", "игры", "игр"));
            }
        }
        self.fail = why;
        self.sort();
        self.report();
    }
    fn report(&self) {
        let mut t = String::from("# Игры, для которых в базе libretro нет читов.\n# Свои можно положить в Cheats/<папка консоли>/<имя файла игры>.cht (формат RetroArch).\n");
        let mut con = "";
        let mut v: Vec<&Item> = self.items.iter().filter(|i| i.count == 0 && i.hit.is_none()).collect();
        v.sort_by_key(|i| &i.game.console);
        for i in v {
            if con != i.game.console {
                con = &i.game.console;
                t += &format!("\n[{con}]\n");
            }
            t += &format!("{}\n", i.game.path.file_name().unwrap_or_default().to_string_lossy());
        }
        let d = card().join("Отчёты");
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("Без читов.txt"), t);
    }
    fn delete(&mut self) {
        let all = brought();
        let left: BTreeSet<PathBuf> = all.iter().filter(|p| std::fs::remove_file(p).is_err() && p.exists()).cloned().collect();
        for d in all.iter().filter_map(|p| p.parent()).collect::<BTreeSet<_>>() {
            let _ = std::fs::remove_dir(d); // only an empty one goes
        }
        if left.is_empty() {
            let _ = std::fs::remove_file(manifest());
            let _ = std::fs::remove_file(shared().join("xtras/cheatdb.db_lastmod"));
        } else {
            keep(&left);
            self.fail = Some(Bad::Card);
        }
        self.scan();
        self.l = List::default();
    }
}
impl App for Cheats {
    fn key(&mut self, g: &mut G, k: K) {
        self.toast.clear();
        if let Some(m) = &mut self.ask {
            match m.key(k) {
                Some(Some(1)) => {
                    self.ask = None;
                    self.delete();
                }
                Some(_) => self.ask = None,
                None => {}
            }
            return;
        }
        if self.work.is_some() {
            if matches!(k, K::B | K::Menu) {
                self.end(None);
            }
            return;
        }
        let n = self.items.len();
        match k {
            K::B if self.fail.is_some() => self.fail = None,
            K::B | K::Menu => g.quit = true,
            K::A => self.begin(),
            _ if self.fail.is_some() => {}
            K::Up => self.l.go(-1, n),
            K::Down => self.l.go(1, n),
            K::Left | K::L1 => self.l.go(-7, n),
            K::Right | K::R1 => self.l.go(7, n),
            K::X if !brought().is_empty() => {
                self.ask = Some(Menu::new("Удалить скачанные читы? Свои файлы останутся.", &["Нет", "Да, удалить"]));
            }
            _ => {}
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let Some(w) = &mut self.work else { return false };
        let (mut new, mut why, mut got) = (false, None, vec![]);
        while let Ok(m) = w.rx.try_recv() {
            new = true;
            match m {
                Msg::Start(i) => w.now = self.items[i].game.name.clone(),
                Msg::End(i, r) => {
                    w.done += 1;
                    match r {
                        Ok((p, n)) => {
                            self.items[i].count = n;
                            got.push(p);
                            w.row = 0;
                        }
                        Err(e) => {
                            w.bad += 1;
                            w.row = if e == Bad::None { 0 } else { w.row + 1 };
                            // no network, or no room: do not try hundreds of times
                            if e == Bad::Card || w.row >= 4 || (w.row > 0 && w.bad == w.all) {
                                why = Some(e);
                            }
                        }
                    }
                }
            }
        }
        let over = w.done == w.all;
        if !got.is_empty() {
            let mut b = brought();
            b.extend(got);
            keep(&b);
        }
        if why.is_some() || over {
            self.end(why);
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let t = g.t;
        g.head("База читов", "");
        if let Some(w) = &self.work {
            g.title(&[60], &format!("{} из{NB}{}", w.done, w.all), 48., 226., 700., 1, t.tx);
            g.fit(28, &w.now, 48., 330., 900., t.mu, Al::L);
            g.bar(48., 390., 480., w.done as f32 / w.all.max(1) as f32);
            g.foot(&[("b", "Остановить")], &[]);
            return;
        }
        match self.fail {
            Some(Bad::Net) => {
                g.empty(&format!("GitHub не{NB}отвечает"), &format!("Проверьте Wi-Fi и{NB}попробуйте ещё раз. Скачанные читы работают и{NB}без{NB}сети."));
                return g.foot(&[("b", "Назад")], &[("a", "Ещё раз")]);
            }
            Some(Bad::Card) => {
                g.empty("Карта не записывается", "Проверьте, что на ней есть место и она не защищена от записи.");
                return g.foot(&[("b", "Назад")], &[("a", "Ещё раз")]);
            }
            _ => {}
        }
        if self.items.is_empty() {
            g.empty("Игр пока нет", "Положите их на карту в папку Roms и откройте программу снова.");
            return g.foot(&[("b", "Выйти")], &[]);
        }
        let n = self.with();
        let (todo, new) = self.todo();
        g.title(&[150], &n.to_string(), 44., 178., 420., 1, t.tx);
        let line = match n % 100 {
            11..=14 => "игр",
            x if x % 10 == 1 => "игра",
            x if (2..5).contains(&(x % 10)) => "игры",
            _ => "игр",
        };
        let y = g.para(28, 0., &format!("{line} с{NB}читами на{NB}карте"), 48., 346., 380., 40., 2, t.mu);
        if new {
            g.para(24, 0., &format!("В базе есть читы ещё для{NB}{}", todo.len()), 48., y + 24., 380., 34., 2, t.tx);
        } else if n > 0 {
            g.para(24, 0., &format!("В{NB}игре: MENU, затем «Читы»"), 48., y + 24., 390., 34., 2, t.mu);
        }
        let items = &self.items;
        g.rows(490., 104., 500., 72., 8, &mut self.l, items.len(), true, &mut |i| {
            let x = &items[i];
            let v = match (x.count, &x.hit) {
                (0, None) => "нет в базе".into(),
                (0, _) => "есть в базе".into(),
                (n, _) => count(n as u64, "чит", "чита", "читов"),
            };
            (x.game.name.clone(), v)
        });
        let mut r = vec![];
        if !brought().is_empty() {
            r.push(("x", "Удалить"));
        }
        let word = if new { format!("Скачать {}", todo.len()) } else { "Обновить".into() };
        if !todo.is_empty() {
            r.push(("a", word.as_str()));
        }
        g.foot(&[("b", "Выйти")], &r);
        if !self.toast.is_empty() {
            let s = self.toast.clone();
            g.toast(&s);
        }
        if let Some(m) = &self.ask {
            g.menu(m);
        }
    }
}
app!(Cheats::new);
