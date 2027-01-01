//! "Справочник": the keys on photos, short articles, the folders of the consoles, the version. With --guide only
//! the keys: the first start of the firmware.
mod guide;
use kit::*;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

const KEYS: &str = "Кнопки";
const FOLDERS: &str = "Папки консолей";
const ABOUT: &str = "О прошивке";

enum View {
    Main,
    Keys(usize),
    Text(Doc),
    Folders,
}
#[derive(Clone, PartialEq)]
enum Net {
    Wait,
    Off,
    Latest(String),
}
struct Book {
    view: View,
    parts: Vec<(String, String)>,
    at: usize,
    only_keys: bool,
    photo: Option<(usize, Img)>,
    lit: u32,
    held: u32,
    folders: Vec<(String, Option<usize>)>, // its name, games in it; None: there is no folder
    l: List,
    changed: bool,
    toast: String,
    version: String,
    latest: Net,
    rx: Option<Receiver<Net>>,
}

/// "v2.5.1-ru14": 14.
fn number(t: &str) -> i32 {
    t.split_once("-ru").map_or(-1, |t| t.1.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(-1))
}
fn short(t: &str) -> &str {
    t.split_once('-').map_or(t, |t| t.1)
}
fn ask() -> Receiver<Net> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut url = std::env::var("NX_LATEST_URL").unwrap_or_else(|_| "https://github.com/duck-px/duckpx/releases/latest".into());
        for _ in 0..3 {
            match tune::net::redirect(&url) {
                Some(u) => match u.split_once("/releases/tag/") {
                    Some((_, t)) if number(t) >= 0 => {
                        let _ = tx.send(Net::Latest(t.into()));
                        return;
                    }
                    _ => url = u, // the repository was renamed
                },
                None => break,
            }
        }
        let _ = tx.send(Net::Off);
    });
    rx
}
fn hidden() -> PathBuf {
    shared().join(".nx-hidden-consoles")
}
/// The letters of A, B, X and Y as they are printed on the caps.
fn caps(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let edge = |x: Option<&char>| x.is_none_or(|x| !x.is_alphanumeric());
    c.iter()
        .enumerate()
        .map(|(i, x)| if edge(i.checked_sub(1).and_then(|i| c.get(i))) && edge(c.get(i + 1)) { match x { 'A' => 'B', 'B' => 'A', 'X' => 'Y', 'Y' => 'X', x => *x } } else { *x })
        .collect()
}

impl Book {
    fn new(_g: &mut G) -> Book {
        let mut parts = Vec::new();
        if guide::available() {
            parts.push((KEYS.to_string(), String::new()));
        }
        for p in include_str!("../text.md").split("\n=").map(|p| p.trim_start_matches('=')) {
            if let Some((t, b)) = p.split_once('\n') {
                if t == ABOUT {
                    parts.push((FOLDERS.into(), String::new()));
                }
                parts.push((t.into(), b.into()));
            }
        }
        // version.txt: the tag on the first line, or a newer one on the third
        let v = std::fs::read_to_string(card().join(".system/version.txt")).unwrap_or_default();
        let l: Vec<&str> = v.lines().map(str::trim).collect();
        let version = l.get(2).filter(|s| !s.is_empty()).or(l.first()).unwrap_or(&"").to_string();
        let only_keys = std::env::args().any(|a| a == "--guide");
        let view = if only_keys && guide::available() { View::Keys(0) } else { View::Main };
        Book {
            view,
            parts,
            at: 0,
            only_keys,
            photo: None,
            lit: 0,
            held: 0,
            folders: vec![],
            l: List::default(),
            changed: false,
            toast: String::new(),
            version,
            latest: Net::Wait,
            rx: None,
        }
    }
    fn newer(&self) -> bool {
        matches!(&self.latest, Net::Latest(t) if number(t) > number(&self.version))
    }
    /// Every console the firmware knows (its own folders and those switched off), and the games in it.
    fn scan(&mut self) {
        let games = |n: &str| {
            let d = std::fs::read_dir(roms::roms().join(n)).ok()?;
            Some(d.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.file_name() != "map.txt").count())
        };
        self.folders = include_str!("../consoles.txt").lines().map(|n| (n.to_string(), games(n))).collect();
    }
    fn toggle(&mut self) {
        let (name, games) = self.folders[self.l.at].clone();
        let p = roms::roms().join(&name);
        let off = match games {
            Some(n) if n > 0 => {
                self.toast = format!("В папке {}. Сначала перенесите их", count(n as u64, "игра", "игры", "игр"));
                return;
            }
            Some(_) => {
                // only names and pictures may go with it: ports keep their data in a hidden folder
                let left = std::fs::read_dir(&p).into_iter().flatten().flatten().any(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    !(["map.txt", ".media", ".DS_Store", ".keep", ".gitkeep"].contains(&n.as_str()) || n.starts_with("._"))
                });
                if left {
                    self.toast = "В папке есть скрытые файлы. Уберите их через «Файлы»".into();
                    return;
                }
                if std::fs::remove_dir_all(&p).is_err() {
                    self.toast = "Папка не убирается: карта защищена от записи".into();
                    return self.scan();
                }
                true
            }
            None => {
                if std::fs::create_dir_all(&p).is_err() {
                    self.toast = "Папка не создаётся: проверьте место на карте".into();
                    return;
                }
                false
            }
        };
        let t = std::fs::read_to_string(hidden()).unwrap_or_default();
        let mut v: Vec<&str> = t.lines().filter(|l| !l.is_empty() && *l != name).collect();
        if off {
            v.push(&name);
        }
        let _ = std::fs::write(hidden(), v.iter().map(|l| format!("{l}\n")).collect::<String>());
        self.changed = true;
        self.scan();
    }
    fn leave(&mut self, g: &mut G) {
        if self.changed {
            // the launcher makes its list of consoles again
            for d in std::fs::read_dir(card().join(".userdata")).into_iter().flatten().flatten() {
                for f in ["emulist_cache.txt", "romindex_cache.txt"] {
                    let _ = std::fs::remove_file(d.path().join(f));
                }
            }
        }
        g.quit = true;
    }
    fn open(&mut self, g: &mut G) {
        let (name, body) = &self.parts[self.at];
        match name.as_str() {
            KEYS => self.view = View::Keys(0),
            FOLDERS => {
                self.scan();
                self.l = List::default();
                self.view = View::Folders;
            }
            n => {
                if n == ABOUT && self.rx.is_none() {
                    self.latest = Net::Wait;
                    self.rx = Some(ask());
                }
                self.view = View::Text(Doc::new(&if g.xbox { caps(body) } else { body.clone() }));
            }
        }
    }
    /// Settings open on their update page as soon as this program closes.
    fn update(&mut self, g: &mut G) {
        let _ = std::fs::write("/tmp/nx_open_update", "");
        if std::fs::write("/tmp/nextui_open", format!("{}\n", card().join(".system/paks/Tools/Settings.pak").display())).is_ok() {
            self.leave(g);
        }
    }
}
impl App for Book {
    fn key(&mut self, g: &mut G, k: K) {
        self.toast.clear();
        let n = self.parts.len();
        match &mut self.view {
            View::Main => match k {
                K::B | K::Menu => self.leave(g),
                K::Up | K::Left => self.at = (self.at + n - 1) % n,
                K::Down | K::Right => self.at = (self.at + 1) % n,
                K::A => self.open(g),
                _ => {}
            },
            View::Keys(p) => {
                self.lit = guide::bit(k);
                let to = match k {
                    K::A | K::Right => *p as i32 + 1,
                    K::Left => (*p as i32 - 1).max(0),
                    K::B if self.only_keys => *p as i32 - 1,
                    K::B => -1,
                    _ => return,
                };
                if (0..guide::COUNT as i32).contains(&to) {
                    if to as usize != *p {
                        self.lit = 0;
                    }
                    *p = to as usize;
                } else if k == K::Right {
                } else if self.only_keys {
                    g.quit = true;
                } else {
                    self.view = View::Main;
                }
            }
            View::Text(d) => match k {
                K::B => self.view = View::Main,
                K::Menu => self.leave(g),
                K::A if self.parts[self.at].0 == ABOUT => {
                    if self.newer() {
                        self.update(g);
                    } else if self.latest != Net::Wait {
                        self.latest = Net::Wait;
                        self.rx = Some(ask());
                    }
                }
                k => d.key(k),
            },
            View::Folders => {
                let n = self.folders.len();
                match k {
                    K::B => self.view = View::Main,
                    K::Menu => self.leave(g),
                    K::Up => self.l.go(-1, n),
                    K::Down => self.l.go(1, n),
                    K::Left | K::L1 => self.l.go(-8, n),
                    K::Right | K::R1 => self.l.go(8, n),
                    K::A => self.toggle(),
                    _ => {}
                }
            }
        }
    }
    fn tick(&mut self, g: &mut G) -> bool {
        let mut new = false;
        if let Some(Ok(l)) = self.rx.as_ref().map(|r| r.try_recv()) {
            self.latest = l;
            new = true;
        }
        if g.held != self.held {
            // on the console a key shines while it is held
            self.held = g.held;
            self.lit = 0;
            new |= matches!(self.view, View::Keys(_));
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        let want = match self.view {
            View::Main => 0,
            View::Keys(p) => p,
            _ => usize::MAX,
        };
        if want != usize::MAX && self.photo.as_ref().is_none_or(|p| p.0 != want) {
            self.photo = guide::photo(want).map(|p| (want, p));
        }
        let photo = self.photo.as_ref().map(|p| &p.1);
        match &mut self.view {
            View::Keys(p) => guide::draw(g, *p, photo, self.held | self.lit, if self.only_keys { "К играм" } else { "Готово" }),
            View::Main => {
                g.clear(0);
                let (parts, at) = (&self.parts, self.at);
                g.dark(|g| {
                    if let Some(p) = photo {
                        g.img(p, 0, 0);
                        guide::top(g);
                    } else {
                        g.glow();
                    }
                    let t = g.t;
                    let mut y = 104. + (566. - (parts.len() as f32 - 1.) * 56. - 84.) / 2.;
                    for (i, p) in parts.iter().enumerate() {
                        if i == at {
                            g.title(&[52, 46], &p.0, 46., y + 10., 470., 1, t.tx);
                            y += 84.;
                        } else {
                            g.text(28, &p.0, 48., y + 28., t.so, Al::L);
                            y += 56.;
                        }
                    }
                    g.head("Справочник", "");
                    g.foot(&[("b", "Выйти")], &[("a", "Открыть")]);
                });
            }
            View::Text(d) => {
                g.glow();
                let name = &self.parts[self.at].0;
                let mut keys = vec![];
                let mut sub = String::new();
                if name == ABOUT {
                    let v = if self.version.is_empty() { String::new() } else { format!("версия {}", short(&self.version)) };
                    sub = match &self.latest {
                        Net::Wait => v,
                        Net::Off => format!("{v}, проверить не{NB}вышло"),
                        Net::Latest(l) if number(l) > number(&self.version) => format!("{v}, вышла {}", short(l)),
                        Net::Latest(_) => format!("{v}, последняя"),
                    };
                    let new = matches!(&self.latest, Net::Latest(l) if number(l) > number(&self.version));
                    keys.push(("a", if new { "Обновить" } else { "Проверить" }));
                }
                g.head(name, sub.trim_start_matches(", "));
                d.draw(g);
                if d.long() {
                    keys.insert(0, ("l1,r1", "Разделы"));
                    keys.insert(1, ("dpad_updown", "Листать"));
                }
                g.foot(&[("b", "Назад")], &keys);
            }
            View::Folders => {
                g.glow();
                g.head(FOLDERS, &format!("на{NB}карте {}", self.folders.iter().filter(|f| f.1.is_some()).count()));
                let f = &self.folders;
                g.rows(28., 100., 968., 72., 8, &mut self.l, f.len(), true, &mut |i| {
                    let v = match f[i].1 {
                        None => "выключена".into(),
                        Some(0) => "пусто".into(),
                        Some(n) => count(n as u64, "игра", "игры", "игр"),
                    };
                    (f[i].0.clone(), v)
                });
                let w = match f[self.l.at].1 {
                    None => "Включить",
                    Some(_) => "Выключить",
                };
                g.foot(&[("b", "Назад")], &[("a", w)]);
                if !self.toast.is_empty() {
                    let s = self.toast.clone();
                    g.toast(&s);
                }
            }
        }
    }
}
/// The first start asks only for the keys: nothing to show on another console.
fn early() -> i32 {
    if std::env::args().any(|a| a == "--guide") && !guide::available() { 0 } else { -1 }
}
app!(Book::new, early);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versions() {
        assert_eq!((number("v2.5.1-ru14"), number("v2.5.1"), short("v2.5.1-ru14")), (14, -1, "ru14"));
    }
    #[test]
    fn letters() {
        assert_eq!(caps("Нажмите A. MENU, X, BIOS"), "Нажмите B. MENU, Y, BIOS");
    }
    #[test]
    fn parts() {
        let t = include_str!("../text.md");
        assert_eq!(t.lines().filter(|l| l.starts_with('=')).count(), 6);
        assert!(t.lines().filter(|l| l.starts_with('@')).all(|l| l.contains('|')));
        assert!(!t.contains('—'));
    }
}
