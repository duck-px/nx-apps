//! "Обложки": finds the boxes and screenshots of the games that have none. Called with --fetch it finds one
//! game's picture without a screen: that is "Загрузить обложку" of the launcher.
mod find;
use find::*;
use kit::*;
use roms::Game;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;

enum Msg {
    Start(usize),
    End(usize, Result<PathBuf, Bad>),
}
struct Work {
    rx: Receiver<Msg>,
    stop: Arc<AtomicBool>,
    all: usize,
    done: usize,
    found: usize,
    row: usize,
    now: usize, // the game
    pic: Option<PathBuf>,
}
struct Covers {
    games: Vec<Game>,
    have: Vec<Option<PathBuf>>,
    wall: Vec<PathBuf>, // six of them
    console: String,    // "": all
    work: Option<Work>,
    fail: Option<Bad>,
    menu: Option<(Menu, Vec<String>)>,
    toast: String,
    load: Loader,
}

fn cover(g: &Game) -> Option<PathBuf> {
    ["boxart", ""].iter().find_map(|k| roms::art(&g.path, k))
}
impl Covers {
    fn new(_g: &mut G) -> Covers {
        let mut games = roms::all();
        games.retain(|g| !known(&g.tag, &g.path).is_empty());
        let have = games.iter().map(cover).collect();
        let mut c = Covers { games, have, wall: vec![], console: String::new(), work: None, fail: None, menu: None, toast: String::new(), load: Loader::new() };
        c.hang();
        c
    }
    /// Six pictures from all over the list.
    fn hang(&mut self) {
        let v: Vec<&PathBuf> = (0..self.games.len()).filter(|i| self.here(*i)).filter_map(|i| self.have[i].as_ref()).collect();
        let n = v.len().min(6);
        self.wall = (0..n).map(|i| v[i * v.len() / n].clone()).collect();
    }
    fn here(&self, i: usize) -> bool {
        self.console.is_empty() || self.games[i].console == self.console
    }
    fn count(&self) -> (usize, Vec<usize>) {
        let v: Vec<usize> = (0..self.games.len()).filter(|i| self.here(*i)).collect();
        let none: Vec<usize> = v.iter().copied().filter(|i| self.have[*i].is_none()).collect();
        (v.len() - none.len(), none)
    }
    fn begin(&mut self) {
        self.fail = None;
        let todo = self.count().1;
        if todo.is_empty() {
            return;
        }
        let jobs: Arc<Vec<(usize, Game)>> = Arc::new(todo.iter().map(|&i| (i, self.games[i].clone())).collect());
        let (tx, rx) = channel();
        let (next, stop, shelf) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false)), Arc::new(Shelf::default()));
        for _ in 0..3 {
            let (jobs, next, stop, shelf, tx) = (jobs.clone(), next.clone(), stop.clone(), shelf.clone(), tx.clone());
            std::thread::spawn(move || {
                while !stop.load(Relaxed) {
                    let Some((i, g)) = jobs.get(next.fetch_add(1, Relaxed)) else { return };
                    if tx.send(Msg::Start(*i)).is_err() || tx.send(Msg::End(*i, find(&shelf, &g.tag, &g.path, &g.name, &|_| {}))).is_err() {
                        return;
                    }
                }
            });
        }
        stay_awake(true);
        self.work = Some(Work { rx, stop, all: jobs.len(), done: 0, found: 0, row: 0, now: todo[0], pic: None });
    }
    fn end(&mut self, why: Option<Bad>) {
        stay_awake(false);
        if let Some(w) = self.work.take() {
            w.stop.store(true, Relaxed);
            if why.is_none() {
                self.toast = match (w.found, w.done - w.found) {
                    (0, 0) => String::new(),
                    (0, _) => "Для этих игр обложек не нашлось".into(),
                    (n, 0) => format!("Нашлось: {n}"),
                    (n, m) => format!("Нашлось: {n}, не нашлось: {m}"),
                };
            }
        }
        self.fail = why;
        // also what the threads finish now
        for (h, g) in self.have.iter_mut().zip(&self.games) {
            if h.is_none() {
                *h = cover(g);
            }
        }
        self.hang();
    }
}
impl App for Covers {
    fn key(&mut self, g: &mut G, k: K) {
        self.toast.clear();
        if let Some((m, names)) = &mut self.menu {
            if let Some(r) = m.key(k) {
                if let Some(i) = r {
                    self.console = if i == 0 { String::new() } else { names[i - 1].clone() };
                }
                self.menu = None;
                self.hang();
            }
            return;
        }
        if self.work.is_some() {
            if matches!(k, K::B | K::Menu) {
                self.end(None);
            }
            return;
        }
        match k {
            K::B if self.fail.is_some() => self.fail = None,
            K::B | K::Menu => g.quit = true,
            K::A => self.begin(),
            K::X if self.fail.is_none() => {
                let mut c: Vec<String> = self.games.iter().map(|g| g.console.clone()).collect();
                c.sort_by(|a, b| natural(a, b));
                c.dedup();
                if c.len() < 2 {
                    return;
                }
                let mut items = vec!["Все консоли".to_string()];
                for n in &c {
                    let left = self.games.iter().zip(&self.have).filter(|(g, h)| g.console == *n && h.is_none()).count();
                    items.push(if left > 0 { format!("{n}, нет {left}") } else { n.clone() });
                }
                let mut m = Menu::new("Консоли", &items.iter().map(String::as_str).collect::<Vec<_>>());
                m.at = c.iter().position(|x| *x == self.console).map_or(0, |i| i + 1);
                self.menu = Some((m, c));
            }
            _ => {}
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let mut new = self.load.poll();
        let Some(w) = &mut self.work else { return new };
        let mut why = None;
        while let Ok(m) = w.rx.try_recv() {
            new = true;
            match m {
                Msg::Start(i) => w.now = i,
                Msg::End(i, r) => {
                    w.done += 1;
                    match r {
                        Ok(p) => {
                            w.found += 1;
                            w.row = 0;
                            w.pic = Some(p.clone());
                            self.have[i] = Some(p);
                        }
                        Err(Bad::None) => w.row = 0,
                        Err(e) => {
                            w.row += 1;
                            if e == Bad::Card || w.row >= 3 || w.row == w.all {
                                why = Some(e);
                            }
                        }
                    }
                }
            }
        }
        if why.is_some() || w.done == w.all {
            self.end(why);
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let t = g.t;
        g.head("Обложки", &self.console);
        if let Some(w) = &self.work {
            g.title(&[60], &format!("{} из{NB}{}", (w.done + 1).min(w.all), w.all), 48., 226., 440., 1, t.tx);
            let x = &self.games[w.now];
            g.para(28, 0., &format!("{}, {}", x.name, x.console), 48., 308., 420., 40., 2, t.mu);
            g.bar(48., 416., 380., w.done as f32 / w.all as f32);
            if let Some(Some(i)) = w.pic.as_ref().and_then(|p| self.load.get(p, 420, 470, Fit::Zoom)) {
                g.poster(&i, 540, 150, 440, 470);
            }
            return g.foot(&[("b", "Остановить")], &[]);
        }
        match self.fail {
            Some(Bad::Net) => {
                g.empty(&format!("Сервер обложек не{NB}отвечает"), &format!("Проверьте Wi-Fi и{NB}попробуйте ещё раз. Найденные обложки уже на карте."));
                return g.foot(&[("b", "Назад")], &[("a", "Ещё раз")]);
            }
            Some(_) => {
                g.empty("Карта не записывается", "Проверьте, что на ней есть место и она не защищена от записи.");
                return g.foot(&[("b", "Назад")], &[("a", "Ещё раз")]);
            }
            None => {}
        }
        if self.games.is_empty() {
            g.empty("Игр пока нет", "Положите их на карту в папку Roms и откройте программу снова.");
            return g.foot(&[("b", "Выйти")], &[]);
        }
        let (n, none) = self.count();
        g.title(&[150, 120], &n.to_string(), 44., 178., 400., 1, t.tx);
        let w = count(n as u64, "игра", "игры", "игр");
        let y = g.para(28, 0., &format!("{} с{NB}обложкой", w.split(NB).nth(1).unwrap_or("")), 48., 346., 380., 40., 1, t.mu);
        let line = if none.is_empty() { "Обложки есть у всех".to_string() } else { format!("У{NB}{} пока{NB}нет", none.len()) };
        g.text(28, &line, 48., y + 20., t.mu, Al::L);
        for (i, p) in self.wall.iter().enumerate() {
            let (x, y) = (470 + 176 * (i as i32 % 3), 124 + 262 * (i as i32 / 3));
            if let Some(Some(p)) = self.load.get(p, 160, 246, Fit::Zoom) {
                // boxes of one console have one height: they stand on a line
                g.poster(&p, x, y + (246 - p.h as i32) / 2, 160, p.h as i32);
            }
        }
        let word = format!("Найти {}", none.len());
        let mut r = vec![];
        if self.games.iter().any(|x| x.console != self.games[0].console) {
            r.push(("x", "Консоли"));
        }
        if !none.is_empty() {
            r.push(("a", word.as_str()));
        }
        g.foot(&[("b", "Выйти")], &r);
        if !self.toast.is_empty() {
            let s = self.toast.clone();
            g.toast(&s);
        }
        if let Some((m, _)) = &self.menu {
            g.menu(m);
        }
    }
}

/// --fetch <rom> --out <png> --system <TAG> --status <file>; the file gets searching, downloading, saving and
/// done, notfound or error. -1: a usual start.
fn one() -> i32 {
    let a: Vec<String> = std::env::args().collect();
    let of = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let Some(rom) = of("--fetch") else { return -1 };
    let (Some(tag), Some(status)) = (of("--system"), of("--status")) else { return 2 };
    let say = |s: &str| {
        let _ = std::fs::write(&status, s);
    };
    let p = PathBuf::from(&rom);
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let title = if roms::is_arcade(&tag) { roms::arcade().remove(&stem).unwrap_or(stem) } else { stem };
    let (word, code) = match find(&Shelf::default(), &tag, &p, &title, &say) {
        Ok(_) => ("done", 0),
        Err(Bad::None) => ("notfound", 2),
        Err(_) => ("error", 1),
    };
    say(word);
    code
}
app!(Covers::new, one);
