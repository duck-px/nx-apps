//! "Видео": films and records of games, like the photos: folders on top, the newest under them, each with a frame and
//! its length. A plays from where it was left, Y from the beginning, X deletes.
use kit::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

const EXTS: [&str; 13] = ["mp4", "mkv", "avi", "webm", "mov", "ts", "flv", "m4v", "wmv", "mpg", "mpeg", "3gp", "m2ts"];

fn home() -> PathBuf {
    let d = shared().join("media-player");
    let _ = std::fs::create_dir_all(d.join("frames"));
    d
}

// ---------------------------------------------------------------- places
/// Where videos were left: "<seconds>|<path>", the newest first; the file of the old program.
struct Places(Vec<(u32, String)>);
impl Places {
    fn read() -> Places {
        let t = std::fs::read(home().join("positions.cfg")).unwrap_or_default();
        Places(String::from_utf8_lossy(&t).lines().filter_map(|l| l.split_once('|')).filter_map(|(s, p)| Some((s.parse().ok()?, p.to_string()))).collect())
    }
    fn get(&self, p: &Path) -> u32 {
        let p = p.to_string_lossy();
        self.0.iter().find(|e| e.1 == p).map_or(0, |e| e.0)
    }
    /// The first seconds and the titles at the end are not a place.
    fn set(&mut self, p: &Path, at: u32, len: u32) {
        let p = p.to_string_lossy();
        self.0.retain(|e| e.1 != p);
        if at >= 10 && (len == 0 || at + 60 < len) {
            self.0.insert(0, (at, p.into()));
            self.0.truncate(200);
        }
        let t: String = self.0.iter().map(|(s, p)| format!("{s}|{p}\n")).collect();
        tune::save(&home().join("positions.cfg"), &t);
    }
}

// ---------------------------------------------------------------- frames
/// Frames and lengths, made by one quiet thread and kept on the card.
struct Frames {
    ask: Sender<(PathBuf, String)>,
    rx: Receiver<(PathBuf, Probe)>,
    have: HashMap<PathBuf, Option<Probe>>, // None: on its way
}
fn key(i: &gallery::Item) -> String {
    hash(&format!("{}|{}|{}", i.path.display(), i.at, i.size))
}
fn frame_file(k: &str) -> PathBuf {
    home().join("frames").join(format!("{k}.jpg"))
}
impl Frames {
    fn new() -> Frames {
        let (ask, todo) = channel::<(PathBuf, String)>();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let mut q: Vec<(PathBuf, String)> = Vec::new();
            loop {
                if q.is_empty() {
                    match todo.recv() {
                        Ok(a) => q.push(a),
                        Err(_) => return,
                    }
                }
                q.extend(todo.try_iter());
                // what is on the screen now was asked for last
                let (p, k) = q.pop().unwrap();
                let (jpg, txt) = (frame_file(&k), home().join("frames").join(format!("{k}.txt")));
                let old = std::fs::read_to_string(&txt).ok().and_then(|t| {
                    let mut w = t.split_whitespace();
                    Some(Probe { sec: w.next()?.parse().ok()?, subs: w.next()? == "1", video: w.next().unwrap_or("").into() })
                });
                let info = old.unwrap_or_else(|| {
                    let i = probe(&p);
                    // not black yet, not far
                    let f = p.to_string_lossy();
                    let _ = frame(&f, (i.sec / 10).min(60), 640, 25, &jpg, &|| false) || frame(&f, 0, 640, 25, &jpg, &|| false);
                    let _ = std::fs::write(&txt, format!("{} {} {}", i.sec, i.subs as u8, i.video));
                    i
                });
                if tx.send((p, info)).is_err() {
                    return;
                }
            }
        });
        Frames { ask, rx, have: HashMap::new() }
    }
    fn get(&mut self, i: &gallery::Item) -> Option<Probe> {
        if let Some(v) = self.have.get(&i.path) {
            return v.clone();
        }
        self.have.insert(i.path.clone(), None);
        let _ = self.ask.send((i.path.clone(), key(i)));
        None
    }
    fn poll(&mut self) -> bool {
        let mut new = false;
        while let Ok((p, i)) = self.rx.try_recv() {
            self.have.insert(p, Some(i));
            new = true;
        }
        new
    }
}

struct Videos {
    root: PathBuf,
    main: Gallery,
    folder: Option<(String, Gallery)>,
    ask: Option<(Menu, PathBuf)>,
    load: Loader,
    frames: Frames,
    places: Places,
    toast: Option<(String, Instant)>,
}
fn ru(n: &str) -> String {
    match n {
        "Recordings" => "Записи игр",
        "Movies" | "Films" => "Фильмы",
        n => n,
    }
    .into()
}
fn videos(n: usize) -> String {
    format!("{n}{NB}видео")
}
/// "REC_20261231_144206.mp4" is a record; other files keep their names.
fn name(i: &gallery::Item) -> String {
    let s = i.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    if s.len() >= 15 && s.split('_').any(|w| w.len() == 8 && w.bytes().all(|b| b.is_ascii_digit())) && s.is_ascii() {
        let w = when(i.at);
        return format!("Запись, {}", w.replacen('С', "с", 1).replacen('В', "в", 1));
    }
    s.replace('_', " ")
}
fn subtitles(p: &Path) -> Vec<PathBuf> {
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let mut v: Vec<PathBuf> = std::fs::read_dir(p.parent().unwrap_or(p))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|s| {
            let n = s.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            // "film.srt", "film.ru.srt"
            n.strip_prefix(&stem).is_some_and(|r| r.starts_with('.') && [".srt", ".ass", ".ssa", ".sub"].iter().any(|e| r.ends_with(e)))
        })
        .collect();
    v.sort();
    v.truncate(8);
    v
}

impl Videos {
    fn new(_g: &mut G) -> Videos {
        let root = card().join("Videos");
        let _ = std::fs::create_dir_all(&root);
        Videos {
            main: Gallery::read(&root, &[], &EXTS, ru),
            root,
            folder: None,
            ask: None,
            load: Loader::new(),
            frames: Frames::new(),
            places: Places::read(),
            toast: None,
        }
    }
    fn gal(&mut self) -> &mut Gallery {
        self.folder.as_mut().map_or(&mut self.main, |f| &mut f.1)
    }
    fn play(&mut self, i: gallery::Item, start: bool) {
        let info = self.frames.get(&i).unwrap_or_default();
        let subs = subtitles(&i.path);
        // subtitles inside a big or an HEVC file take more than the processor has
        let inner_subs = subs.is_empty() && info.subs && info.video != "hevc" && i.size < 500 << 20;
        let from = if start { 0 } else { self.places.get(&i.path) };
        tune::service::hush();
        let r = play(&Play { path: i.path.to_string_lossy().into(), title: name(&i), subs, inner_subs, start: from, ..Play::default() });
        if r.failed {
            self.toast = Some(("Это видео не открывается".into(), Instant::now()));
        } else {
            self.places.set(&i.path, r.at, r.len.max(info.sec));
        }
    }
    fn delete(&mut self, p: &Path) {
        if std::fs::remove_file(p).is_err() && p.exists() {
            self.toast = Some(("Видео не удаляется: карта защищена от записи".into(), Instant::now()));
            return;
        }
        self.places.set(p, 0, 0);
        if let Some(i) = self.main.items.iter().find(|i| i.path == p) {
            let k = key(i);
            let _ = std::fs::remove_file(frame_file(&k));
            let _ = std::fs::remove_file(frame_file(&k).with_extension("txt"));
        }
        let at = self.main.at;
        self.main = Gallery::read(&self.root, &[], &EXTS, ru);
        self.main.at = at;
        if let Some((_, g)) = &mut self.folder {
            g.items.retain(|i| i.path != p);
            if g.items.is_empty() {
                self.folder = None;
            }
        }
    }
}

impl App for Videos {
    fn key(&mut self, g: &mut G, k: K) {
        if let Some((m, p)) = &mut self.ask {
            if let Some(r) = m.key(k) {
                let p = std::mem::take(p);
                self.ask = None;
                if r == Some(1) {
                    self.delete(&p);
                }
            }
            return;
        }
        let gal = self.gal();
        match k {
            K::A | K::Y => {
                if let (Some(f), true) = (gal.folder().cloned(), k == K::A) {
                    self.folder = Some((f.name, Gallery::flat(f.items)));
                } else if let Some(i) = gal.item() {
                    let i = gal.items[i].clone();
                    self.play(i, k == K::Y);
                    g.dirty = true;
                }
            }
            K::X => {
                if let Some(i) = gal.item() {
                    let p = gal.items[i].path.clone();
                    self.ask = Some((Menu::new("Удалить это видео?", &["Нет", "Да, удалить"]), p));
                }
            }
            K::B => {
                if self.folder.take().is_none() {
                    g.quit = true;
                }
            }
            k => gal.key(k),
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let mut new = self.load.poll() | self.frames.poll();
        if self.toast.as_ref().is_some_and(|t| t.1.elapsed().as_secs() >= 4) {
            self.toast = None;
            new = true;
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let n = self.gal().items.len();
        let title = self.folder.as_ref().map_or("Видео".to_string(), |f| f.0.clone());
        if n == 0 {
            g.head(&title, "");
            g.empty("Здесь пока пусто", "Положите фильмы на карту, в папку Videos. Записи игр появятся здесь сами.");
            return g.foot(&[("b", "Выйти")], &[]);
        }
        let gal = self.folder.as_mut().map_or(&mut self.main, |f| &mut f.1);
        let (fs, is) = gal.layout();
        let at = gal.at;
        let cur = gal.item().map(|i| gal.items[i].clone());
        let sub = cur.as_ref().map_or_else(|| videos(n), name);
        let left = g.width(30, &title);
        let sub = g.ty.fit(&sub, 26, 0., 760. - left);
        g.head(&title, &sub);
        for (i, x, y) in fs {
            let f = &gal.folders[i];
            let mut pics: Vec<Option<Arc<Img>>> = Vec::new();
            for v in f.items.iter().take(3) {
                let ready = self.frames.get(v).is_some();
                pics.push(if ready { self.load.get(&frame_file(&key(v)), 140, 104, Fit::Cover).flatten() } else { None });
            }
            g.folder(x, y, &pics, &f.name, &videos(f.items.len()), i == at);
        }
        let base = gal.folders.len();
        for (i, x, y) in is {
            let v = &gal.items[i];
            let info = self.frames.get(v);
            let pic = info.as_ref().map(|_| self.load.get(&frame_file(&key(v)), 301, 144, Fit::Cover));
            let len = info.map_or(0, |i| i.sec);
            let p = pic.clone().flatten().flatten();
            let seen = self.places.get(&v.path);
            g.cell(x, y, p.as_deref(), &if len > 0 { clock(len as u64) } else { String::new() }, base + i == at);
            if matches!(pic, Some(Some(None))) {
                // no frame: the name says what it is
                let c = g.t.mu;
                g.para(22, 0., &name(v), x as f32 + 16., y as f32 + 14., 270., 28., 3, c);
            }
            if seen > 0 && len > seen {
                // how much of it was watched
                g.round(x as f32 + 10., y as f32 + 134., 190., 4., 2., C(0xFFFFFF, 0.35));
                let c = g.t.ac;
                g.round(x as f32 + 10., y as f32 + 134., (190. * seen as f32 / len as f32).max(4.), 4., 2., c);
            }
        }
        let back = [("b", if self.folder.is_some() { "Назад" } else { "Выйти" })];
        match cur {
            None => g.foot(&back, &[("a", "Открыть")]),
            Some(v) if self.places.get(&v.path) > 0 => g.foot(&back, &[("x", "Удалить"), ("y", "Сначала"), ("a", "Продолжить")]),
            Some(_) => g.foot(&back, &[("x", "Удалить"), ("a", "Смотреть")]),
        }
        if let Some((m, _)) = &self.ask {
            g.menu(m);
        } else if let Some((t, _)) = &self.toast {
            g.toast(t);
        }
    }
}

app!(Videos::new);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let i = |n: &str| gallery::Item { path: n.into(), at: 0, size: 0 };
        assert_eq!(name(&i("/a/Утиные_истории.mkv")), "Утиные истории");
        assert!(name(&i("/a/REC_20261231_144206.mp4")).starts_with("Запись, "));
        assert_eq!(name(&i("/a/Blade.Runner.2049.mkv")), "Blade.Runner.2049");
    }
}
