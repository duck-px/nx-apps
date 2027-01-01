//! "Шпаргалки": the games on the card that have a cheat sheet. The ready ones come with the program and are put
//! into Guides/<TAG>/, where the game's own menu finds them; sheets the user has put there are left alone.
use kit::*;
use roms::Game;
use std::collections::BTreeMap;
use std::path::PathBuf;

struct Item {
    game: Game,
    file: PathBuf,
}
struct Sheets {
    all: Vec<Item>,
    shown: Vec<usize>,
    l: List,
    games: usize,
    console: String, // "": all
    menu: Option<(Menu, Vec<String>)>,
    doc: Option<Doc>,
    load: Loader,
}

/// "MD/Aladdin" and the text.
fn ready(t: &str) -> Vec<(&str, String, &str)> {
    let mut v = Vec::new();
    for s in t.split("\n=").map(|s| s.trim_start_matches('=')) {
        if let Some((h, body)) = s.split_once('\n') {
            if let Some((tag, name)) = h.split_once('/') {
                v.push((tag, roms::norm(name), body));
            }
        }
    }
    v
}
/// The file the game's menu would open (Guide_find of the firmware).
fn file(g: &Game) -> Option<PathBuf> {
    let base = g.path.file_name()?.to_string_lossy().into_owned();
    let names = [base, g.stem(), roms::plain(&g.stem())];
    let root = card().join("Guides");
    [root.join(&g.tag), root].iter().flat_map(|d| names.iter().map(|n| d.join(format!("{n}.txt")))).find(|p| p.is_file())
}
/// Puts the ready sheets in their places. `ours`: file -> hash of what was put there.
fn lay_out(games: &[Game], ready: &[(&str, String, &str)]) {
    let list = shared().join("xtras/sheets.list");
    let old: BTreeMap<String, String> =
        std::fs::read_to_string(&list).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).map(|(h, p)| (p.into(), h.into())).collect();
    let mut now = old.clone();
    for g in games {
        let (tag, key) = (roms::dir_of(&g.tag, &g.path), roms::norm(&g.stem()));
        let Some((_, _, body)) = ready.iter().find(|r| r.0 == tag && r.1 == key) else { continue };
        let text = format!("{}\n", body.trim_end());
        let to = file(g).unwrap_or_else(|| card().join("Guides").join(&g.tag).join(format!("{}.txt", g.stem())));
        let k = to.to_string_lossy().into_owned();
        let write = match std::fs::read_to_string(&to) {
            Ok(t) if t == text => {
                now.insert(k, hash(&text));
                continue;
            }
            // ours and not touched since: a newer one replaces it
            Ok(t) => old.get(&k).is_some_and(|h| *h == hash(&t)),
            Err(_) => !to.exists(),
        };
        if write && std::fs::create_dir_all(to.parent().unwrap()).is_ok() && std::fs::write(&to, &text).is_ok() {
            now.insert(k, hash(&text));
        }
    }
    if now != old {
        let _ = std::fs::create_dir_all(list.parent().unwrap());
        let _ = std::fs::write(&list, now.iter().map(|(p, h)| format!("{h}\t{p}\n")).collect::<String>());
    }
}

impl Sheets {
    fn new(_g: &mut G) -> Sheets {
        let games = roms::all();
        lay_out(&games, &ready(include_str!("../sheets.txt")));
        let n = games.len();
        let all: Vec<Item> = games.into_iter().filter_map(|game| file(&game).map(|file| Item { game, file })).collect();
        let shown = (0..all.len()).collect();
        Sheets { all, shown, l: List::default(), games: n, console: String::new(), menu: None, doc: None, load: Loader::new() }
    }
    fn filter(&mut self, c: &str) {
        self.console = c.into();
        self.shown = (0..self.all.len()).filter(|i| c.is_empty() || self.all[*i].game.console == c).collect();
        self.l = List::default();
    }
}
impl App for Sheets {
    fn key(&mut self, g: &mut G, k: K) {
        if let Some((m, names)) = &mut self.menu {
            if let Some(r) = m.key(k) {
                let c = r.map(|i| if i == 0 { String::new() } else { names[i - 1].clone() });
                self.menu = None;
                if let Some(c) = c {
                    self.filter(&c);
                }
            }
            return;
        }
        if let Some(d) = &mut self.doc {
            match k {
                K::B => self.doc = None,
                K::Menu => g.quit = true,
                k => d.key(k),
            }
            return;
        }
        let n = self.shown.len();
        match k {
            K::B | K::Menu => g.quit = true,
            K::Up => self.l.go(-1, n),
            K::Down => self.l.go(1, n),
            K::Left | K::L1 => self.l.go(-6, n),
            K::Right | K::R1 => self.l.go(6, n),
            K::X if self.all.iter().any(|i| i.game.console != self.all[0].game.console) => {
                let mut c: Vec<String> = self.all.iter().map(|i| i.game.console.clone()).collect();
                c.sort_by(|a, b| natural(a, b));
                c.dedup();
                let mut items = vec!["Все консоли"];
                items.extend(c.iter().map(String::as_str));
                let mut m = Menu::new("Показать", &items);
                m.at = c.iter().position(|x| *x == self.console).map_or(0, |i| i + 1);
                self.menu = Some((m, c));
            }
            K::A if n > 0 => {
                let f = &self.all[self.shown[self.l.at]].file;
                let t = std::fs::read(f).unwrap_or_default();
                let t = String::from_utf8_lossy(&t[..t.len().min(1 << 20)]).trim_start_matches('\u{feff}').to_string();
                self.doc = Some(Doc::new(if t.trim().is_empty() { "Файл пустой" } else { &t }));
            }
            _ => {}
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        self.load.poll()
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let n = self.shown.len();
        if n == 0 {
            g.head("Шпаргалки", "");
            if self.games == 0 {
                g.empty("Игр пока нет", "Положите их на карту в папку Roms и откройте программу снова.");
            } else {
                g.empty("Для ваших игр пока нет шпаргалок", "Новые приходят с обновлениями. Свои кладите в папку Guides: название игры и .txt.");
            }
            return g.foot(&[("b", "Выйти")], &[]);
        }
        let it = &self.all[self.shown[self.l.at]];
        if let Some(d) = &mut self.doc {
            g.head(&it.game.name, &it.game.console);
            d.draw(g);
            let mut keys = vec![];
            if d.long() && d.sections() > 1 {
                keys.push(("l1,r1", "Разделы"));
            }
            if d.long() {
                keys.push(("dpad_updown", "Листать"));
            }
            return g.foot(&[("b", "Назад")], &keys);
        }
        g.head("Шпаргалки", &count(n as u64, "игра", "игры", "игр"));
        let (all, shown) = (&self.all, &self.shown);
        g.names(self.l.at, n, &|i| all[shown[i]].game.name.clone(), &it.game.console, "", 480.);
        if let Some(Some(i)) = roms::cover(&it.game.path).and_then(|c| self.load.get(&c, 420, 470, Fit::Zoom)) {
            g.poster(&i, 540, 140, 440, 480);
        }
        let mut keys = vec![];
        if self.all.iter().any(|i| i.game.console != self.all[0].game.console) {
            keys.push(("x", "Консоли"));
        }
        keys.push(("a", "Читать"));
        g.foot(&[("b", "Выйти")], &keys);
        if let Some((m, _)) = &self.menu {
            g.menu(m);
        }
    }
}
app!(Sheets::new);

#[cfg(test)]
mod tests {
    #[test]
    fn all_sheets_are_read() {
        let t = include_str!("../sheets.txt");
        let v = super::ready(t);
        assert_eq!(v.len(), t.lines().filter(|l| l.starts_with('=')).count());
        assert!(v.iter().any(|s| s.0 == "MD" && s.1 == "streetsofrage2" && s.2.starts_with("# ")));
    }
}
