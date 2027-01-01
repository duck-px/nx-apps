//! "Радио": a receiver of the sixties. LEFT/RIGHT stations, L1/R1 the group buttons, A on and off, Y favourite,
//! X finds a station in the Radio Browser catalogue. The favourites are the stations of the old "Музыка".
use kit::*;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};
use tune::*;

const FAV_MAX: usize = 32; // as many as the music service reads
const SETTLE: Duration = Duration::from_millis(550);

#[derive(Clone, PartialEq, Debug)]
struct Station {
    name: String,
    url: String,
    genre: String,
    slogan: String,
}
fn parse(t: &str) -> Vec<Station> {
    let mut v: Vec<Station> = Vec::new();
    for l in t.lines() {
        let mut p = l.split('|').map(|s| s.trim().to_string());
        let (Some(name), Some(url)) = (p.next(), p.next()) else { continue };
        if !name.is_empty() && url.starts_with("http") && !v.iter().any(|s| s.url == url) {
            v.push(Station { name, url, genre: p.next().unwrap_or_default(), slogan: p.next().unwrap_or_default() });
        }
    }
    v
}
fn line(s: &Station) -> String {
    let c = |t: &str| t.replace(['|', '\n', '\r'], " ").trim().to_string();
    format!("{}|{}|{}|{}\n", c(&s.name), c(&s.url), c(&s.genre), c(&s.slogan))
}

struct Radio {
    all: Vec<Station>,
    fav: Vec<Station>,
    found: Vec<Station>,
    groups: Vec<String>, // "Все", "Любимые", three genres, or "Найдено"
    group: usize,
    at: usize,
    tune_at: Option<Instant>, // the knob stopped here: tune in soon
    on: bool,
    svc: Service,
    s: Snap,
    wait: Option<(String, Receiver<Option<Vec<u8>>>)>,
    toast: Option<(String, Instant)>,
}

fn fav_file() -> PathBuf {
    state().join("radio/stations.txt")
}
fn last_file() -> PathBuf {
    state().join("radio/last.txt")
}

impl Radio {
    fn new(_g: &mut G) -> Radio {
        let fav = parse(&std::fs::read_to_string(fav_file()).unwrap_or_default());
        let mut all = parse(include_str!("stations.txt"));
        for f in &fav {
            if !all.iter().any(|s| s.url == f.url) {
                all.push(f.clone());
            }
        }
        // the three genres with the most stations get buttons
        let mut g: Vec<(usize, String)> = Vec::new();
        for s in &all {
            match g.iter_mut().find(|x| x.1 == s.genre) {
                Some(x) => x.0 += 1,
                None if !s.genre.is_empty() => g.push((1, s.genre.clone())),
                None => {}
            }
        }
        // a button's name must fit under it
        g.retain(|x| x.1.chars().count() <= 10);
        g.sort_by_key(|x| std::cmp::Reverse(x.0));
        let groups = ["Все".to_string(), "Любимые".into()].into_iter().chain(g.into_iter().take(3).map(|x| x.1)).collect();
        let mut r = Radio {
            all,
            group: 0,
            fav,
            found: Vec::new(),
            groups,
            at: 0,
            tune_at: None,
            on: false,
            svc: Service::new(),
            s: Snap::default(),
            wait: None,
            toast: None,
        };
        let last = std::fs::read_to_string(last_file()).unwrap_or_default();
        let last = last.trim();
        if r.fav.iter().any(|s| s.url == last) {
            r.group = 1;
        }
        r.at = r.list().iter().position(|s| s.url == last).unwrap_or(0);
        for _ in 0..12 {
            r.s = r.svc.snap();
            if r.s.connected {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        // a receiver plays when it is switched on; one that plays already goes on
        r.on = r.s.source == Source::Radio && r.s.playing;
        if !r.on {
            r.tune_at = Some(Instant::now());
        }
        r
    }
    fn list(&self) -> Vec<&Station> {
        match self.group {
            0 => self.all.iter().collect(),
            1 => self.fav.iter().collect(),
            n if self.groups[n] == "Найдено" => self.found.iter().collect(),
            n => self.all.iter().filter(|s| s.genre == self.groups[n]).collect(),
        }
    }
    fn cur(&self) -> Option<Station> {
        self.list().get(self.at).map(|s| (*s).clone())
    }
    fn say(&mut self, s: &str) {
        self.toast = Some((s.into(), Instant::now()));
    }
    fn turn(&mut self, by: isize) {
        let n = self.list().len() as isize;
        if n > 0 {
            self.at = (self.at as isize + by).rem_euclid(n) as usize;
            self.tune_at = Some(Instant::now() + SETTLE);
        }
    }
    fn push(&mut self, by: isize) {
        let n = self.groups.len() as isize;
        let url = self.cur().map(|s| s.url);
        self.group = (self.group as isize + by).rem_euclid(n) as usize;
        // the same station when this group has it: nothing to tune
        match self.list().iter().position(|s| Some(&s.url) == url.as_ref()) {
            Some(i) => self.at = i,
            None => {
                self.at = 0;
                if !self.list().is_empty() {
                    self.tune_at = Some(Instant::now() + SETTLE);
                }
            }
        }
    }
    fn tune(&mut self) {
        self.tune_at = None;
        if let Some(s) = self.cur() {
            if s.url.len() >= 512 {
                return self.say("Адрес станции слишком длинный");
            }
            self.on = true;
            self.svc.send(Cmd::Radio(s.url.clone()));
            save(&last_file(), &s.url);
        }
    }
    fn star(&mut self) {
        let Some(s) = self.cur() else { return };
        if let Some(i) = self.fav.iter().position(|f| f.url == s.url) {
            self.fav.remove(i);
            if self.group == 1 {
                self.at = self.at.min(self.fav.len().saturating_sub(1));
            }
            self.say("Убрано из любимых");
        } else if self.fav.len() >= FAV_MAX {
            return self.say("В любимых может быть 32 станции");
        } else {
            if !self.all.iter().any(|a| a.url == s.url) {
                self.all.push(s.clone());
            }
            self.fav.push(s);
            self.say("Теперь в любимых");
        }
        let t: String = self.fav.iter().map(line).collect();
        if !save(&fav_file(), &t) {
            self.say("Не получилось записать: проверьте карту");
        }
    }
    fn find(&mut self) {
        let Some(q) = keyboard("Название станции", "").map(|q| q.trim().to_string()).filter(|q| !q.is_empty()) else { return };
        let u = format!("https://all.api.radio-browser.info/json/stations/search?name={}&hidebroken=true&order=votes&reverse=true&limit=60", net::escape(&q));
        self.wait = Some((q, net::get_later(u, 4 << 20)));
    }
    fn got(&mut self, q: String, b: Option<Vec<u8>>) {
        let Some(v) = b.and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else {
            return self.say("Каталог станций не отвечает. Проверьте Wi-Fi");
        };
        let mut found: Vec<Station> = Vec::new();
        for s in v.as_array().into_iter().flatten() {
            let t = |k: &str| s[k].as_str().unwrap_or("").replace('|', " ").split_whitespace().collect::<Vec<_>>().join(" ");
            let url = if t("url_resolved").is_empty() { t("url") } else { t("url_resolved") };
            if t("name").is_empty() || !url.starts_with("http") || found.iter().any(|f| f.url == url) {
                continue;
            }
            found.push(Station { name: t("name"), url, genre: t("tags").split(',').next().unwrap_or("").into(), slogan: t("country") });
        }
        if found.is_empty() {
            return self.say(&format!("Станция «{q}» не нашлась"));
        }
        self.found = found;
        self.groups.truncate(5);
        while self.groups.len() < 5 {
            self.groups.push(String::new());
        }
        self.groups[4] = "Найдено".into();
        (self.group, self.at) = (4, 0);
        self.tune();
    }
    fn mine(&self) -> bool {
        self.s.source == Source::Radio
    }
    fn words(&self) -> String {
        let Some(c) = self.cur() else { return String::new() };
        if self.tune_at.is_some() || self.svc.busy() {
            return "Настраиваюсь…".into();
        }
        if !self.on || !self.mine() {
            return "Выключено".into();
        }
        match self.s.radio {
            1 => "Соединяюсь…".into(),
            2 => "Набираю запас…".into(),
            4 => "Станция не отвечает. Попробуйте другую".into(),
            _ => {
                let same = |t: &str| t.is_empty() || fold(t) == fold(&c.name);
                match (same(&self.s.artist), same(&self.s.title)) {
                    (false, false) => format!("{}\n{}", self.s.artist, self.s.title),
                    (true, false) => self.s.title.clone(),
                    _ if !c.slogan.is_empty() && c.slogan != c.name => c.slogan,
                    _ => c.genre,
                }
            }
        }
    }
}

impl App for Radio {
    fn key(&mut self, g: &mut G, k: K) {
        if self.wait.is_some() {
            if k == K::B {
                self.wait = None;
            }
            return;
        }
        match k {
            K::Left | K::Down => self.turn(-1),
            K::Right | K::Up => self.turn(1),
            K::L1 => self.push(-1),
            K::R1 => self.push(1),
            K::A => {
                if self.on && self.tune_at.is_none() {
                    self.on = false;
                    self.svc.send(Cmd::Pause);
                } else {
                    self.tune()
                }
            }
            K::X => self.find(),
            K::Y => self.star(),
            K::B => g.quit = true,
            _ => {}
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let old = std::mem::replace(&mut self.s, self.svc.snap());
        let s = &self.s;
        let mut new = (old.radio, &old.title, &old.artist, old.connected) != (s.radio, &s.title, &s.artist, s.connected);
        if self.tune_at.is_some_and(|t| Instant::now() >= t) {
            self.tune();
            new = true;
        }
        if self.svc.failed() {
            self.on = false;
            self.say(if self.s.connected { "Станция не отвечает. Попробуйте другую" } else { "Музыкальная служба не отвечает. Перезагрузите приставку" });
            new = true;
        }
        if let Some((q, rx)) = &self.wait {
            if let Ok(b) = rx.try_recv() {
                let q = q.clone();
                self.wait = None;
                self.got(q, b);
                new = true;
            }
        }
        if self.toast.as_ref().is_some_and(|t| t.1.elapsed().as_secs() >= 3) {
            self.toast = None;
            new = true;
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        let c = case(g);
        g.ground(1, |g| {
            c.body(g);
            for y in 0..13 {
                for x in 0..13 {
                    c.hole(g, 56. + x as f32 * 28., 104. + y as f32 * 28., 6.5, false);
                }
            }
        });
        let list: Vec<Station> = self.list().into_iter().cloned().collect();
        let n = list.len();
        c.head(g, "Радио", &if n > 0 { format!("{} из{NB}{n}", self.at + 1) } else { String::new() });
        c.knob(g, 888., 184., 88., if n > 1 { self.at as f32 / (n - 1) as f32 } else { 0.5 });
        match list.get(self.at) {
            Some(s) => {
                let y = station(g, &s.name, c.tx);
                g.para(26, 0., &self.words(), 474., y + 8., 306., 36., 2, c.mu);
            }
            None => {
                station(g, "Пусто", c.tx);
                g.para(26, 0., "Нажмите Y на станции, и она появится здесь", 474., 192., 306., 36., 3, c.mu);
            }
        }
        // group buttons, spread by the width of their names
        let ws: Vec<f32> = self.groups.iter().map(|t| g.width(22, t).max(46.)).collect();
        let gap = (502. - ws.iter().sum::<f32>()) / (ws.len() as f32 - 1.);
        let mut x = 474.;
        for (i, t) in self.groups.clone().iter().enumerate() {
            let m = x + ws[i] / 2.;
            c.push(g, m, 367., 23., i == self.group);
            g.text(22, t, m, 417., if i == self.group { c.tx } else { c.mu }, Al::C);
            x += ws[i] + gap;
        }
        // the dial: twelve stations at a time
        let from = if n <= 12 { 0 } else { self.at.saturating_sub(5).min(n - 12) };
        for i in -2..=57 {
            let x = 86. + i as f32 * 15.5;
            let big = i % 5 == 0 && (0..=55).contains(&i);
            let (w, y, h) = if big { (2.5, 552., 26.) } else { (1.5, 560., 10.) };
            g.rect(x - 1., y, w, h, c.tx.a(if big { 1. } else { 0.55 }));
        }
        for i in 0..n.saturating_sub(from).min(12) {
            let (s, on) = (&list[from + i], from + i == self.at);
            let x = 86. + i as f32 * 77.5;
            let t = g.ty.fit(&brief(&s.name), 22, 0., 138.);
            let w = g.width(22, &t) / 2.;
            g.text(22, &t, x.clamp(30. + w, 994. - w), if i % 2 == 1 { 613. } else { 521. }, if on { c.or } else { c.mu }, Al::C);
            if on {
                g.round(x - 2., 540., 4., 52., 2., c.or);
            }
        }
        let fav = list.get(self.at).is_some_and(|s| self.fav.iter().any(|f| f.url == s.url));
        g.foot(
            &[("b", "Выйти")],
            &[("x", "Найти"), ("y", if fav { "Не любимая" } else { "В любимые" }), ("l1,r1", "Группы"), ("a", if self.on { "Пауза" } else { "Включить" })],
        );
        if let Some((q, _)) = &self.wait {
            g.toast(&format!("Ищу «{q}»… B отменяет"));
        } else if let Some((t, _)) = &self.toast {
            g.toast(t);
        }
    }
}
/// For the dial: "Радио Шансон" is "Шансон" there, "Record · 80-е" is "80-е".
fn brief(n: &str) -> String {
    let t = n.rsplit(" · ").next().unwrap_or(n);
    let v: Vec<&str> = t.split(' ').filter(|w| !["радио", "radio", "fm", "фм"].contains(&w.to_lowercase().as_str())).collect();
    if v.is_empty() { n.into() } else { v.join(" ") }
}
/// The name in one large line, or two smaller ones. Returns the bottom.
fn station(g: &mut G, name: &str, c: C) -> f32 {
    for px in [92, 76, 60, 50] {
        if g.ty.width(name, px, -(px as f32) * 0.02) <= 310. {
            g.text_t(px, -(px as f32) * 0.02, name, 470., 134., c, Al::L);
            return 184.;
        }
    }
    let w = g.ty.wrap(name, 44, -0.9, 310., 9).len();
    let (px, lines) = if w <= 2 { (44, 2) } else { (36, 3) };
    g.para(px, -0.8, name, 472., 88., 312., px as f32 * 1.1, lines, c)
}

app!(Radio::new);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dial() {
        assert_eq!((brief("Русское Радио"), brief("Record · Synthwave"), brief("Радио FM")), ("Русское".into(), "Synthwave".into(), "Радио FM".into()));
    }
    #[test]
    fn stations_file() {
        let v = parse(include_str!("stations.txt"));
        assert!(v.len() >= 20 && v.iter().all(|s| s.url.len() < 512));
        let again: String = v.iter().map(line).collect();
        assert_eq!(parse(&again), v);
        assert_eq!(parse("нет адреса\n|http://x\nA|ftp://x\nB|http://b\nB2|http://b").len(), 1);
    }
}
