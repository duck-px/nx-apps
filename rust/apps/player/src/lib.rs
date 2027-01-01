//! "Плеер": a CD player for the Music folder. A pause, LEFT/RIGHT songs, held L1/R1 10 s, X shuffle, Y the list,
//! B the folders. The sound comes from the firmware's music service and goes on when the player is closed.
use kit::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Instant;
use tune::media::{self, Media};
use tune::service::play_files;
use tune::*;

const EXTS: [&str; 12] = ["mp3", "m4a", "flac", "ogg", "opus", "wav", "aac", "mod", "xm", "s3m", "it", "m4b"];
const LIST: &str = "player.m3u";

struct Album {
    name: String,
    files: Vec<PathBuf>,
}
#[derive(PartialEq, Clone, Copy)]
enum View {
    Folders,
    Disc,
    Songs,
}
struct Player {
    view: View,
    albums: Vec<Album>, // the first one is everything
    al: List,
    now: Vec<PathBuf>, // what plays
    songs: List,
    name: String,
    svc: Service,
    s: Snap,
    spec: Spectrum,
    grid: Vec<u8>,
    tags: HashMap<PathBuf, Media>,
    rx: Option<Receiver<(PathBuf, Media)>>,
    art: Option<(PathBuf, Option<Arc<Img>>)>,
    art_no: u32,
    toast: Option<(String, Instant)>,
    fed: Instant,
    want: Option<(PathBuf, Instant)>, // the song asked for: shown before the service answers
}

fn walk(d: &Path, deep: u8, out: &mut Vec<Album>, root: &Path) {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let p = e.path();
        if p.is_dir() {
            dirs.push(p);
        } else if EXTS.contains(&media::ext(&p).as_str()) {
            files.push(p);
        }
    }
    let by = |a: &PathBuf, b: &PathBuf| natural(&a.to_string_lossy(), &b.to_string_lossy());
    files.sort_by(by);
    dirs.sort_by(by);
    if !files.is_empty() && d != root {
        out.push(Album { name: d.strip_prefix(root).unwrap_or(d).to_string_lossy().replace('/', ", "), files });
    } else if !files.is_empty() {
        out.push(Album { name: "Без папки".into(), files });
    }
    if deep > 0 {
        for p in dirs {
            walk(&p, deep - 1, out, root);
        }
    }
}
fn read_list(p: &Path, base: &Path) -> Vec<PathBuf> {
    let t = std::fs::read(p).unwrap_or_default();
    String::from_utf8_lossy(&t)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(['#', '\u{feff}']))
        .map(|l| base.join(l))
        .filter(|p| p.exists())
        .collect()
}
fn songs(n: usize) -> String {
    count(n as u64, "песня", "песни", "песен")
}

impl Player {
    fn new(_g: &mut G) -> Player {
        let root = card().join("Music");
        let mut albums = Vec::new();
        walk(&root, 5, &mut albums, &root);
        let all: Vec<PathBuf> = albums.iter().flat_map(|a| a.files.clone()).collect();
        // playlists of the old "Музыка" stay
        for e in std::fs::read_dir(state().join("playlists")).into_iter().flatten().flatten() {
            let p = e.path();
            if media::ext(&p) == "m3u" {
                let files = read_list(&p, &root);
                if !files.is_empty() {
                    albums.insert(0, Album { name: format!("Список «{}»", p.file_stem().unwrap_or_default().to_string_lossy()), files });
                }
            }
        }
        if !all.is_empty() && albums.len() > 1 {
            albums.insert(0, Album { name: "Вся музыка".into(), files: all });
        }
        let now = read_list(&state().join(LIST), &root);
        let mut p = Player {
            view: View::Folders,
            albums,
            al: List::default(),
            now: Vec::new(),
            songs: List::default(),
            name: String::new(),
            svc: Service::new(),
            s: Snap::default(),
            spec: Spectrum::new(19),
            grid: vec![0; 19],
            tags: HashMap::new(),
            rx: None,
            art: None,
            art_no: 0,
            toast: None,
            fed: Instant::now(),
            want: None,
        };
        // something plays already: show it
        for _ in 0..12 {
            p.s = p.svc.snap();
            if p.s.connected {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        if p.mine() && !now.is_empty() {
            p.set_now(now);
            p.view = View::Disc;
        }
        p
    }
    /// The service plays our list.
    fn mine(&self) -> bool {
        self.s.source == Source::Local && self.s.queue.file_name().is_some_and(|n| n == LIST)
    }
    fn file(&self) -> Option<PathBuf> {
        match &self.want {
            Some((f, _)) => Some(f.clone()),
            None if self.mine() && !self.s.file.as_os_str().is_empty() => Some(self.s.file.clone()),
            None => None,
        }
    }
    fn at(&self) -> usize {
        self.file().and_then(|f| self.now.iter().position(|n| *n == f)).unwrap_or(0)
    }
    fn set_now(&mut self, v: Vec<PathBuf>) {
        self.now = v;
        let files: Vec<PathBuf> = self.now.iter().filter(|f| !self.tags.contains_key(*f)).cloned().collect();
        let (tx, rx) = channel();
        self.rx = Some(rx);
        std::thread::spawn(move || {
            for f in files {
                let m = media::read(&f);
                if tx.send((f, m)).is_err() {
                    return;
                }
            }
        });
    }
    fn play(&mut self, at: usize) {
        let Some(f) = self.now.get(at).cloned() else { return };
        if !f.exists() {
            self.toast = Some(("Этого файла больше нет на карте".into(), Instant::now()));
            return;
        }
        if !play_files(&self.svc, LIST, &self.now, at) {
            self.toast = Some(("Не получилось записать список: проверьте карту".into(), Instant::now()));
            return;
        }
        if self.s.vinyl != 0 {
            self.svc.send(Cmd::Vinyl(0));
        }
        self.want = Some((f, Instant::now()));
        self.view = View::Disc;
    }
    fn name_of(&self, f: &Path) -> (String, String) {
        let t = self.tags.get(f);
        let name = t.map(|t| t.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| title(f));
        let who = t.map(|t| t.artist.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| self.name.clone());
        (name, who)
    }
    fn times(&self) -> (i64, i64) {
        if self.want.is_some() || !self.mine() {
            return (0, self.file().and_then(|f| self.tags.get(&f)).map_or(0, |t| t.ms as i64));
        }
        (self.s.pos, self.s.len)
    }
    fn draw_disc(&mut self, g: &mut G) {
        let c = case(g);
        let file = self.file();
        // the disc changes with the song's picture only
        let art_path = if self.want.is_none() { self.s.art.clone() } else { PathBuf::new() };
        if self.want.is_none() && self.art.as_ref().map(|a| &a.0) != Some(&art_path) {
            let i = Img::open(&art_path).map(|i| Arc::new(i.cover(250, 250)));
            self.art = Some((art_path, i));
            self.art_no += 1;
        }
        let art = self.art.as_ref().and_then(|a| a.1.clone());
        g.ground(100 + self.art_no, |g| {
            c.body(g);
            disc(g, 264., 300., art.as_deref(), &c);
            c.scale(g);
        });
        let n = self.now.len();
        c.head(g, "Плеер", &if n > 0 { format!("{} из{NB}{n}", self.at() + 1) } else { String::new() });
        let (pos, len) = self.times();
        c.needle(g, pos, len);
        if self.view == View::Songs {
            let cur = self.at();
            let v: Vec<_> = self.now.clone();
            let mut l = self.songs.clone();
            c.list(g, 520., 456., &mut l, v.len(), &mut |i| {
                let ms = self.tags.get(&v[i]).map_or(0, |t| t.ms);
                (self.name_of(&v[i]).0, if ms > 0 { clock(ms / 1000) } else { String::new() }, i == cur)
            });
            self.songs = l;
            g.foot(&[("b", "К песне")], &[("dpad_updown", "Выбрать"), ("a", "Играть")]);
        } else {
            if let Some(f) = &file {
                let (n, who) = self.name_of(f);
                let y = heading(g, &n, 528., 450., c.tx);
                g.fit(28, &who, 531., y + 24., 446., c.mu, Al::L);
            }
            for x in 0..19 {
                for y in 0..8 {
                    c.hole(g, 536. + x as f32 * 25., 334. + y as f32 * 25., 6., 8 - y <= self.grid[x as usize]);
                }
            }
            let sh = if self.s.shuffle { "По порядку" } else { "Вперемешку" };
            let pl = if self.s.playing || self.want.is_some() { "Пауза" } else { "Играть" };
            g.foot(&[("b", "Музыка")], &[("y", "Список"), ("x", sh), ("dpad_leftright", "Песня"), ("a", pl)]);
        }
    }
}

impl App for Player {
    fn key(&mut self, g: &mut G, k: K) {
        match self.view {
            View::Folders => {
                let n = self.albums.len();
                match k {
                    K::Up => self.al.go(-1, n),
                    K::Down => self.al.go(1, n),
                    K::L1 | K::Left => self.al.go(-8, n),
                    K::R1 | K::Right => self.al.go(8, n),
                    K::A if n > 0 => {
                        let a = &self.albums[self.al.at];
                        self.name = a.name.clone();
                        let f = a.files.clone();
                        self.set_now(f);
                        self.play(0);
                    }
                    K::Y if !self.now.is_empty() => self.view = View::Disc,
                    K::B => g.quit = true,
                    _ => {}
                }
            }
            View::Songs => {
                let n = self.now.len();
                match k {
                    K::Up => self.songs.go(-1, n),
                    K::Down => self.songs.go(1, n),
                    K::L1 | K::Left => self.songs.go(-6, n),
                    K::R1 | K::Right => self.songs.go(6, n),
                    K::A => self.play(self.songs.at),
                    K::B | K::Y => self.view = View::Disc,
                    _ => {}
                }
            }
            View::Disc => match k {
                K::A => {
                    if self.mine() {
                        self.svc.send(Cmd::Toggle)
                    } else {
                        self.play(self.at())
                    }
                }
                K::Left | K::Right if self.mine() => {
                    // a song that has been on for a while starts again first
                    if k == K::Left && self.s.pos > 4000 {
                        self.svc.send(Cmd::Seek(0));
                    } else {
                        self.svc.send(if k == K::Left { Cmd::Previous } else { Cmd::Next });
                    }
                }
                K::L1 | K::R1 if self.mine() && self.s.len > 0 => {
                    let to = self.s.pos + if k == K::L1 { -10_000 } else { 10_000 };
                    self.svc.send(Cmd::Seek(to.clamp(0, self.s.len - 500)));
                }
                K::X => self.svc.send(Cmd::Shuffle(!self.s.shuffle)),
                K::Y | K::Up | K::Down => {
                    self.songs.at = self.at();
                    self.view = View::Songs;
                }
                K::B => self.view = View::Folders,
                _ => {}
            },
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let old = std::mem::replace(&mut self.s, self.svc.snap());
        let mut new = old.playing != self.s.playing || old.pos / 1000 != self.s.pos / 1000 || old.file != self.s.file || old.shuffle != self.s.shuffle || old.art != self.s.art;
        if let Some((f, t)) = &self.want {
            if (self.s.file == *f && !self.svc.busy()) || t.elapsed().as_secs() >= 10 {
                self.want = None;
                new = true;
            }
        }
        if self.svc.failed() {
            self.want = None;
            self.toast = Some((if self.s.connected { "Этот файл не играет" } else { "Музыкальная служба не отвечает. Перезагрузите приставку" }.into(), Instant::now()));
            new = true;
        }
        if self.toast.as_ref().is_some_and(|t| t.1.elapsed().as_secs() >= 4) {
            self.toast = None;
            new = true;
        }
        if let Some(rx) = &self.rx {
            // titles come in quickly: not a redraw for each
            for (f, m) in rx.try_iter().take(50) {
                self.tags.insert(f, m);
                new |= self.view != View::Folders;
            }
        }
        if self.view == View::Disc && self.fed.elapsed().as_millis() >= 45 {
            self.fed = Instant::now();
            let on = self.s.playing && self.mine();
            self.spec.feed(if on { &self.s.wave } else { &[] });
            let g: Vec<u8> = self.spec.bars.iter().map(|b| (b * 8.).round() as u8).collect();
            if g != self.grid {
                self.grid = g;
                new = true;
            }
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        let c = case(g);
        if self.view != View::Folders {
            self.draw_disc(g);
        } else {
            g.ground(99, |g| c.body(g));
            let n = self.albums.len();
            if n == 0 {
                c.head(g, "Плеер", "");
                c.empty(g, "Музыки пока нет", "Положите песни на карту, в папку Music. Подойдут MP3, FLAC, M4A, OGG, OPUS, WAV. Каждая папка станет альбомом.");
                g.foot(&[("b", "Выйти")], &[]);
            } else {
                let all = self.albums.iter().map(|a| a.files.len()).max().unwrap_or(0);
                c.head(g, "Плеер", &songs(all));
                let v: Vec<_> = self.albums.iter().map(|a| (a.name.clone(), songs(a.files.len()), a.files == self.now && self.s.playing)).collect();
                c.wide(g, &mut self.al, n, &mut |i| v[i].clone());
                let r: &[Hint] = if self.now.is_empty() { &[("a", "Играть")] } else { &[("y", "Сейчас играет"), ("a", "Играть")] };
                g.foot(&[("b", "Выйти")], r);
            }
        }
        if let Some((t, _)) = &self.toast {
            g.toast(t);
        }
    }
}

app!(Player::new);
