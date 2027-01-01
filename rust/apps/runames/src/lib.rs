//! "Русские названия": writes the names people know into Roms/*/map.txt. The files keep their names, the user's
//! own lines are never touched: every added line is in a list, and only those are taken back.
use kit::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

struct Names {
    rows: Vec<(String, String)>, // the file's name, the one shown
    missing: usize,
    off: bool, // taken back by the user
    bad: bool, // the card does not write
    l: List,
    ask: Option<Menu>,
}
fn state(n: &str) -> PathBuf {
    shared().join("xtras").join(n)
}
/// Same words, same key: no tags, no "the", "&" is "and", roman numbers are digits.
fn norm(s: &str) -> String {
    let s = roms::plain(s).to_lowercase().replace(['\'', '`', '’'], "").replace('&', " and ");
    let w = s.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty() && *w != "the");
    w.map(|w| match w {
        "ii" => "2",
        "iii" => "3",
        "iv" => "4",
        w => w,
    })
    .collect::<Vec<_>>()
    .join(" ")
}
fn dictionary() -> HashMap<String, &'static str> {
    let mut d = HashMap::new();
    for l in include_str!("../names.tsv").lines().filter(|l| !l.starts_with('#')) {
        if let Some((en, ru)) = l.trim_end().split_once('\t') {
            let k = norm(en);
            if !k.is_empty() {
                d.entry(k).or_insert(ru);
            }
        }
    }
    d
}
fn russian(s: &str) -> bool {
    s.chars().any(|c| ('а'..='я').contains(&c.to_ascii_lowercase()) || ('А'..='Я').contains(&c) || c == 'ё' || c == 'Ё')
}
/// The games of a console's folder as map.txt names them: files and folders, not what lies beside the games.
fn entries(dir: &Path) -> Vec<String> {
    const NO: [&str; 25] = [
        "txt", "png", "jpg", "jpeg", "webp", "cfg", "srm", "sav", "state", "bak", "xml", "nfo", "log", "dat", "bin", "img", "sub", "ccd", "wav",
        "ogg", "flac", "mp3", "new", "tmp", "part",
    ];
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() || !NO.contains(&e.path().extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    v.sort_by(|a, b| natural(a, b));
    v
}
fn title(file: &str, is_dir: bool) -> String {
    match Path::new(file).extension() {
        Some(e) if !is_dir && e.len() <= 5 => file[..file.len() - e.len() - 1].into(),
        _ => file.into(),
    }
}
fn save(p: &Path, t: &str) -> bool {
    let mut new = p.as_os_str().to_owned();
    new.push(".new");
    let ok = std::fs::write(&new, t).and_then(|_| std::fs::rename(&new, p)).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&new);
    }
    ok
}
/// The launcher keeps lists of games: it has to make them again.
fn forget_lists() {
    for d in std::fs::read_dir(card().join(".userdata")).into_iter().flatten().flatten() {
        for f in ["emulist_cache.txt", "romindex_cache.txt"] {
            let _ = std::fs::remove_file(d.path().join(f));
        }
    }
}
fn folders() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(roms::roms()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    v.retain(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        !n.starts_with('.') && !n.contains("(PORTS)")
    });
    v.sort();
    v
}

impl Names {
    fn new(_g: &mut G) -> Names {
        let mut n = Names { rows: vec![], missing: 0, off: state("ru-names.off").exists(), bad: false, l: List::default(), ask: None };
        n.look(!n.off);
        n
    }
    /// Reads all names; `add`: writes those that are not there yet.
    fn look(&mut self, add: bool) {
        let dict = dictionary();
        (self.rows, self.missing, self.bad) = (vec![], 0, false);
        let mut added = String::new();
        let mut miss = String::from("# Игры без русского названия (DuckPX)\n");
        for dir in folders() {
            let map = roms::names(&dir);
            let (mut new, mut head) = (Vec::new(), false);
            for f in entries(&dir) {
                let t = title(&f, dir.join(&f).is_dir());
                let mut name = map.get(&f).cloned();
                if name.is_none() {
                    if let Some(ru) = dict.get(&norm(&t)).filter(|_| add) {
                        new.push(format!("{f}\t{ru}"));
                        name = Some(ru.to_string());
                    }
                }
                match name {
                    Some(n) if n.starts_with('.') => {} // hidden
                    Some(n) if russian(&n) => self.rows.push((roms::plain(&t), n)),
                    _ if russian(&t) => {}
                    _ => {
                        self.missing += 1;
                        if !head {
                            miss += &format!("\n[{}]\n", dir.file_name().unwrap_or_default().to_string_lossy());
                            head = true;
                        }
                        miss += &format!("{t}\n");
                    }
                }
            }
            if !new.is_empty() {
                let m = dir.join("map.txt");
                let mut t = std::fs::read(&m).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
                if !t.is_empty() && !t.ends_with('\n') {
                    t.push('\n');
                }
                t += &new.join("\n");
                t.push('\n');
                if save(&m, &t) {
                    added.extend(new.iter().map(|l| format!("{}\t{l}\n", dir.display())));
                } else {
                    self.bad = true;
                }
            }
        }
        if !added.is_empty() {
            let _ = std::fs::create_dir_all(state(""));
            let old = std::fs::read_to_string(state("ru-names.manifest")).unwrap_or_default();
            save(&state("ru-names.manifest"), &(old + &added));
            forget_lists();
        }
        self.rows.sort_by(|a, b| natural(&a.0, &b.0));
        if add {
            let d = card().join("Отчёты");
            let _ = std::fs::create_dir_all(&d);
            let _ = std::fs::write(d.join("Без русских названий.txt"), miss);
        }
    }
    fn back(&mut self) {
        let t = std::fs::read_to_string(state("ru-names.manifest")).unwrap_or_default();
        let mut by: BTreeMap<&str, HashSet<&str>> = BTreeMap::new();
        for (d, l) in t.lines().filter_map(|l| l.split_once('\t')) {
            by.entry(d).or_default().insert(l);
        }
        let mut ok = true;
        for (d, lines) in by {
            let m = Path::new(d).join("map.txt");
            let Ok(b) = std::fs::read(&m) else { continue };
            let t = String::from_utf8_lossy(&b).into_owned();
            let left: String = t.lines().filter(|l| !lines.contains(l.trim_end_matches('\r'))).map(|l| format!("{l}\n")).collect();
            ok &= if left.is_empty() { std::fs::remove_file(&m).is_ok() } else { save(&m, &left) };
        }
        if ok {
            let _ = std::fs::remove_file(state("ru-names.manifest"));
            let _ = std::fs::write(state("ru-names.off"), "");
            self.off = true;
        }
        forget_lists();
        self.look(false);
        self.bad = !ok;
        self.l = List::default();
    }
}
impl App for Names {
    fn key(&mut self, g: &mut G, k: K) {
        if let Some(m) = &mut self.ask {
            match m.key(k) {
                Some(Some(1)) => {
                    self.ask = None;
                    self.back();
                }
                Some(_) => self.ask = None,
                None => {}
            }
            return;
        }
        let n = self.rows.len();
        match k {
            K::B | K::Menu => g.quit = true,
            K::Up => self.l.go(-1, n),
            K::Down => self.l.go(1, n),
            K::Left | K::L1 => self.l.go(-8, n),
            K::Right | K::R1 => self.l.go(8, n),
            K::A => {
                let _ = std::fs::remove_file(state("ru-names.off"));
                self.off = false;
                self.look(true);
            }
            K::X if state("ru-names.manifest").exists() => {
                self.ask = Some(Menu::new("Вернуть английские названия? Ваши собственные останутся.", &["Нет", "Да, вернуть"]));
            }
            _ => {}
        }
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let t = g.t;
        g.head("Русские названия", "");
        if self.bad {
            g.empty("Карта не записывается", "Проверьте, что на ней есть место и она не защищена от записи.");
            return g.foot(&[("b", "Выйти")], &[("a", "Ещё раз")]);
        }
        let n = self.rows.len();
        if n + self.missing == 0 {
            g.empty("Игр пока нет", "Положите их на карту в папку Roms и откройте программу снова.");
            return g.foot(&[("b", "Выйти")], &[]);
        }
        if self.off && n == 0 {
            g.empty("Названия как были", "Можно снова показать известные игры по-русски. Файлы не переименовываются.");
            return g.foot(&[("b", "Выйти")], &[("a", "Показать по-русски")]);
        }
        g.title(&[150, 130], &n.to_string(), 44., 178., 400., 1, t.tx);
        let w = count(n as u64, "игра", "игры", "игр");
        let w = w.split(NB).nth(1).unwrap_or("");
        let y = g.para(28, 0., &format!("{w} на{NB}карте с{NB}русским названием"), 48., 346., 360., 40., 2, t.mu);
        if self.missing > 0 && !self.off {
            g.para(24, 0., &format!("Ещё {} пока без{NB}него", self.missing), 48., y + 24., 360., 34., 2, t.so);
        }
        // the old name on the left, the new one on the right
        let top = self.l.window(9, n);
        for i in top..n.min(top + 9) {
            let y = 136. + 64. * (i - top) as f32;
            let on = i == self.l.at;
            let (a, b) = &self.rows[i];
            let bw = g.width(24, b).min(330.);
            g.fit(24, b, 984. - bw, y, bw + 1., t.tx, Al::L);
            g.fit(24, a, 456., y, 500. - bw, if on { t.mu } else { t.so }, Al::L);
            if on {
                g.mark(436., y, t.ac);
            }
        }
        let mut r = vec![];
        if state("ru-names.manifest").exists() {
            r.push(("x", "Вернуть как было"));
        }
        r.push(("a", if self.off { "Показать по-русски" } else { "Проверить ещё раз" }));
        g.foot(&[("b", "Выйти")], &r);
        if let Some(m) = &self.ask {
            g.menu(m);
        }
    }
}
app!(Names::new);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_games() {
        let d = dictionary();
        assert!(d.len() > 850);
        assert_eq!(d[&norm("Lion King, The (USA)")], d[&norm("The Lion King [!]")]);
        assert!(d.values().all(|v| !v.contains('\t') && !v.is_empty()));
    }
    #[test]
    fn letters() {
        assert!(russian("Червяк Джим") && russian("Ёлка") && !russian("Sonic 2"));
        assert_eq!(title("Contra (U).nes", false), "Contra (U)");
        assert_eq!(title("Dr. Mario", true), "Dr. Mario");
    }
}
