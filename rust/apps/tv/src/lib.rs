//! "Онлайн-ТВ": a portable TV set of the sixties beside a long list of channels. L1/R1 groups, LEFT/RIGHT letters,
//! A watch, Y favourite, X find, START the country. Channels that do not answer leave the list by themselves.
mod check;
mod list;
use kit::*;
use list::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tune::*;

const ROWS: usize = 9;
const DAY: u64 = 86400;

fn age(p: &PathBuf) -> u64 {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map_or(u64::MAX, |e| e.as_secs())
}
/// What the TV set shows: a frame of the channel, or its logo. One thread; only the last channel asked for matters.
struct Screen {
    tx: Sender<(usize, Channel)>,
    rx: Receiver<(usize, Option<Img>, bool)>, // number, picture, "it is a frame"
    no: Arc<AtomicUsize>,
}
impl Screen {
    fn new() -> Screen {
        let (tx, todo) = channel::<(usize, Channel)>();
        let (out, rx) = channel();
        let no = Arc::new(AtomicUsize::new(0));
        let last = no.clone();
        std::thread::spawn(move || {
            while let Ok(mut a) = todo.recv() {
                while let Ok(b) = todo.try_recv() {
                    a = b;
                }
                let (n, c) = a;
                let gone = || last.load(Ordering::Relaxed) != n;
                let f = dir().join("cache/frames").join(format!("{}.jpg", hash(&c.name)));
                let old = age(&f);
                if old < 7 * DAY {
                    let _ = out.send((n, Img::open(&f).map(|i| i.cover(428, 286)), true));
                } else if c.logo.starts_with("http") {
                    let l = dir().join("cache/frames").join(format!("{}.logo", hash(&c.logo)));
                    if !l.exists() {
                        let _ = std::fs::write(&l, net::get(&c.logo, 2 << 20).unwrap_or_default());
                    }
                    let _ = out.send((n, Img::open(&l).map(|i| i.inside(240, 150, 2.)), false));
                }
                // the cursor has to rest here before the network is troubled
                std::thread::sleep(Duration::from_millis(700));
                if old > 1800 && !gone() {
                    let ok = c.urls.iter().take(2).any(|u| !gone() && frame(u, 0, 640, 14, &f, &gone));
                    if ok && !gone() {
                        let _ = out.send((n, Img::open(&f).map(|i| i.cover(428, 286)), true));
                    }
                }
            }
        });
        Screen { tx, rx, no }
    }
    fn ask(&self, c: &Channel) {
        let n = self.no.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.tx.send((n, c.clone()));
    }
    fn off(&self) {
        self.no.fetch_add(1, Ordering::Relaxed);
    }
}

struct Tv {
    country: String,
    all: Vec<Channel>,
    fav: Vec<Channel>,
    tabs: Vec<String>, // "Любимые", "Все", groups
    tab: usize,
    query: String,
    shown: Vec<Channel>,
    l: List,
    pick: Option<List>, // countries
    wait: Option<Receiver<Option<String>>>,
    checked: HashMap<String, bool>,
    check: Option<(Receiver<(String, bool)>, usize, usize)>,
    pause: Arc<AtomicBool>,
    screen: Screen,
    pic: Option<(Arc<Img>, bool)>,
    toast: Option<(String, Instant)>,
}

impl Tv {
    fn new(_g: &mut G) -> Tv {
        let country = std::fs::read_to_string(dir().join("country.txt")).unwrap_or_default().trim().to_uppercase();
        let country = if COUNTRIES.iter().any(|c| c.0 == country) { country } else { "RU".into() };
        let mut t = Tv {
            country,
            all: Vec::new(),
            fav: favourites(),
            tabs: Vec::new(),
            tab: 1,
            query: String::new(),
            shown: Vec::new(),
            l: List::default(),
            pick: None,
            wait: None,
            checked: HashMap::new(),
            check: None,
            pause: Arc::default(),
            screen: Screen::new(),
            pic: None,
            toast: None,
        };
        t.load();
        let last = std::fs::read_to_string(dir().join("last.txt")).unwrap_or_default();
        if !t.fav.is_empty() && t.fav.iter().any(|c| c.name == last.trim()) {
            t.tab = 0;
        }
        t.fill();
        t.go_to(last.trim());
        t
    }
    fn cache(&self, ext: &str) -> PathBuf {
        dir().join("cache").join(format!("{}.{ext}", self.country.to_lowercase()))
    }
    /// The list from the card at once, a fresh one from the network when that is a day old.
    fn load(&mut self) {
        let f = self.cache("m3u");
        self.all = parse(&std::fs::read_to_string(&f).unwrap_or_default(), &self.country);
        self.checked = std::fs::read_to_string(self.cache("ok"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once(' '))
            .map(|(o, u)| (u.to_string(), o == "1"))
            .collect();
        self.check = None;
        self.wait = None;
        if self.all.is_empty() || age(&f) > DAY {
            let (tx, rx) = channel();
            let url = format!("https://iptv-org.github.io/iptv/countries/{}.m3u", self.country.to_lowercase());
            self.wait = Some(rx);
            std::thread::spawn(move || tx.send(net::get(&url, 8 << 20).and_then(|b| String::from_utf8(b).ok()).filter(|t| t.contains("#EXTINF"))));
        } else {
            self.start_check();
        }
        self.make_tabs();
    }
    fn make_tabs(&mut self) {
        let old = self.tabs.get(self.tab).cloned();
        self.tabs = vec!["Любимые".into(), "Все".into()];
        for (_, n) in &GROUPS[..11] {
            if self.tabs.len() < 6 && !self.tabs.iter().any(|t| t == n) && self.all.iter().any(|c| group(&c.group) == *n) {
                self.tabs.push(n.to_string());
            }
        }
        self.tab = old.and_then(|o| self.tabs.iter().position(|t| *t == o)).unwrap_or(1);
    }
    fn start_check(&mut self) {
        if age(&self.cache("ok")) < DAY || self.all.is_empty() {
            return;
        }
        let urls: Vec<String> = self.all.iter().flat_map(|c| c.urls.iter().take(3).cloned()).collect();
        let n = urls.len();
        self.check = Some((check::all(urls, self.pause.clone()), 0, n));
    }
    /// None of its servers answered the last time.
    fn dead(&self, c: &Channel) -> bool {
        c.urls.iter().take(3).all(|u| self.checked.get(u) == Some(&false))
    }
    fn fill(&mut self) {
        let q = fold(&self.query);
        let tab = self.tabs[self.tab].clone();
        self.shown = match self.tab {
            _ if !q.is_empty() => {
                let mut seen = HashSet::new();
                self.fav.iter().chain(&self.all).filter(|c| fold(&c.name).contains(&q) && seen.insert(fold(&c.name))).cloned().collect()
            }
            0 => self.fav.clone(),
            1 => self.all.iter().filter(|c| !self.dead(c)).cloned().collect(),
            _ => self.all.iter().filter(|c| group(&c.group) == tab && !self.dead(c)).cloned().collect(),
        };
        self.l.at = self.l.at.min(self.shown.len().saturating_sub(1));
        self.moved();
    }
    fn go_to(&mut self, name: &str) {
        if let Some(i) = self.shown.iter().position(|c| c.name == name) {
            self.l.at = i;
        }
        self.moved();
    }
    fn moved(&mut self) {
        self.pic = None;
        match self.shown.get(self.l.at) {
            Some(c) => self.screen.ask(c),
            None => self.screen.off(),
        }
    }
    fn is_fav(&self, c: &Channel) -> bool {
        self.fav.iter().any(|f| f.name == c.name || c.urls.contains(&f.urls[0]))
    }
    fn letter(&mut self, by: isize) {
        let l = |i: usize| order(&self.shown[i].name).1.chars().next();
        let n = self.shown.len();
        if n == 0 {
            return;
        }
        let at = self.l.at;
        self.l.at = if by > 0 {
            (at..n).find(|i| l(*i) != l(at)).unwrap_or(n - 1)
        } else {
            // to the first of this letter, then to the first of the one before
            let from = if at > 0 && l(at - 1) == l(at) { at } else { at.saturating_sub(1) };
            (0..=from).rev().take_while(|i| l(*i) == l(from)).last().unwrap_or(0)
        };
        self.moved();
    }
    fn say(&mut self, t: impl Into<String>) {
        self.toast = Some((t.into(), Instant::now()));
    }
    fn watch(&mut self) {
        let Some(c) = self.shown.get(self.l.at).cloned() else { return };
        self.screen.off();
        self.pause.store(true, Ordering::Relaxed);
        tune::service::hush();
        save(&dir().join("last.txt"), &c.name);
        // the servers that answered first
        let mut urls = c.urls.clone();
        if let Some(a) = self.all.iter().find(|a| a.name == c.name) {
            urls.extend(a.urls.iter().filter(|u| !c.urls.contains(u)).cloned());
        }
        urls.sort_by_key(|u| self.checked.get(u) == Some(&false));
        let ok = urls.iter().take(3).any(|u| {
            let r = play(&Play { path: u.clone(), title: c.name.clone(), stream: true, key: c.key.clone(), ..Play::default() });
            self.checked.insert(u.clone(), !r.failed);
            !r.failed
        });
        self.pause.store(false, Ordering::Relaxed);
        if !ok {
            self.say(format!("«{}» сейчас не отвечает", c.name));
        }
        self.moved();
    }
    fn star(&mut self) {
        let Some(c) = self.shown.get(self.l.at).cloned() else { return };
        if self.is_fav(&c) {
            self.fav.retain(|f| f.name != c.name && !c.urls.contains(&f.urls[0]));
        } else {
            self.fav.push(c);
            self.fav.sort_by_cached_key(|c| order(&c.name));
        }
        if !save_favourites(&self.fav) {
            self.say("Не получилось записать: проверьте карту");
        }
        if self.tab == 0 && self.query.is_empty() {
            self.fill();
        }
    }
}

impl App for Tv {
    fn key(&mut self, g: &mut G, k: K) {
        if let Some(p) = &mut self.pick {
            let n = COUNTRIES.len();
            match k {
                K::Up => p.go(-1, n),
                K::Down => p.go(1, n),
                K::Left | K::L1 => p.go(-8, n),
                K::Right | K::R1 => p.go(8, n),
                K::A => {
                    self.country = COUNTRIES[p.at].0.into();
                    self.pick = None;
                    save(&dir().join("country.txt"), &self.country);
                    (self.query, self.tab, self.l) = (String::new(), 1, List::default());
                    self.load();
                    self.tab = 1;
                    self.fill();
                }
                K::B | K::Start => self.pick = None,
                _ => {}
            }
            return;
        }
        let n = self.shown.len();
        match k {
            K::Up | K::Down => {
                self.l.go(if k == K::Up { -1 } else { 1 }, n);
                self.moved();
            }
            K::Left => self.letter(-1),
            K::Right => self.letter(1),
            K::L1 | K::R1 => {
                let t = self.tabs.len();
                self.tab = (self.tab + if k == K::L1 { t - 1 } else { 1 }) % t;
                (self.query, self.l) = (String::new(), List::default());
                self.fill();
            }
            K::A => {
                self.watch();
                g.dirty = true;
            }
            K::Y => self.star(),
            K::X => {
                if let Some(q) = keyboard("Название канала", &self.query) {
                    (self.query, self.l) = (q.trim().into(), List::default());
                    self.fill();
                }
            }
            K::Start => self.pick = Some(List { at: COUNTRIES.iter().position(|c| c.0 == self.country).unwrap_or(0), ..List::default() }),
            K::B if !self.query.is_empty() => {
                self.query.clear();
                self.fill();
            }
            K::B => g.quit = true,
            _ => {}
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let mut new = false;
        while let Ok((n, i, frame)) = self.screen.rx.try_recv() {
            if n == self.screen.no.load(Ordering::Relaxed) {
                self.pic = i.map(|i| (Arc::new(i), frame));
                new = true;
            }
        }
        if let Some(Ok(r)) = self.wait.as_ref().map(|w| w.try_recv()) {
            self.wait = None;
            new = true;
            match r {
                Some(t) => {
                    save(&self.cache("m3u"), &t);
                    let at = self.shown.get(self.l.at).map(|c| c.name.clone());
                    self.all = parse(&t, &self.country);
                    self.make_tabs();
                    self.fill();
                    self.go_to(&at.unwrap_or_default());
                    self.start_check();
                }
                None if self.all.is_empty() => self.say("Список каналов не загрузился. Проверьте Wi-Fi"),
                None => self.start_check(),
            }
        }
        if let Some((rx, done, all)) = &mut self.check {
            let was = *done;
            for (u, ok) in rx.try_iter() {
                self.checked.insert(u, ok);
                *done += 1;
            }
            new |= was * 50 / *all != *done * 50 / *all;
            if *done >= *all {
                self.check = None;
                // when nearly nothing answers, it is our own network
                if self.checked.values().filter(|o| **o).count() * 12 < self.checked.len() {
                    self.checked.clear();
                }
                let t: String = self.checked.iter().map(|(u, o)| format!("{} {u}\n", *o as u8)).collect();
                save(&self.cache("ok"), &t);
                let (at, pic) = (self.shown.get(self.l.at).map(|c| c.name.clone()), self.pic.take());
                self.fill();
                let at = at.unwrap_or_default();
                self.go_to(&at);
                if self.shown.get(self.l.at).is_some_and(|c| c.name == at) {
                    self.pic = pic;
                }
                new = true;
            }
        }
        if self.toast.as_ref().is_some_and(|t| t.1.elapsed().as_secs() >= 4) {
            self.toast = None;
            new = true;
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        let c = case(g);
        let land = COUNTRIES.iter().find(|x| x.0 == self.country).map_or("", |x| x.1);
        if let Some(p) = &mut self.pick {
            g.ground(2, |g| c.body(g));
            c.head(g, "Онлайн-ТВ", "Страна");
            c.wide(g, p, COUNTRIES.len(), &mut |i| (COUNTRIES[i].1.into(), String::new(), COUNTRIES[i].0 == self.country));
            return g.foot(&[("b", "Назад")], &[("dpad_updown", "Выбрать"), ("a", "Показать")]);
        }
        g.ground(1, |g| {
            c.body(g);
            // the set: a light edge, a black bezel, a dark tube
            let (a, b) = if g.light { (0xCFCCC2, 0xF6F4EE) } else { (0x111110, 0x3A3A38) };
            let p = rr(508., 158., 468., 326., 36.).unwrap();
            g.fill(&p, G::linear((0., 158.), (0., 484.), &[(0., rgb(a)), (1., rgb(b))]));
            g.round(512., 162., 460., 318., 32., rgb(0x0B0B0B));
            let p = rr(528., 178., 428., 286., 34.).unwrap();
            g.fill(&p, G::radial((742., 321.), 280., &[(0., rgb(0x2A2C2E)), (1., rgb(0x141516))]));
        });
        let n = self.shown.len();
        let mut sub = if !self.query.is_empty() {
            format!("«{}», {}", self.query, n)
        } else if self.tab == 0 {
            if n > 0 { count(n as u64, "канал", "канала", "каналов") } else { String::new() }
        } else if n > 0 {
            format!("{land}, {}", count(n as u64, "канал", "канала", "каналов"))
        } else {
            land.into()
        };
        if let Some((_, d, a)) = &self.check {
            sub += &format!(", проверено {}{NB}%", d * 100 / a);
        }
        let room = g.status(true) - 54.;
        let w = g.text(30, "Онлайн-ТВ", 30., 36., c.tx, Al::L);
        g.fit(26, &sub, 48. + w, 36., room - w - 18., c.mu, Al::L);
        // the groups
        let ws: Vec<f32> = self.tabs.iter().map(|t| g.width(26, t)).collect();
        let kw = 47.;
        for (name, x) in [("l1", 48.), ("r1", 976. - kw)] {
            if let Some(i) = g.key_img(name, 32) {
                g.img(&i, (x + (kw - i.w as f32) / 2.) as i32, 104 - i.h as i32 / 2);
            }
        }
        let gap = (928. - 2. * kw - ws.iter().sum::<f32>()) / (ws.len() as f32 + 1.);
        let mut x = 48. + kw + gap;
        for (i, t) in self.tabs.clone().iter().enumerate() {
            let on = i == self.tab && self.query.is_empty();
            g.text(26, t, x, 104., if on { c.tx } else { c.mu }, Al::L);
            if on {
                g.round(x, 125., ws[i], 4., 2., c.or);
            }
            x += ws[i] + gap;
        }
        // the channels
        let top = self.l.window(ROWS, n);
        let mut was = None;
        for i in top..n.min(top + ROWS) {
            let ch = &self.shown[i];
            let cy = 180. + 56. * (i - top) as f32;
            let l = order(&ch.name).1.chars().next().map(|c| if c.is_alphabetic() { c.to_uppercase().next().unwrap_or(c) } else { '#' });
            if l != was {
                g.text(24, &l.unwrap_or('#').to_string(), 48., cy, c.mu, Al::L);
                was = l;
            }
            let cur = i == self.l.at;
            let fav = self.is_fav(ch);
            let w = g.fit(30, &ch.name, 94., cy, if fav { 356. } else { 384. }, if cur { c.tx } else { c.mu }, Al::L);
            if fav {
                g.circle(94. + w + 20., cy, 6., c.or);
            }
            if cur {
                g.round(78., cy - 15., 4., 30., 2., c.or);
            }
        }
        // the tube
        if let Some((i, frame)) = &self.pic {
            if *frame {
                g.img_r(i, 528, 178, 34.);
            } else {
                // a logo is made for a light page or for a dark one: a grey ground takes both
                let p = rr(528., 178., 428., 286., 34.).unwrap();
                g.fill(&p, G::radial((742., 321.), 280., &[(0., rgb(0x9A9DA1)), (1., rgb(0x5D6064))]));
                g.img(i, 742 - i.w as i32 / 2, 321 - i.h as i32 / 2);
            }
        }
        for y in 0..94 {
            g.rect(if y < 6 || y > 88 { 546. } else { 529. }, 180. + 3. * y as f32, if !(6..=88).contains(&y) { 392. } else { 426. }, 1., C(0, 0.13));
        }
        let p = rr(528., 178., 428., 286., 34.).unwrap();
        let glass = [(0., C(0xFFFFFF, 0.2)), (0.26, C(0xFFFFFF, 0.04)), (0.27, C(0xFFFFFF, 0.)), (1., C(0xFFFFFF, 0.))];
        g.fill(&p, G::linear((600., 178.), (780., 480.), &glass));
        g.fill(&p, G::radial((742., 321.), 290., &[(0., C(0, 0.)), (0.68, C(0, 0.)), (1., C(0, 0.55))]));
        g.stroke(&p, 2., C(0, 0.7));
        match self.shown.get(self.l.at).cloned() {
            Some(ch) => {
                let y = g.title(&[52, 44, 36], &ch.name, 512., 512., 464., 1, c.tx);
                let mut s = group(&ch.group).to_string();
                if self.is_fav(&ch) {
                    s = if s.is_empty() { "В любимых".into() } else { format!("{s}, в{NB}любимых") };
                }
                g.text(26, &s, 514., y + 28., c.mu, Al::L);
            }
            None => {
                let (t, s) = if self.wait.is_some() {
                    ("Загружаю", "Список каналов придёт через несколько секунд")
                } else if !self.query.is_empty() {
                    ("Не нашлось", "Попробуйте другое название")
                } else if self.tab == 0 {
                    ("Пусто", "Нажмите Y на канале, и он появится здесь")
                } else {
                    ("Нет каналов", "Проверьте Wi-Fi и откройте программу ещё раз")
                };
                let y = g.title(&[52], t, 512., 512., 464., 1, c.tx);
                g.para(26, 0., s, 514., y + 10., 450., 34., 2, c.mu);
            }
        }
        let b = if self.query.is_empty() { "Выйти" } else { "Сбросить" };
        g.foot(&[("b", b)], &[("start", "Страна"), ("x", "Найти"), ("y", "Любимый"), ("dpad_leftright", "Буква"), ("a", "Смотреть")]);
        if let Some((t, _)) = &self.toast {
            g.toast(t);
        }
    }
}

app!(Tv::new);
