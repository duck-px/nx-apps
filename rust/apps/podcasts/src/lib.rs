//! "Подкасты": a reel-to-reel tape recorder. A pause, LEFT/RIGHT 30 s, X speed, Y episodes, once more Y shows,
//! X there finds new ones. An episode is downloaded first, then the firmware's music service plays it.
mod reel;
mod store;
use kit::*;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};
use store::*;
use tune::*;

const LIST: &str = "podcast.m3u";
const SPEEDS: [(f32, &str); 4] = [(1., "1×"), (1.25, "1,25×"), (1.5, "1,5×"), (2., "2×")];

#[derive(PartialEq, Clone, Copy)]
enum View {
    Deck,
    Episodes,
    Shows,
    Found,
    Ask, // unsubscribe?
}
enum Msg {
    Found(Option<Vec<Show>>),
    Feed(Show, Option<(Show, Vec<Ep>)>),
}
/// An episode on its way to the card.
struct Load {
    show: Show,
    ep: Ep,
    file: PathBuf,
    child: std::process::Child,
    then_play: bool,
    again: bool,
}
/// What is on the deck.
#[derive(Clone)]
struct Now {
    show: Show,
    ep: Ep,
}
struct Pod {
    view: View,
    shows: Vec<Show>,
    sl: List,
    show: usize, // whose episodes are listed
    eps: Vec<Ep>,
    el: List,
    found: Vec<Show>,
    fl: List,
    found_name: String,
    wait: Option<(String, Instant)>, // the network works
    now: Option<Now>,
    load: Option<Load>,
    queue: Vec<(Show, Ep, bool)>,
    places: Places,
    speed: usize,
    svc: Service,
    s: Snap,
    want: Option<Instant>,
    saved: Instant,
    turn: f32,
    fed: Instant,
    toast: Option<(String, Instant)>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
}

fn json_shows(b: &[u8]) -> Option<Vec<Show>> {
    let v: serde_json::Value = serde_json::from_slice(b).ok()?;
    let t = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let show = |v: &serde_json::Value| Show {
        url: t(v, "feedUrl"),
        itunes: v["collectionId"].as_u64().map(|i| i.to_string()).unwrap_or_default(),
        title: cut(&t(v, "collectionName"), 256),
        author: cut(&t(v, "artistName"), 128),
        art: t(v, "artworkUrl600"),
        ..Show::default()
    };
    Some(v["results"].as_array()?.iter().map(show).filter(|s| s.url.starts_with("http") && s.url.len() < 512 && !s.title.is_empty()).collect())
}
fn search(q: &str) -> Option<Vec<Show>> {
    json_shows(&net::get(&format!("https://itunes.apple.com/search?term={}&media=podcast&country=RU&limit=50", net::escape(q)), 4 << 20)?)
}
fn chart() -> Option<Vec<Show>> {
    let b = net::get("https://rss.marketingtools.apple.com/api/v2/ru/podcasts/top/50/podcasts.json", 2 << 20)?;
    let v: serde_json::Value = serde_json::from_slice(&b).ok()?;
    let ids: Vec<&str> = v["feed"]["results"].as_array()?.iter().filter_map(|r| r["id"].as_str()).filter(|i| i.bytes().all(|c| c.is_ascii_digit())).collect();
    let all = json_shows(&net::get(&format!("https://itunes.apple.com/lookup?id={}", ids.join(",")), 4 << 20)?)?;
    // in the order of the chart; shows without a feed are only for those who pay
    Some(ids.iter().filter_map(|i| all.iter().find(|s| s.itunes == *i).cloned()).collect())
}
fn audio(url: &str) -> &'static str {
    let e = media::ext(Path::new(url.split(['?', '#']).next().unwrap_or("")));
    ["mp3", "m4a", "ogg", "opus", "aac"].into_iter().find(|x| *x == e).unwrap_or("mp3")
}

impl Pod {
    fn new(_g: &mut G) -> Pod {
        let (tx, rx) = channel();
        let app = json(&dir().join("app.json"));
        let mut p = Pod {
            view: View::Shows,
            shows: shows(),
            sl: List::default(),
            show: 0,
            eps: Vec::new(),
            el: List::default(),
            found: Vec::new(),
            fl: List::default(),
            found_name: String::new(),
            wait: None,
            now: None,
            load: None,
            queue: Vec::new(),
            places: Places::read(),
            speed: (app["speed"].as_u64().unwrap_or(0) as usize).min(3),
            svc: Service::new(),
            s: Snap::default(),
            want: None,
            saved: Instant::now(),
            turn: 0.,
            fed: Instant::now(),
            toast: None,
            tx,
            rx,
        };
        for _ in 0..12 {
            p.s = p.svc.snap();
            if p.s.connected {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        // the episode of the last time
        let (url, guid) = (app["feed"].as_str().unwrap_or(""), app["guid"].as_str().unwrap_or(""));
        if let Some(i) = p.shows.iter().position(|s| s.url == url) {
            p.open(i);
            if let Some(e) = p.eps.iter().find(|e| e.guid == guid && !e.file.as_os_str().is_empty()).cloned() {
                p.el.at = p.eps.iter().position(|x| x.guid == e.guid).unwrap_or(0);
                // the service went on without us
                let left = p.places.get(url, guid);
                if !(p.s.source == Source::Local && p.s.file == e.file) && p.s.connected {
                    match service_place(&e.file) {
                        Some(ms) => p.places.set(url, guid, ms / 1000),
                        None if e.sec >= 1260 && left > 60 && app["playing"] == true => p.places.set(url, guid, -1),
                        None => {}
                    }
                }
                p.now = Some(Now { show: p.shows[i].clone(), ep: e });
                p.view = View::Deck;
            }
        } else if p.shows.is_empty() {
            p.look(None);
        }
        p
    }
    fn say(&mut self, t: impl Into<String>) {
        self.toast = Some((t.into(), Instant::now()));
    }
    fn ours(&self) -> bool {
        self.now.as_ref().is_some_and(|n| self.s.source == Source::Local && self.s.file == n.ep.file)
    }
    /// The chart, or a search.
    fn look(&mut self, q: Option<String>) {
        self.view = View::Found;
        self.found.clear();
        self.fl = List::default();
        self.found_name = q.as_ref().map_or("Популярное".into(), |q| format!("«{q}»"));
        self.wait = Some((if q.is_some() { "Ищу…" } else { "Загружаю список…" }.into(), Instant::now()));
        let tx = self.tx.clone();
        std::thread::spawn(move || tx.send(Msg::Found(q.map_or_else(chart, |q| search(&q)))));
    }
    fn fetch(&self, s: Show) {
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let f = net::get(&s.url, 48 << 20).and_then(|b| feed(&b));
            tx.send(Msg::Feed(s, f))
        });
    }
    /// The episodes of a show; fresh ones come when the last look was over an hour ago.
    fn open(&mut self, i: usize) {
        self.show = i;
        self.sl.at = i;
        self.eps = episodes(&self.shows[i].id);
        self.el = List::default();
        self.view = View::Episodes;
        if unix(SystemTime::now()) - self.shows[i].updated > 3600 || self.eps.is_empty() {
            if self.eps.is_empty() {
                self.wait = Some(("Загружаю выпуски…".into(), Instant::now()));
            }
            self.fetch(self.shows[i].clone());
        }
    }
    fn got(&mut self, m: Msg) {
        match m {
            Msg::Found(r) => {
                if self.view != View::Found {
                    return;
                }
                self.wait = None;
                match r {
                    Some(v) => self.found = v,
                    None => self.say("Каталог подкастов не отвечает. Проверьте Wi-Fi"),
                }
            }
            Msg::Feed(s, None) => {
                self.wait = None;
                if self.shows.get(self.show).is_none_or(|x| x.url != s.url) || self.eps.is_empty() {
                    self.say(format!("«{}» не отвечает. Проверьте Wi-Fi", s.title));
                }
            }
            Msg::Feed(s, Some((f, v))) => {
                self.wait = None;
                let i = match self.shows.iter().position(|x| x.url == s.url) {
                    Some(i) => i,
                    None if self.view != View::Found => return, // changed their mind
                    None => {
                        if v.is_empty() {
                            return self.say("В этом подкасте нет выпусков со звуком");
                        }
                        let id = show_id(&s.itunes, &s.url);
                        self.shows.push(Show { id, ..s });
                        self.say("Подкаст добавлен");
                        self.view = View::Episodes;
                        self.shows.len() - 1
                    }
                };
                let id = self.shows[i].id.clone();
                let open = self.view != View::Shows && (self.show == i || self.view == View::Episodes && self.eps.is_empty()) || self.now.is_none();
                let old = episodes(&id);
                let (v, new) = merge(&old, v);
                let ok = save_episodes(&id, &v);
                let x = &mut self.shows[i];
                (x.count, x.new, x.updated) = (v.len(), new, unix(SystemTime::now()));
                if !f.title.is_empty() {
                    x.title = f.title;
                }
                if !(save_shows(&self.shows) && ok) {
                    self.say("Не получилось записать: проверьте карту");
                }
                if self.view == View::Episodes && (open || self.show != i && old.is_empty()) {
                    let at = self.eps.get(self.el.at).map(|e| e.guid.clone());
                    self.show = i;
                    self.sl.at = i;
                    self.el.at = at.and_then(|g| v.iter().position(|e| e.guid == g)).unwrap_or(0);
                    self.eps = v;
                }
            }
        }
    }
    // ---------------------------------------------------------------- playing
    fn put_on(&mut self, show: Show, ep: Ep) {
        self.note(true);
        self.now = Some(Now { show, ep });
        self.play();
    }
    fn play(&mut self) {
        let Some(n) = self.now.clone() else { return };
        if !n.ep.file.is_file() {
            return self.say("Этого выпуска больше нет на карте. Скачайте его заново");
        }
        if self.s.vinyl != 0 {
            self.svc.send(Cmd::Vinyl(0));
        }
        if !tune::service::play_files(&self.svc, LIST, std::slice::from_ref(&n.ep.file), 0) {
            return self.say("Не получилось записать список: проверьте карту");
        }
        let at = self.places.get(&n.show.url, &n.ep.guid).max(0);
        if service_place(&n.ep.file).is_some() || at > 5 {
            self.svc.send(Cmd::Seek(at * 1000));
        }
        self.svc.send(Cmd::Repeat(false));
        if self.speed > 0 {
            self.svc.send(Cmd::Speed(SPEEDS[self.speed].0));
        }
        self.want = Some(Instant::now());
        self.view = View::Deck;
        // no longer new
        let mut v = episodes(&n.show.id);
        if let Some(e) = v.iter_mut().find(|e| e.guid == n.ep.guid && e.new) {
            e.new = false;
            save_episodes(&n.show.id, &v);
            if let Some(s) = self.shows.iter_mut().find(|s| s.url == n.show.url) {
                s.new = s.new.saturating_sub(1);
            }
            save_shows(&self.shows);
            if self.shows.get(self.show).is_some_and(|s| s.url == n.show.url) {
                self.eps = v;
            }
        }
        self.remember(true);
    }
    fn remember(&self, playing: bool) {
        let (f, g) = self.now.as_ref().map_or(("", ""), |n| (n.show.url.as_str(), n.ep.guid.as_str()));
        put(&dir().join("app.json"), &serde_json::json!({"feed": f, "guid": g, "speed": self.speed, "playing": playing}));
    }
    /// Writes the place down.
    fn note(&mut self, force: bool) {
        if !self.ours() || self.want.is_some() || (!force && self.saved.elapsed().as_secs() < 20) {
            return;
        }
        self.saved = Instant::now();
        let n = self.now.clone().unwrap();
        let (pos, len) = (self.s.pos / 1000, self.s.len / 1000);
        let at = if len > 60 && pos >= len - 20 { -1 } else { pos };
        if self.places.get(&n.show.url, &n.ep.guid) != at {
            self.places.set(&n.show.url, &n.ep.guid, at);
        }
    }
    // ---------------------------------------------------------------- downloads
    fn fetch_ep(&mut self, show: Show, ep: Ep, play: bool) {
        if let Some(l) = &mut self.load {
            if l.ep.guid == ep.guid {
                l.then_play |= play;
                return;
            }
        }
        if let Some(q) = self.queue.iter_mut().find(|q| q.1.guid == ep.guid) {
            q.2 |= play;
            return;
        }
        // the last one asked for is the one to be played
        if play {
            self.queue.iter_mut().for_each(|q| q.2 = false);
            if let Some(l) = &mut self.load {
                l.then_play = false;
            }
        }
        self.queue.push((show, ep, play));
        self.next_load(false);
    }
    fn next_load(&mut self, again: bool) {
        if self.load.is_some() || self.queue.is_empty() {
            return;
        }
        let (show, ep, then_play) = self.queue.remove(0);
        let d = card().join("Podcasts").join(file_name(&show.title));
        let _ = std::fs::create_dir_all(&d);
        let mut file = d.join(format!("{}.{}", file_name(&ep.title), audio(&ep.url)));
        // two episodes of the same name
        if file.exists() {
            file = d.join(format!("{} {}.{}", file_name(&ep.title), &show_id("", &ep.guid)[..6], audio(&ep.url)));
        }
        match net::download(&ep.url, &net::part(&file)) {
            Some(child) => {
                stay_awake(true);
                self.load = Some(Load { show, ep, file, child, then_play, again })
            }
            None => self.say("Не получилось начать загрузку"),
        }
    }
    fn watch_load(&mut self) -> bool {
        let Some(l) = &mut self.load else { return false };
        let Ok(Some(st)) = l.child.try_wait() else { return false };
        let l = self.load.take().unwrap();
        let part = net::part(&l.file);
        let have = std::fs::metadata(&part).map_or(0, |m| m.len());
        // 22: the server has nothing more to add to a whole file
        let whole = have > 100_000 && (st.success() || (st.code() == Some(22) && l.ep.bytes == have));
        if whole && std::fs::rename(&part, &l.file).is_ok() {
            let mut v = episodes(&l.show.id);
            let mut ep = l.ep.clone();
            ep.file = l.file.clone();
            if let Some(e) = v.iter_mut().find(|e| e.guid == ep.guid) {
                e.file = ep.file.clone();
                if e.sec == 0 {
                    e.sec = media::read(&e.file).ms / 1000;
                    ep.sec = e.sec;
                }
            }
            save_episodes(&l.show.id, &v);
            if self.shows.get(self.show).is_some_and(|s| s.url == l.show.url) {
                self.eps = v;
            }
            if l.then_play {
                self.put_on(l.show, ep);
            } else {
                self.say(format!("Скачано: {}", l.ep.title));
            }
        } else if !l.again && matches!(st.code(), Some(33 | 22 | 36)) {
            // this server cannot go on from the middle: from the beginning then
            let _ = std::fs::remove_file(&part);
            self.queue.insert(0, (l.show, l.ep, l.then_play));
            self.next_load(true);
        } else {
            self.say(if st.code() == Some(23) { "На карте нет места" } else { "Загрузка прервалась. Нажмите ещё раз, она продолжится" });
        }
        self.next_load(false);
        if self.load.is_none() {
            stay_awake(false);
        }
        true
    }
    fn stop_load(&mut self) {
        self.queue.clear();
        if let Some(mut l) = self.load.take() {
            let _ = l.child.kill();
            let _ = l.child.wait();
            stay_awake(false);
        }
    }
    /// "34 %" of the episode on its way, "ждёт" of one in the queue.
    fn percent(&self, guid: &str) -> Option<String> {
        if let Some(l) = self.load.as_ref().filter(|l| l.ep.guid == guid) {
            let have = std::fs::metadata(net::part(&l.file)).map_or(0, |m| m.len());
            return Some(if l.ep.bytes > have { format!("{}{NB}%", have * 100 / l.ep.bytes) } else { size(have) });
        }
        self.queue.iter().any(|q| q.1.guid == guid).then(|| "ждёт".into())
    }
    fn delete(&mut self, i: usize) {
        let e = self.eps[i].clone();
        if self.now.as_ref().is_some_and(|n| n.ep.guid == e.guid) {
            if self.ours() {
                self.note(true);
                self.svc.send(Cmd::Stop);
            }
            self.now = None;
        }
        if std::fs::remove_file(&e.file).is_err() && e.file.exists() {
            return self.say("Не получилось удалить: проверьте карту");
        }
        self.eps[i].file = PathBuf::new();
        save_episodes(&self.shows[self.show].id, &self.eps);
        self.say("Файл удалён, выпуск остался в списке");
    }
    fn unsubscribe(&mut self) {
        let i = self.sl.at;
        let s = self.shows.remove(i);
        if self.now.as_ref().is_some_and(|n| n.show.url == s.url) {
            if self.ours() {
                self.svc.send(Cmd::Stop);
            }
            self.now = None;
        }
        self.queue.retain(|q| q.0.url != s.url);
        for e in episodes(&s.id).iter().filter(|e| e.file.starts_with(card().join("Podcasts"))) {
            let _ = std::fs::remove_file(&e.file);
            if let Some(d) = e.file.parent() {
                let _ = std::fs::remove_dir(d); // when it is empty
            }
        }
        let _ = std::fs::remove_file(dir().join(&s.id).join("episodes.json"));
        save_shows(&self.shows);
        (self.show, self.eps) = (0, Vec::new());
        self.sl.at = i.min(self.shows.len().saturating_sub(1));
        self.view = View::Shows;
    }
    fn place(&self) -> (i64, i64) {
        let Some(n) = &self.now else { return (0, 0) };
        if self.ours() && self.want.is_none() {
            return (self.s.pos, self.s.len);
        }
        let len = n.ep.sec as i64 * 1000;
        (self.places.get(&n.show.url, &n.ep.guid).max(0) * 1000, len)
    }
}

fn move_by(k: K, page: isize) -> Option<isize> {
    Some(match k {
        K::Up => -1,
        K::Down => 1,
        K::Left | K::L1 => -page,
        K::Right | K::R1 => page,
        _ => return None,
    })
}
impl App for Pod {
    fn key(&mut self, g: &mut G, k: K) {
        match self.view {
            View::Deck => match k {
                K::A => {
                    if self.ours() {
                        self.note(true);
                        self.remember(!self.s.playing);
                        self.svc.send(Cmd::Toggle)
                    } else {
                        self.play()
                    }
                }
                K::Left | K::Right | K::L1 | K::R1 if self.ours() && self.s.len > 0 => {
                    let by = if matches!(k, K::Left | K::Right) { 30_000 } else { 120_000 };
                    let to = self.s.pos + if matches!(k, K::Left | K::L1) { -by } else { by };
                    self.svc.send(Cmd::Seek(to.clamp(0, self.s.len - 1000)));
                }
                K::X => {
                    self.speed = (self.speed + 1) % 4;
                    self.remember(self.s.playing);
                    if self.ours() {
                        self.svc.send(Cmd::Speed(SPEEDS[self.speed].0));
                    }
                }
                K::Y | K::Up | K::Down => {
                    let n = self.now.clone();
                    match n.and_then(|n| self.shows.iter().position(|s| s.url == n.show.url).map(|i| (i, n))) {
                        Some((i, n)) => {
                            if self.show != i || self.eps.is_empty() {
                                self.open(i);
                            }
                            self.view = View::Episodes;
                            self.el.at = self.eps.iter().position(|e| e.guid == n.ep.guid).unwrap_or(0);
                        }
                        None => self.view = View::Shows,
                    }
                }
                K::B => g.quit = true,
                _ => {}
            },
            View::Episodes => {
                if let Some(by) = move_by(k, 6) {
                    return self.el.go(by, self.eps.len());
                }
                match k {
                    K::A if !self.eps.is_empty() => {
                        let (s, e) = (self.shows[self.show].clone(), self.eps[self.el.at].clone());
                        if e.file.is_file() {
                            self.put_on(s, e);
                        } else {
                            self.fetch_ep(s, e, true);
                        }
                    }
                    K::X if !self.eps.is_empty() => {
                        let e = self.eps[self.el.at].clone();
                        if e.file.is_file() {
                            self.delete(self.el.at);
                        } else if self.percent(&e.guid).is_some() {
                            self.queue.retain(|q| q.1.guid != e.guid);
                            if self.load.as_ref().is_some_and(|l| l.ep.guid == e.guid) {
                                let q = std::mem::take(&mut self.queue);
                                self.stop_load();
                                self.queue = q;
                                self.next_load(false);
                            }
                        } else {
                            self.fetch_ep(self.shows[self.show].clone(), e, false);
                        }
                    }
                    K::Y => self.view = View::Shows,
                    K::B => {
                        self.wait = None;
                        self.view = if self.now.is_some() { View::Deck } else { View::Shows }
                    }
                    _ => {}
                }
            }
            View::Shows => {
                if let Some(by) = move_by(k, 8) {
                    return self.sl.go(by, self.shows.len());
                }
                match k {
                    K::A if !self.shows.is_empty() => self.open(self.sl.at),
                    K::X => self.look(None),
                    K::Y if !self.shows.is_empty() => self.view = View::Ask,
                    K::B => {
                        if self.now.is_some() {
                            self.view = View::Deck
                        } else {
                            g.quit = true
                        }
                    }
                    _ => {}
                }
            }
            View::Ask => match k {
                K::A => self.unsubscribe(),
                K::B => self.view = View::Shows,
                _ => {}
            },
            View::Found => {
                if let Some(by) = move_by(k, 8) {
                    return self.fl.go(by, self.found.len());
                }
                match k {
                    K::A if !self.found.is_empty() && self.wait.is_none() => {
                        let s = self.found[self.fl.at].clone();
                        if let Some(i) = self.shows.iter().position(|x| x.url == s.url) {
                            self.open(i);
                        } else {
                            self.wait = Some(("Загружаю выпуски…".into(), Instant::now()));
                            self.fetch(s);
                        }
                    }
                    K::X => {
                        if let Some(q) = keyboard("Название подкаста", "").map(|q| q.trim().to_string()).filter(|q| !q.is_empty()) {
                            self.look(Some(q));
                        }
                    }
                    K::B => {
                        self.wait = None;
                        if self.shows.is_empty() {
                            g.quit = true
                        } else {
                            self.view = View::Shows
                        }
                    }
                    _ => {}
                }
            }
        }
        if g.quit {
            self.note(true);
            self.remember(self.ours() && self.s.playing);
            self.stop_load();
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let old = std::mem::replace(&mut self.s, self.svc.snap());
        let mut new = old.playing != self.s.playing || old.pos / 1000 != self.s.pos / 1000 || old.file != self.s.file;
        while let Ok(m) = self.rx.try_recv() {
            self.got(m);
            new = true;
        }
        if self.want.is_some_and(|t| (!self.svc.busy() && t.elapsed().as_millis() > 300) || t.elapsed().as_secs() > 10) {
            self.want = None;
            new = true;
        }
        if self.svc.failed() {
            self.want = None;
            self.say(if self.s.connected { "Этот выпуск не играет" } else { "Музыкальная служба не отвечает. Перезагрузите приставку" });
            new = true;
        }
        new |= self.watch_load();
        self.note(old.playing && !self.s.playing);
        if self.toast.as_ref().is_some_and(|t| t.1.elapsed().as_secs() >= 4) {
            self.toast = None;
            new = true;
        }
        let ms = self.fed.elapsed().as_millis();
        if ms >= 66 {
            self.fed = Instant::now();
            // the reels turn while it plays: one turn in about four seconds
            if self.view == View::Deck && self.ours() && self.s.playing {
                self.turn += ms.min(200) as f32 * 0.0016;
                new = true;
            }
        }
        // the percents
        new | (self.load.is_some() && (unix_ms() / 500) % 2 == 0 && ms >= 66)
    }
    fn draw(&mut self, g: &mut G) {
        let c = case(g);
        if matches!(self.view, View::Deck | View::Episodes) {
            let (pos, len) = self.place();
            let done = if len > 0 { (pos as f32 / len as f32).clamp(0., 1.) } else { 0. };
            let step = (done * 50.).round();
            g.ground(10 + step as u32, |g| {
                c.body(g);
                c.scale(g);
                reel::still(g, &c, step / 50.);
            });
            reel::turning(g, &c, done, self.turn);
            c.needle(g, pos, len);
        } else {
            g.ground(2, |g| c.body(g));
        }
        match self.view {
            View::Deck => {
                let n = self.now.clone();
                let i = n.as_ref().filter(|n| self.shows.get(self.show).is_some_and(|s| s.url == n.show.url)).and_then(|n| self.eps.iter().position(|e| e.guid == n.ep.guid));
                c.head(g, "Подкасты", &i.map_or(String::new(), |i| format!("{} из{NB}{}", i + 1, self.eps.len())));
                if let Some(n) = n {
                    let y = {
                        let mut b = 80.;
                        for (px, lines) in [(56, 2), (48, 2), (40, 3), (34, 4), (30, 5)] {
                            if g.ty.wrap(&n.ep.title, px, -(px as f32) * 0.02, 392., 99).len() <= lines || px == 30 {
                                b = g.title(&[px], &n.ep.title, 586., 84., 392., lines, c.tx);
                                break;
                            }
                        }
                        b
                    };
                    let mut who = n.show.title.clone();
                    if let Some(l) = &self.load {
                        who = format!("Скачиваю выпуск, {}", self.percent(&l.ep.guid).unwrap_or_default());
                    }
                    g.fit(28, &who, 588., y + 28., 390., c.mu, Al::L);
                }
                for (i, (_, t)) in SPEEDS.iter().enumerate() {
                    let x = 623. + 104.7 * i as f32;
                    c.push(g, x, 375., 25., i == self.speed);
                    g.text(24, t, x, 429., if i == self.speed { c.tx } else { c.mu }, Al::C);
                }
                let pl = if self.want.is_some() || (self.ours() && self.s.playing) { "Пауза" } else { "Слушать" };
                g.foot(&[("b", "Выйти")], &[("y", "Выпуски"), ("x", "Скорость"), ("dpad_leftright", &format!("30{NB}с")), ("a", pl)]);
            }
            View::Episodes => {
                let s = self.shows[self.show].clone();
                let t = g.ty.fit(&s.title, 30, 0., 640.);
                c.head(g, &t, "");
                let now = self.now.as_ref().map(|n| n.ep.guid.clone());
                let rows: Vec<_> = {
                    let mut l = self.el.clone();
                    let top = l.window(7, self.eps.len());
                    self.eps.iter().enumerate().map(|(i, e)| {
                        if i < top || i >= top + 7 {
                            return Default::default();
                        }
                        let at = self.places.get(&s.url, &e.guid);
                        let v = match self.percent(&e.guid) {
                            Some(p) => p,
                            None if at < 0 => "слушали".into(),
                            None if at > 30 && e.sec as i64 > at => format!("−{}", clock(e.sec - at as u64)),
                            None if e.sec > 0 => clock(e.sec),
                            None => String::new(),
                        };
                        (e.title.clone(), v, now.as_ref() == Some(&e.guid))
                    }).collect()
                };
                c.list(g, 570., 408., &mut self.el, rows.len(), &mut |i| rows[i].clone());
                let e = self.eps.get(self.el.at);
                let (x, a) = match e {
                    Some(e) if !e.file.as_os_str().is_empty() => ("Удалить файл", "Слушать"),
                    Some(e) if self.percent(&e.guid).is_some() => ("Отменить", "Слушать"),
                    _ => ("Скачать", "Слушать"),
                };
                let r: &[Hint] = &[("y", "Подкасты"), ("x", x), ("a", a)];
                g.foot(&[("b", if self.now.is_some() { "К выпуску" } else { "Назад" })], if e.is_some() { r } else { &r[..1] });
            }
            View::Shows => {
                let n = self.shows.len();
                c.head(g, "Подкасты", &if n > 0 { count(n as u64, "подписка", "подписки", "подписок") } else { String::new() });
                if n == 0 {
                    c.empty(g, "Подписок пока нет", "Нажмите X, чтобы выбрать подкаст из популярных или найти по названию.");
                }
                let v: Vec<_> = self.shows.iter().map(|s| {
                    let w = if s.new > 0 { count(s.new as u64, "новый", "новых", "новых") } else if s.count == 0 { String::new() } else { count(s.count as u64, "выпуск", "выпуска", "выпусков") };
                    (s.title.clone(), w, self.now.as_ref().is_some_and(|n| n.show.url == s.url))
                }).collect();
                c.wide(g, &mut self.sl, n, &mut |i| v[i].clone());
                let r: &[Hint] = &[("x", "Найти новые"), ("y", "Отписаться"), ("a", "Открыть")];
                g.foot(&[("b", if self.now.is_some() { "К выпуску" } else { "Выйти" })], if n > 0 { r } else { &r[..1] });
            }
            View::Ask => {
                let t = self.shows[self.sl.at].title.clone();
                c.head(g, "Подкасты", "");
                c.empty(g, &format!("Отписаться от «{t}»?"), "Скачанные выпуски этого подкаста удалятся с карты.");
                g.foot(&[("b", "Нет")], &[("a", "Отписаться")]);
            }
            View::Found => {
                c.head(g, "Подкасты", &self.found_name.clone());
                let v = &self.found;
                if v.is_empty() && self.wait.is_none() {
                    c.empty(g, "Ничего не нашлось", "Нажмите X и попробуйте другое название. Если нет Wi-Fi, включите его в настройках.");
                }
                c.wide(g, &mut self.fl, v.len(), &mut |i| {
                    let mine = self.shows.iter().any(|s| s.url == v[i].url);
                    (v[i].title.clone(), if mine { "в подписках".into() } else { v[i].author.chars().take(24).collect::<String>().trim_end().into() }, false)
                });
                let r: &[Hint] = &[("x", "По названию"), ("a", "Подписаться")];
                g.foot(&[("b", if self.shows.is_empty() { "Выйти" } else { "Назад" })], if v.is_empty() { &r[..1] } else { r });
            }
        }
        if let Some((t, _)) = &self.wait {
            g.toast(t);
        } else if let Some((t, _)) = &self.toast {
            g.toast(t);
        }
    }
}
fn unix_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
}

app!(Pod::new);
