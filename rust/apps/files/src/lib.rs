//! "Файлы": two panes. L2 cut, R2 copy, X paste, START delete (asks first), Y actions, MENU the system menu,
//! A open, B the folder above, L1/R1 a page, LEFT/RIGHT the other pane.
mod ops;
use kit::*;
use ops::{name, Job, Progress};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

const ROWS: usize = 10;

struct Entry {
    name: String,
    dir: bool,
    size: u64,
}
#[derive(Default)]
struct Pane {
    dir: PathBuf,
    list: Vec<Entry>, // without ".."
    cur: List,        // 0 is ".."
    marked: BTreeSet<String>,
    err: bool,
}
impl Pane {
    fn open(dir: PathBuf, at: Option<&str>) -> Pane {
        let mut p = Pane { dir, ..Default::default() };
        p.read();
        p.find(at);
        p
    }
    fn read(&mut self) {
        let r = fs::read_dir(&self.dir);
        self.err = r.is_err();
        self.list = r.map_or(Vec::new(), |d| {
            d.flatten()
                .map(|e| {
                    let m = fs::metadata(e.path()).ok(); // a link counts as what it leads to
                    Entry {
                        name: e.file_name().to_string_lossy().into_owned(),
                        dir: m.as_ref().is_some_and(|m| m.is_dir()),
                        size: m.map_or(0, |m| m.len()),
                    }
                })
                .collect()
        });
        self.list.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| natural(&a.name, &b.name)).then_with(|| a.name.cmp(&b.name)));
        let have: BTreeSet<_> = self.list.iter().map(|e| e.name.clone()).collect();
        self.marked.retain(|m| have.contains(m));
        self.cur.at = self.cur.at.min(self.list.len());
    }
    fn find(&mut self, n: Option<&str>) {
        if let Some(i) = n.and_then(|n| self.list.iter().position(|e| e.name == n)) {
            self.cur.at = i + 1;
        }
    }
    fn entry(&self) -> Option<&Entry> {
        self.cur.at.checked_sub(1).and_then(|i| self.list.get(i))
    }
    /// What an action is about: the marked ones, or the one under the cursor.
    fn chosen(&self) -> Vec<PathBuf> {
        if self.marked.is_empty() {
            self.entry().map(|e| self.dir.join(&e.name)).into_iter().collect()
        } else {
            self.marked.iter().map(|n| self.dir.join(n)).collect()
        }
    }
    fn up(&mut self) {
        if let Some(up) = self.dir.parent().map(Path::to_path_buf) {
            let from = name(&self.dir);
            *self = Pane::open(up, Some(&from));
        }
    }
}

#[derive(Clone)]
enum Act {
    Copy,
    Move,
    Rename,
    Delete,
    Size,
    All,
    None_,
    NewDir,
    Disk,
    Quit,
    Really(Vec<PathBuf>),
    Paste(Job, Vec<PathBuf>, PathBuf),
    Nothing,
}
enum Over {
    None,
    Menu(Menu, Vec<Act>),
    Busy(Job, Arc<Progress>),
    Size(String, Arc<(AtomicU64, AtomicBool, AtomicBool)>),
    Text { title: String, lines: Vec<String>, top: usize },
    Picture(PathBuf),
}

pub struct Files {
    p: [Pane; 2],
    act: usize,
    clip: Option<(Job, Vec<PathBuf>)>, // Move: cut
    over: Over,
    toast: Option<(String, u32)>,
    load: Loader,
}

impl Files {
    fn new(_g: &mut G) -> Files {
        let c = card();
        let ok = |n: &str| Some(c.join(n)).filter(|p| p.is_dir()).unwrap_or_else(|| c.clone());
        Files {
            p: [Pane::open(c.clone(), None), Pane::open(ok("Roms"), None)],
            act: 0,
            clip: None,
            over: Over::None,
            toast: None,
            load: Loader::new(),
        }
    }
    fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), 180));
    }
    fn reread(&mut self) {
        for p in &mut self.p {
            while !p.dir.is_dir() && p.dir.parent().is_some() {
                p.up();
            }
            p.read();
        }
    }
    fn about(v: &[PathBuf]) -> String {
        if let [one] = v { name(one) } else { count(v.len() as u64, "файл", "файла", "файлов") }
    }
    fn clip_text(&self) -> String {
        let Some((j, v)) = &self.clip else { return String::new() };
        let w = match (*j == Job::Move, v.len()) {
            (true, 1) => "Вырезан",
            (true, _) => "Вырезано:",
            (false, 1) => "Скопирован",
            (false, _) => "Скопировано:",
        };
        format!("{w} {}", if v.len() == 1 { name(&v[0]) } else { v.len().to_string() })
    }
    fn take(&mut self, j: Job) {
        let v = self.p[self.act].chosen();
        if v.is_empty() {
            return self.say("Сначала выберите файл");
        }
        self.clip = Some((j, v));
        self.p[self.act].marked.clear();
    }
    fn paste(&mut self, j: Job, v: Vec<PathBuf>, to: PathBuf, sure: bool) {
        let same: Vec<_> = v.iter().filter(|w| to.join(name(w)).exists() && to.join(name(w)) != **w).collect();
        if !sure && !same.is_empty() {
            let t = if let [one] = same[..] {
                format!("«{}» уже есть. Заменить?", name(one))
            } else {
                format!("Уже есть {}. Заменить?", count(same.len() as u64, "такой файл", "таких файла", "таких файлов"))
            };
            self.over = Over::Menu(Menu::new(t, &["Нет", "Да, заменить"]), vec![Act::Nothing, Act::Paste(j, v, to)]);
            return;
        }
        if j == Job::Move && self.clip.as_ref().is_some_and(|c| c.1 == v) {
            self.clip = None;
        }
        self.over = Over::Busy(j, ops::start(j, v, to));
    }
    fn ask_delete(&mut self) {
        let v = self.p[self.act].chosen();
        if v.is_empty() {
            return self.say("Сначала выберите файл");
        }
        // the firmware itself is not deleted by one press
        let c = card();
        if v.iter().any(|p| *p == c || c.starts_with(p) || *p == c.join(".system") || p.starts_with(c.join(".system"))) {
            return self.say("Это файлы прошивки, удалить их нельзя");
        }
        let t = format!("Удалить {}?", Self::about(&v));
        self.over = Over::Menu(Menu::new(t, &["Нет", "Да, удалить"]), vec![Act::Nothing, Act::Really(v)]);
    }
    fn open(&mut self) {
        let p = &mut self.p[self.act];
        let Some(e) = p.entry() else { return p.up() };
        let path = p.dir.join(&e.name);
        if e.dir {
            let n = Pane::open(path, None);
            if n.err {
                self.say("Папка не открывается");
            } else {
                self.p[self.act] = n;
            }
            return;
        }
        let ext = path.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if ["png", "jpg", "jpeg", "webp"].contains(&ext.as_str()) {
            self.over = Over::Picture(path);
        } else if e.size > 1 << 20 {
            self.say("Файл слишком большой для просмотра");
        } else {
            match fs::read(&path) {
                Ok(b) if b.contains(&0) => self.say("Такой файл здесь не посмотреть"),
                Ok(b) => {
                    let t = String::from_utf8_lossy(&b).replace('\t', "    ");
                    self.over = Over::Text { title: e.name.clone(), lines: t.lines().map(str::to_string).collect(), top: 0 };
                }
                Err(_) => self.say("Файл не открывается"),
            }
        }
    }
    fn actions(&mut self) {
        let v = self.p[self.act].chosen();
        if v.is_empty() {
            return self.system();
        }
        let t = if v.len() == 1 { name(&v[0]) } else { format!("Выбрано: {}", v.len()) };
        let mut i = vec![("Копировать в соседнее окно", Act::Copy), ("Переместить в соседнее окно", Act::Move)];
        if v.len() == 1 {
            i.push(("Переименовать", Act::Rename));
        }
        i.extend([("Удалить", Act::Delete), ("Занято", Act::Size)]);
        self.menu(t, i);
    }
    fn system(&mut self) {
        let i = [("Выбрать всё", Act::All), ("Снять выбор", Act::None_), ("Новая папка", Act::NewDir), ("О диске", Act::Disk), ("Выход", Act::Quit)];
        self.menu("Система".into(), i.into());
    }
    fn menu(&mut self, t: String, i: Vec<(&str, Act)>) {
        let (n, a): (Vec<_>, Vec<_>) = i.into_iter().unzip();
        self.over = Over::Menu(Menu::new(t, &n), a);
    }
    fn done(&mut self, g: &mut G, a: Act) {
        let act = self.act;
        match a {
            Act::Nothing => {}
            Act::Copy | Act::Move => {
                let j = if matches!(a, Act::Copy) { Job::Copy } else { Job::Move };
                let (v, to) = (self.p[act].chosen(), self.p[1 - act].dir.clone());
                self.p[act].marked.clear();
                self.paste(j, v, to, false);
            }
            Act::Paste(j, v, to) => self.paste(j, v, to, true),
            Act::Delete => self.ask_delete(),
            Act::Really(v) => {
                self.p[act].marked.clear();
                self.over = Over::Busy(Job::Delete, ops::start(Job::Delete, v, PathBuf::new()));
            }
            Act::Rename => {
                let old = self.p[act].chosen().remove(0);
                if let Some(n) = keyboard("Новое имя", &name(&old)).and_then(|n| self.good(&n)) {
                    let to = old.with_file_name(&n);
                    // on this card "a" and "A" are one name
                    if to != old && to.exists() && fold(&n) != fold(&name(&old)) {
                        self.say(format!("«{n}» уже есть"));
                    } else if fs::rename(&old, &to).is_err() {
                        self.say("Не получилось переименовать");
                    }
                    self.reread();
                    self.p[act].find(Some(&n));
                }
            }
            Act::NewDir => {
                if let Some(n) = keyboard("Имя новой папки", "").and_then(|n| self.good(&n)) {
                    let to = self.p[act].dir.join(&n);
                    if to.exists() {
                        self.say(format!("«{n}» уже есть"));
                    } else if fs::create_dir(&to).is_err() {
                        self.say("Не получилось создать папку");
                    }
                    self.reread();
                    self.p[act].find(Some(&n));
                }
            }
            Act::Size => {
                let v = self.p[act].chosen();
                let r = Arc::new((AtomicU64::new(0), AtomicBool::new(false), AtomicBool::new(false)));
                let q = r.clone();
                self.over = Over::Size(Self::about(&v), r);
                std::thread::spawn(move || {
                    for p in v {
                        q.0.fetch_add(ops::size_of(&p, &q.1), Relaxed);
                    }
                    q.2.store(true, Relaxed);
                });
            }
            Act::All => {
                let p = &mut self.p[act];
                p.marked = p.list.iter().map(|e| e.name.clone()).collect();
            }
            Act::None_ => self.p[act].marked.clear(),
            Act::Disk => match ops::space(&self.p[act].dir) {
                Some((free, all)) => self.say(format!("Свободно {} из {}", size(free), size(all))),
                None => self.say("Нет сведений о диске"),
            },
            Act::Quit => g.quit = true,
        }
    }
    fn good(&mut self, n: &str) -> Option<String> {
        let n = n.trim();
        if n.is_empty() || n == "." || n == ".." || n.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']) {
            self.say("В имени нельзя: / \\ : * ? \" < > |");
            return None;
        }
        Some(n.to_string())
    }
    fn draw_pane(&mut self, g: &mut G, i: usize) {
        let x = if i == 0 { 0. } else { 520. };
        let t = g.t;
        let cut: Vec<PathBuf> = self.clip.iter().filter(|c| c.0 == Job::Move).flat_map(|c| c.1.clone()).collect();
        let clip = self.clip_text();
        let on = self.act == i;
        let p = &mut self.p[i];
        let ttl = short(g, &p.dir.to_string_lossy(), 456.);
        g.text(28, &ttl, x + 24., 34., if on { t.tx } else { t.so }, Al::L);
        let len = p.list.len() + 1;
        let top = p.cur.window(ROWS, len);
        for (row, n) in (top..len.min(top + ROWS)).enumerate() {
            let cy = 68. + 60. * row as f32 + 30.;
            let cur = n == p.cur.at;
            let e = n.checked_sub(1).map(|n| &p.list[n]);
            let mark = e.is_some_and(|e| p.marked.contains(&e.name));
            let pale = if e.is_some_and(|e| cut.contains(&p.dir.join(&e.name))) { 0.45 } else { 1. };
            let (tc, ic) = match (mark, cur && on) {
                (true, _) => (t.ac, t.ac),
                (_, true) => (t.tx, t.tx),
                _ => (t.mu, t.so),
            };
            icon(g, e.map(|e| e.dir), x + 24., cy - 18., ic.a(pale));
            g.fit(30, e.map_or("..", |e| &e.name), x + 76., cy, 404., tc.a(pale), Al::L);
            if cur {
                g.mark(x + 8., cy, if on { t.ac } else { t.so });
            }
        }
        if p.err {
            g.para(28, 0., "Папка не читается. Нажмите B, чтобы выйти из неё.", x + 24., 140., 456., 38., 3, t.mu);
        }
        if on && !clip.is_empty() {
            g.fit(24, &clip, x + 24., 688., 456., t.ac, Al::L);
        } else {
            let sum: u64 = p.list.iter().filter(|e| p.marked.contains(&e.name)).map(|e| e.size * !e.dir as u64).sum();
            let (l, r) = match p.entry() {
                _ if !p.marked.is_empty() => (format!("Выбрано: {}", p.marked.len()), if sum > 0 { size(sum) } else { String::new() }),
                Some(e) if !e.dir => ("Размер:".into(), size(e.size)),
                _ => (count(p.list.len() as u64, "файл или папка", "файла и папки", "файлов и папок"), String::new()),
            };
            g.text(24, &l, x + 24., 688., t.mu, Al::L);
            g.text(24, &r, x + 480., 688., t.mu, Al::R);
        }
    }
}

/// The end of a long path: "…/Roms/Sega Genesis (MD)".
fn short(g: &mut G, p: &str, max: f32) -> String {
    let mut s = p.to_string();
    let mut rest = p;
    while g.width(28, &s) > max {
        match rest[1.min(rest.len())..].find('/') {
            Some(i) => {
                rest = &rest[i + 1..];
                s = format!("…{rest}");
            }
            None => return g.ty.fit(&s, 28, 0., max),
        }
    }
    s
}

/// None: "..", Some(true): a folder.
fn icon(g: &mut G, kind: Option<bool>, x: f32, y: f32, c: C) {
    use tiny::*;
    let p = match kind {
        None => poly(&[(17., 5.), (27., 15.5), (24.4, 18.1), (18.9, 12.4), (18.9, 29.), (15.1, 29.), (15.1, 12.4), (9.6, 18.1), (7., 15.5)]),
        Some(true) => {
            if let Some(b) = rr(x + 3. * 1.06, y + 9. * 1.06, 28. * 1.06, 20. * 1.06, 3.) {
                g.path(&b, c.a(1.));
            }
            poly(&[(3., 12.), (3., 7.), (4.2, 5.3), (6., 5.), (13.5, 5.), (17., 9.), (17., 9.1), (6., 9.1)])
        }
        Some(false) => poly(&[(9., 3.), (18.9, 3.), (18.9, 13.), (29., 13.), (29., 29.5), (27.5, 31.), (9., 31.), (7., 29.5), (7., 4.5)]),
    };
    g.path(&p.at(x, y), c);
    if kind == Some(false) {
        g.path(&poly(&[(21.5, 3.6), (28.4, 10.5), (21.5, 10.5)]).at(x, y), c);
    }
}
mod tiny {
    pub struct Poly(Vec<(f32, f32)>);
    pub fn poly(p: &[(f32, f32)]) -> Poly {
        Poly(p.to_vec())
    }
    impl Poly {
        /// Drawn for 34 px, shown in 36.
        pub fn at(self, x: f32, y: f32) -> kit::Path {
            kit::poly(&self.0.iter().map(|p| (x + p.0 * 36. / 34., y + p.1 * 36. / 34.)).collect::<Vec<_>>())
        }
    }
}

impl App for Files {
    fn key(&mut self, g: &mut G, k: K) {
        self.toast = None;
        match &mut self.over {
            Over::Menu(m, acts) => {
                if let Some(r) = m.key(k) {
                    let a = r.map_or(Act::Nothing, |i| acts[i].clone());
                    self.over = Over::None;
                    self.done(g, a);
                }
                return;
            }
            Over::Busy(_, p) => {
                if k == K::B {
                    p.stop.store(true, Relaxed);
                }
                return;
            }
            Over::Size(_, r) => {
                r.1.store(true, Relaxed);
                self.over = Over::None;
                return;
            }
            Over::Text { lines, top, .. } => {
                let last = lines.len().saturating_sub(15);
                match k {
                    K::Up => *top = top.saturating_sub(1),
                    K::Down => *top = (*top + 1).min(last),
                    K::L1 | K::Left => *top = top.saturating_sub(14),
                    K::R1 | K::Right => *top = (*top + 14).min(last),
                    K::B | K::A => self.over = Over::None,
                    _ => {}
                }
                return;
            }
            Over::Picture(_) => {
                if matches!(k, K::A | K::B) {
                    self.over = Over::None;
                }
                return;
            }
            Over::None => {}
        }
        let act = self.act;
        let len = self.p[act].list.len() + 1;
        match k {
            K::Up => self.p[act].cur.go(-1, len),
            K::Down => self.p[act].cur.go(1, len),
            K::L1 => self.p[act].cur.go(1 - ROWS as isize, len),
            K::R1 => self.p[act].cur.go(ROWS as isize - 1, len),
            K::Left => self.act = 0,
            K::Right => self.act = 1,
            K::A => self.open(),
            K::B => {
                if self.p[act].dir.parent().is_some() {
                    self.p[act].up()
                } else {
                    self.menu("Закрыть «Файлы»?".into(), vec![("Да", Act::Quit), ("Нет", Act::Nothing)]);
                }
            }
            K::L2 => self.take(Job::Move),
            K::R2 => self.take(Job::Copy),
            K::X => match self.clip.clone() {
                Some((j, v)) => self.paste(j, v, self.p[act].dir.clone(), false),
                None => self.say("Сначала вырежьте или скопируйте файл"),
            },
            K::Start => self.ask_delete(),
            K::Select => {
                let p = &mut self.p[act];
                if let Some(n) = p.entry().map(|e| e.name.clone()) {
                    if !p.marked.remove(&n) {
                        p.marked.insert(n);
                    }
                    p.cur.go(1, len);
                }
            }
            K::Y => self.actions(),
            K::Menu => self.system(),
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let mut again = self.load.poll();
        if let Some((_, n)) = &mut self.toast {
            *n -= 1;
            if *n == 0 {
                self.toast = None;
                again = true;
            }
        }
        match &self.over {
            Over::Busy(_, p) => {
                let end = p.end.lock().unwrap().take();
                if let Some(r) = end {
                    self.over = Over::None;
                    self.reread();
                    if let Err(e) = r {
                        self.say(e);
                    }
                }
                true
            }
            Over::Size(..) => true,
            _ => again,
        }
    }
    fn draw(&mut self, g: &mut G) {
        let t = g.t;
        if let Over::Picture(p) = &self.over {
            g.clear(0);
            match self.load.get(p, W, H, kit::img::Fit::Zoom) {
                Some(Some(i)) => g.img(&i, (W - i.w) as i32 / 2, (H - i.h) as i32 / 2),
                Some(None) => {
                    g.text(28, "Картинка не открывается", 512., 384., rgb(0xC9C5BB), Al::C);
                }
                None => {}
            }
            return;
        }
        g.glow();
        if let Over::Text { title, lines, top } = &self.over {
            let at = format!("{}{NB}%", (*top + 15).min(lines.len().max(1)) * 100 / lines.len().max(1));
            g.head(title, &at);
            for (i, l) in lines.iter().skip(*top).take(15).enumerate() {
                g.fit(26, l, 48., 104. + 38. * i as f32, 928., t.mu, Al::L);
            }
            g.foot(&[("b", "Назад")], &[("l1,r1", "Страница"), ("dpad_updown", "Листать")]);
            return;
        }
        self.draw_pane(g, 0);
        self.draw_pane(g, 1);
        g.rect(511., 18., 2., 688., t.ln);
        let off: &[usize] = if self.clip.is_none() { &[2] } else { &[] };
        let keys = [("l2", "Вырезать"), ("r2", "Копировать"), ("x", "Вставить"), ("start", "Удалить")];
        g.foot_at(&[], &keys, 738., off);
        match &self.over {
            Over::Menu(m, _) => g.menu(m),
            Over::Busy(j, p) => {
                let (d, a) = (p.done.load(Relaxed), p.total.load(Relaxed));
                let w = match j {
                    Job::Copy => "Копирую",
                    Job::Move => "Перемещаю",
                    Job::Delete => "Удаляю",
                };
                g.shadow(212., 268., 600., 200., 18., 44., C(0, 0.45));
                g.round(212., 250., 600., 200., 18., t.menu);
                g.fit(30, &format!("{w} {}", p.name.lock().unwrap()), 244., 296., 536., t.tx, Al::L);
                g.bar(244., 340., 536., if a > 0 { d as f32 / a as f32 } else { 0. });
                if a > 0 {
                    g.text(24, &format!("{} из {}", size(d.min(a)), size(a)), 244., 390., t.mu, Al::L);
                }
                let stop = p.stop.load(Relaxed);
                let h = ("b", if stop { "Останавливаю…" } else { "Остановить" });
                let hw = g.hint(h, 0., 0., 1., false);
                g.hint(h, 780. - hw, 410., 1., true);
            }
            Over::Size(n, r) => {
                g.shadow(262., 288., 500., 150., 18., 44., C(0, 0.45));
                g.round(262., 270., 500., 150., 18., t.menu);
                g.fit(24, n, 294., 312., 436., t.so, Al::L);
                let s = size(r.0.load(Relaxed));
                g.text(44, &if r.2.load(Relaxed) { s } else { "Считаю…".into() }, 294., 370., t.tx, Al::L);
            }
            _ => {}
        }
        if let Some((s, _)) = &self.toast {
            g.toast(s);
        }
    }
}

app!(Files::new);
