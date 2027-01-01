//! "Чиптюн": music of old games, on a console of the nineties. LEFT/RIGHT tracks, L1/R1 cartridges, A pause,
//! Y the tracks, once more Y the cartridges. The sound comes from the firmware's music service (Game_Music_Emu).
mod tracks;
use kit::*;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tracks::*;
use tune::service::play_files;
use tune::*;

const LIST: &str = "chiptune.m3u";
const FOUR: [u32; 4] = [0xD8433B, 0xE9B62F, 0x3F9E5B, 0x3E62B8];

/// The colours of the console.
struct Con {
    bg: [u32; 2],
    tx: C,
    mu: C,
    lamp: C,
    body: [u32; 2],
    edge: C,
    shadow: C,
    cart: [u32; 3],
    rib: C,
    off: C,
    groove: C,
}
const L: Con = Con {
    bg: [0xDEDCE4, 0xC9C6D2],
    tx: rgb(0x24222C),
    mu: rgb(0x55525F),
    lamp: rgb(0x5B4B9A),
    body: [0xD6D3DD, 0xBDBAC8],
    edge: C(0xFFFFFF, 0.8),
    shadow: C(0x322D46, 0.3),
    cart: [0xA5A2B0, 0xC4C1CD, 0x9C99A8],
    rib: C(0x322D46, 0.28),
    off: C(0x322D46, 0.2),
    groove: rgb(0x8F8B9E),
};
const D: Con = Con {
    bg: [0x2B2A32, 0x1D1C22],
    tx: rgb(0xF4F2F8),
    mu: rgb(0xB7B3C2),
    lamp: rgb(0x9B8BE0),
    body: [0x3B3944, 0x2A2931],
    edge: C(0xFFFFFF, 0.13),
    shadow: C(0, 0.5),
    cart: [0x45434F, 0x605D6C, 0x3F3D48],
    rib: C(0, 0.42),
    off: C(0xFFFFFF, 0.12),
    groove: rgb(0x131217),
};

#[derive(PartialEq, Clone, Copy)]
enum View {
    Console,
    Tracks,
    Carts,
}
struct Chip {
    view: View,
    carts: Vec<Cart>,
    cart: usize,
    at: usize, // the track
    list: List,
    on: bool, // our cartridge is in the service
    svc: Service,
    s: Snap,
    spec: Spectrum,
    grid: Vec<u8>,
    fed: Instant,
    want: Option<Instant>, // a track was asked for: the service is on its way
    lazy: Option<Instant>, // the cartridge changed: play when the keys rest
    art: Option<(usize, Option<Arc<Img>>)>,
    art_rx: Option<Receiver<(usize, Option<Img>)>>,
    toast: Option<(String, Instant)>,
}

fn plain(s: &str) -> String {
    let s = s.split(['(', '[']).next().unwrap_or("");
    fold(s).chars().filter(|c| c.is_alphanumeric()).collect()
}
/// A picture beside the music, else the cover of the game of that name.
fn picture(c: &Cart) -> Option<PathBuf> {
    let f = c.files.first()?;
    let d = f.parent()?;
    let own = [f.with_extension("png"), f.with_extension("jpg")];
    let many = ["cover", "folder", "front"].iter().flat_map(|n| ["png", "jpg"].map(|e| d.join(format!("{n}.{e}"))));
    if let Some(p) = own.into_iter().chain(many).find(|p| p.exists()) {
        return Some(p);
    }
    let want = plain(&c.name);
    if want.len() < 3 {
        return None;
    }
    let mut best: Option<(usize, PathBuf)> = None;
    for sys in std::fs::read_dir(card().join("Roms")).into_iter().flatten().flatten() {
        for e in std::fs::read_dir(sys.path().join(".media")).into_iter().flatten().flatten() {
            let p = e.path();
            let have = plain(&p.file_stem().unwrap_or_default().to_string_lossy());
            if have == want && media::ext(&p) == "png" {
                return Some(p);
            }
            if have.len() >= 6 && want.len() >= 6 && (have.contains(&want) || want.contains(&have)) {
                let far = have.len().abs_diff(want.len());
                if best.as_ref().is_none_or(|b| far < b.0) {
                    best = Some((far, p));
                }
            }
        }
    }
    best.map(|b| b.1)
}

impl Chip {
    fn new(_g: &mut G) -> Chip {
        // Chiptune is where the firmware's Music looked for them
        let roots = [card().join("Chiptune"), card().join("Music")];
        let mut c = Chip {
            view: View::Console,
            carts: carts(&roots),
            cart: 0,
            at: 0,
            list: List::default(),
            on: false,
            svc: Service::new(),
            s: Snap::default(),
            spec: Spectrum::new(8),
            grid: vec![0; 8],
            fed: Instant::now(),
            want: None,
            lazy: None,
            art: None,
            art_rx: None,
            toast: None,
        };
        for _ in 0..12 {
            c.s = c.svc.snap();
            if c.s.connected {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        // what plays now, or what was on the last time
        let last = std::fs::read_to_string(state().join("chiptune.last")).unwrap_or_default();
        let mut l = last.lines();
        let file = PathBuf::from(l.next().unwrap_or(""));
        if let Some(i) = c.carts.iter().position(|x| x.files.contains(&file)) {
            c.cart = i;
            c.at = l.next().and_then(|n| n.parse().ok()).unwrap_or(0).min(c.carts[i].tracks.len() - 1);
        }
        if c.ours() {
            if let Some(i) = c.carts.iter().position(|x| x.files.contains(&c.s.file)) {
                (c.cart, c.on) = (i, true);
                c.follow();
            }
        }
        c.show_cart();
        c
    }
    fn ours(&self) -> bool {
        self.s.source == Source::Local && self.s.queue.file_name().is_some_and(|n| n == LIST)
    }
    fn show_cart(&mut self) {
        let Some(c) = self.carts.get(self.cart).cloned() else { return };
        let (tx, rx) = channel();
        let n = self.cart;
        self.art = None;
        self.art_rx = Some(rx);
        std::thread::spawn(move || tx.send((n, picture(&c).and_then(|p| Img::open(&p)).map(|i| i.cover(304, 236)))));
    }
    /// The track heard now.
    fn follow(&mut self) -> bool {
        let Some(c) = self.carts.get(self.cart) else { return false };
        let Some(f) = c.files.iter().position(|f| *f == self.s.file) else { return false };
        let pos = self.s.pos.max(0) as u64;
        let at = c.tracks.iter().rposition(|t| t.file == f && t.start <= pos).unwrap_or(0);
        std::mem::replace(&mut self.at, at) != at
    }
    fn play(&mut self) {
        self.lazy = None;
        let Some(c) = self.carts.get(self.cart) else { return };
        let t = &c.tracks[self.at];
        let f = &c.files[t.file];
        if !f.exists() {
            self.toast = Some(("Этого файла больше нет на карте".into(), Instant::now()));
            return;
        }
        if !(self.on && self.ours() && self.s.file == *f) {
            if self.s.vinyl != 0 {
                self.svc.send(Cmd::Vinyl(0));
            }
            if !play_files(&self.svc, LIST, &c.files, t.file) {
                self.toast = Some(("Не получилось записать список: проверьте карту".into(), Instant::now()));
                return;
            }
            if t.start > 0 {
                self.svc.send(Cmd::Seek(t.start as i64 + 1));
            }
        } else {
            self.svc.send(Cmd::Seek(if t.start > 0 { t.start as i64 + 1 } else { 0 }));
            self.svc.send(Cmd::Play);
        }
        self.on = true;
        self.want = Some(Instant::now());
        save(&state().join("chiptune.last"), &format!("{}\n{}\n", f.display(), self.at));
    }
    fn step(&mut self, by: isize) {
        if let Some(c) = self.carts.get(self.cart) {
            self.at = (self.at as isize + by).rem_euclid(c.tracks.len() as isize) as usize;
            self.want = Some(Instant::now());
            self.lazy = Some(Instant::now() + Duration::from_millis(250));
        }
    }
    fn swap(&mut self, to: usize) {
        if to != self.cart || !self.on {
            (self.cart, self.at, self.on) = (to, 0, false);
            self.show_cart();
            self.want = Some(Instant::now());
            self.lazy = Some(Instant::now() + Duration::from_millis(500));
        }
    }
    fn console(&self, g: &mut G, c: &Con) {
        let all = rr(0., 0., 1024., 768., 0.).unwrap();
        g.fill(&all, G::linear((0., 0.), (0., 768.), &[(0., rgb(c.bg[0])), (1., rgb(c.bg[1]))]));
        // the cartridge
        g.shadow(56., 94., 424., 420., 22., 22., C(0, 0.35));
        let p = rr(56., 84., 424., 440., 22.).unwrap();
        let s = [(0., rgb(c.cart[0])), (0.06, rgb(c.cart[1])), (0.94, rgb(c.cart[1])), (1., rgb(c.cart[2]))];
        g.fill(&p, G::linear((56., 0.), (480., 0.), &s));
        g.round(76., 85., 384., 3., 1.5, C(0xFFFFFF, if g.light { 0.4 } else { 0.2 }));
        for i in 0..15 {
            let y = 154. + 17. * i as f32;
            g.round(68., y, 34., 7., 3.5, c.rib);
            g.round(434., y, 34., 7., 3.5, c.rib);
        }
        g.frame(114., 116., 308., 304., 14., 4., c.rib);
        g.round(116., 118., 304., 300., 12., rgb(0x17151D));
        let art = self.art.as_ref().and_then(|a| a.1.clone());
        match art {
            Some(i) => g.img_r(&i, 116, 118, 12.),
            None => label(g, self.cart),
        }
        // the label's lower part covers the picture's lower corners
        g.rect(116., 342., 304., 18., rgb(0x17151D));
        let name = self.carts.get(self.cart).map_or("", |c| c.name.as_str());
        let px = [28, 26, 24].into_iter().find(|p| g.width(*p, name) <= 276.).unwrap_or(24);
        g.fit(px, name, 268., 386., 276., rgb(0xFFFFFF), Al::C);
        // the console it stands in
        g.shadow(0., 482., 1024., 206., 26., 24., c.shadow);
        let p = rr(0., 468., 1024., 60., 26.).unwrap();
        g.path(&p, c.edge);
        let mut b = PathBuilder::new();
        b.move_to(0., 676.);
        b.line_to(0., 496.);
        b.quad_to(0., 470., 26., 470.);
        b.line_to(998., 470.);
        b.quad_to(1024., 470., 1024., 496.);
        b.line_to(1024., 676.);
        b.close();
        g.fill(&b.finish().unwrap(), G::linear((0., 470.), (0., 676.), &[(0., rgb(c.body[0])), (1., rgb(c.body[1]))]));
        for (x, y, w, h) in [(36., 464., 464., 20.), (48., 542., 928., 26.)] {
            let p = rr(x, y, w, h, h / 2.).unwrap();
            g.path(&p, c.groove);
            g.fill(&p, G::linear((0., y), (0., y + h * 0.7), &[(0., C(0, 0.5)), (1., C(0, 0.))]));
        }
    }
}
/// The picture of a cartridge that has none: bars of the four colours over a night sky.
fn label(g: &mut G, n: usize) {
    const SKY: [[u32; 2]; 4] = [[0x2A2350, 0x7A4F9E], [0x123A52, 0x2F8A8C], [0x4A1F3D, 0xC2574B], [0x1F3B2C, 0x6B9A4A]];
    let s = SKY[n % 4];
    let p = rr(116., 118., 304., 240., 12.).unwrap();
    g.fill(&p, G::linear((0., 118.), (0., 342.), &[(0., rgb(s[0])), (1., rgb(s[1]))]));
    for i in 0..10usize {
        let h = [3, 6, 4, 8, 5, 9, 6, 4, 7, 3][(i + n * 3) % 10];
        for j in 0..h {
            g.rect(134. + 27. * i as f32, 322. - 18. * j as f32, 23., 14., rgb(FOUR[(i + n) % 4]));
        }
    }
}

impl App for Chip {
    fn key(&mut self, g: &mut G, k: K) {
        if self.carts.is_empty() {
            g.quit |= k == K::B;
            return;
        }
        match (self.view, k) {
            (View::Console, K::B) => g.quit = true,
            (View::Console, K::A) => {
                if self.on && self.ours() && self.lazy.is_none() {
                    self.svc.send(Cmd::Toggle)
                } else {
                    self.play()
                }
            }
            (View::Console, K::Left) => {
                // a track that has been on for a while starts again first
                let t = self.carts[self.cart].tracks[self.at].start as i64;
                if self.on && self.want.is_none() && self.s.pos - t > 4000 { self.play() } else { self.step(-1) }
            }
            (View::Console, K::Right) => self.step(1),
            (View::Console | View::Tracks, K::L1 | K::R1) => {
                let n = self.carts.len();
                self.swap((self.cart + if k == K::L1 { n - 1 } else { 1 }) % n);
                self.list = List { at: 0, ..List::default() };
            }
            (View::Console, K::Y | K::Up | K::Down) => {
                (self.view, self.list.at) = (View::Tracks, self.at);
            }
            (View::Tracks, K::Y) => (self.view, self.list.at) = (View::Carts, self.cart),
            (View::Tracks, K::Up | K::Down | K::Left | K::Right) | (View::Carts, K::Up | K::Down | K::Left | K::Right | K::L1 | K::R1) => {
                let n = if self.view == View::Tracks { self.carts[self.cart].tracks.len() } else { self.carts.len() };
                self.list.go(match k {
                    K::Up => -1,
                    K::Down => 1,
                    K::Left | K::L1 => -5,
                    _ => 5,
                }, n);
            }
            (View::Tracks, K::A) => {
                self.at = self.list.at;
                self.play();
                self.view = View::Console;
            }
            (View::Carts, K::A) => {
                self.swap(self.list.at);
                self.view = View::Console;
            }
            (_, K::B | K::Y) => self.view = View::Console,
            _ => {}
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let old = std::mem::replace(&mut self.s, self.svc.snap());
        let mut new = old.playing != self.s.playing || old.pos / 1000 != self.s.pos / 1000 || old.file != self.s.file;
        if let Some(Ok((n, i))) = self.art_rx.as_ref().map(|r| r.try_recv()) {
            self.art_rx = None;
            if n == self.cart {
                self.art = Some((n, i.map(Arc::new)));
                new = true;
            }
        }
        if self.lazy.is_some_and(|t| Instant::now() >= t) {
            self.play();
            new = true;
        }
        if self.want.is_some_and(|t| self.lazy.is_none() && ((!self.svc.busy() && t.elapsed().as_millis() > 300) || t.elapsed().as_secs() > 10)) {
            self.want = None;
            new = true;
        }
        if self.svc.failed() {
            (self.want, self.on) = (None, false);
            self.toast = Some((if self.s.connected { "Этот файл не играет" } else { "Музыкальная служба не отвечает. Перезагрузите приставку" }.into(), Instant::now()));
            new = true;
        }
        if self.on && self.want.is_none() && self.ours() {
            new |= self.follow();
        }
        if self.toast.as_ref().is_some_and(|t| t.1.elapsed().as_secs() >= 4) {
            self.toast = None;
            new = true;
        }
        if self.view == View::Console && self.fed.elapsed().as_millis() >= 45 {
            self.fed = Instant::now();
            self.spec.feed(if self.s.playing && self.on && self.ours() { &self.s.wave } else { &[] });
            let g: Vec<u8> = self.spec.bars.iter().map(|b| (b * 11.).round() as u8).collect();
            if g != self.grid {
                self.grid = g;
                new = true;
            }
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        let c = if g.light { &L } else { &D };
        if self.carts.is_empty() {
            g.ground(1, |g| {
                let all = rr(0., 0., 1024., 768., 0.).unwrap();
                g.fill(&all, G::linear((0., 0.), (0., 768.), &[(0., rgb(c.bg[0])), (1., rgb(c.bg[1]))]));
            });
            g.status(false);
            g.text(30, "Чиптюн", 30., 36., c.tx, Al::L);
            let y = g.title(&[60, 52], "Музыки из игр пока нет", 48., 200., 860., 2, c.tx);
            g.para(28, 0., "Положите файлы на карту, в папку Chiptune. Подойдут NSF (NES), SPC (SNES), GBS (Game Boy), VGM и VGZ (Sega), HES, KSS, AY, SAP и GYM.", 48., y + 16., 800., 40., 5, c.mu);
            g.foot(&[("b", "Выйти")], &[]);
            return;
        }
        let key = 1000 + self.cart as u32 * 2 + self.art.as_ref().is_some_and(|a| a.1.is_some()) as u32;
        g.ground(key, |g| self.console(g, c));
        let room = g.status(false) - 54.;
        let w = g.text(30, "Чиптюн", 30., 36., c.tx, Al::L);
        g.fit(26, "Музыка из игр", 48. + w, 36., room - w - 18., c.mu, Al::L);
        let cart = &self.carts[self.cart];
        let t = &cart.tracks[self.at];
        let n = cart.tracks.len();
        // the slider: the place in the track
        let pos = if self.want.is_some() || !self.on || !self.ours() { 0 } else { (self.s.pos - t.start as i64).clamp(0, t.ms as i64) as u64 };
        // a file with one track: the service knows its length better
        let len = if n == cart.files.len() && self.on && self.ours() && self.want.is_none() && self.s.len > 0 { self.s.len as u64 } else { t.ms };
        let x = 48. + 844. * (pos as f32 / len.max(1) as f32).min(1.);
        g.shadow(x, 537., 84., 46., 12., 9., C(0, 0.4));
        g.round(x, 531., 84., 46., 12., C(0xFFFFFF, 0.4));
        g.round(x, 533., 84., 45., 12., c.lamp);
        for i in 0..3 {
            g.round(x + 27. + 13. * i as f32, 543., 4., 24., 2., C(0, 0.28));
        }
        g.time(24, &clock(pos / 1000), 48., 608., c.tx, Al::L);
        g.time(24, &format!("−{}", clock(len.saturating_sub(pos) / 1000)), 976., 608., c.mu, Al::R);
        if self.view == View::Console {
            let y = g.title(&[72, 60, 50, 42], &t.name, 536., 80., 440., 2, c.tx);
            let s = if t.name.starts_with("Трек") { format!("{}, всего{NB}{n}", cart.name) } else { format!("{}, трек{NB}{} из{NB}{n}", cart.name, self.at + 1) };
            g.fit(26, &s, 539., y + 26., 440., c.mu, Al::L);
            for (i, l) in self.grid.iter().enumerate() {
                for j in 0..11 {
                    let on = 11 - j <= *l;
                    g.round(538. + 55. * i as f32, 306. + 12. * j as f32, 41., 8., 3., if on { rgb(FOUR[i % 4]) } else { c.off });
                }
            }
            let pl = if (self.s.playing && self.on) || self.want.is_some() { "Пауза" } else { "Играть" };
            let r: &[Hint] = &[("y", "Список"), ("l1,r1", "Картридж"), ("dpad_leftright", "Трек"), ("a", pl)];
            let one: &[Hint] = &[r[0], r[2], r[3]];
            g.foot(&[("b", "Выйти")], if self.carts.len() > 1 { r } else { one });
        } else {
            let tracks = self.view == View::Tracks;
            let (n, now) = if tracks { (n, self.at) } else { (self.carts.len(), self.cart) };
            let top = self.list.window(6, n);
            for i in top..n.min(top + 6) {
                let cy = 113. + 62. * (i - top) as f32;
                let (name, v) = if tracks {
                    (cart.tracks[i].name.clone(), clock(cart.tracks[i].ms / 1000))
                } else {
                    (self.carts[i].name.clone(), self.carts[i].tracks.len().to_string())
                };
                let cur = i == self.list.at;
                let col = if i == now { c.lamp } else if cur { c.tx } else { c.mu };
                let vw = g.text(24, &v, 976., cy, if i == now { c.lamp } else { c.mu }, Al::R) + 20.;
                g.fit(28, &name, 540., cy, 436. - vw, col, Al::L);
                if cur {
                    g.mark(520., cy, c.lamp);
                }
            }
            if tracks {
                let r: &[Hint] = &[("y", "Картриджи"), ("dpad_updown", "Выбрать"), ("a", "Играть")];
                g.foot(&[("b", "К треку")], if self.carts.len() > 1 { r } else { &r[1..] });
            } else {
                g.foot(&[("b", "К треку")], &[("dpad_updown", "Выбрать"), ("a", "Вставить")]);
            }
        }
        if let Some((t, _)) = &self.toast {
            g.toast(t);
        }
    }
}
app!(Chip::new);
