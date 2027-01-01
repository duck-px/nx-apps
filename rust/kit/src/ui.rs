//! The parts every screen has: the line on top, the keys at the bottom, menus, messages, bars.
use crate::draw::*;
use crate::img::Img;
use std::rc::Rc;
use tiny_skia::PathBuilder;

/// Local hours and minutes.
fn now() -> (i32, i32) {
    if std::env::var_os("NX_CLOCK").is_some() {
        return (14, 42);
    }
    let tm = crate::local(crate::unix(std::time::SystemTime::now()));
    (tm.hour, tm.min)
}

pub type Hint<'a> = (&'a str, &'a str);

impl G {
    pub fn minute_changed(&mut self) -> bool {
        let n = now();
        std::mem::replace(&mut self.minute, n) != n
    }
    pub fn key_img(&mut self, name: &str, h: usize) -> Option<Rc<Img>> {
        // the letter printed on the cap that has to be pressed
        let name = match (self.xbox, name) {
            (true, "a") => "b",
            (true, "b") => "a",
            (true, "x") => "y",
            (true, "y") => "x",
            _ => name,
        };
        let light = self.light;
        self.keys
            .entry((name.to_string(), light, h))
            .or_insert_with(|| {
                let dir = if light { "black" } else { "white" };
                let p = crate::card().join(format!(".system/res/buttons/{dir}/{name}.png"));
                Img::open(&p).map(|i| Rc::new(i.inside(999, h, 1.)))
            })
            .clone()
    }
    /// "l1,r1" and a label at x on the middle line cy; returns the width. `on`: how strong.
    pub fn hint(&mut self, (keys, label): Hint, x: f32, cy: f32, on: f32, draw: bool) -> f32 {
        let mut at = x;
        for k in keys.split(',') {
            if let Some(i) = self.key_img(k, 34) {
                if draw {
                    self.img_a(&i, at.round() as i32, cy as i32 - i.h as i32 / 2, 0., on);
                }
                at += i.w as f32 + 9.;
            }
        }
        let tx = self.t.tx.a(on);
        at + if draw { self.text(24, label, at, cy, tx, Al::L) } else { self.width(24, label) } - x
    }
    /// The keys: `l` from the left edge, `r` up to the right one.
    pub fn foot(&mut self, l: &[Hint], r: &[Hint]) {
        self.foot_at(l, r, 714., &[])
    }
    /// `off`: keys of `r` that do nothing now, by number.
    pub fn foot_at(&mut self, l: &[Hint], r: &[Hint], cy: f32, off: &[usize]) {
        let mut x = 30.;
        for h in l {
            x += self.hint(*h, x, cy, 1., true) + 28.;
        }
        let ws: Vec<f32> = r.iter().map(|h| self.hint(*h, 0., 0., 1., false)).collect();
        let sum: f32 = ws.iter().sum();
        let n = r.len().max(1) as f32 - 1.;
        let gap = if n > 0. { ((994. - x - sum) / n).clamp(12., 28.) } else { 0. };
        let mut x = 994. - sum - gap * n;
        for (i, h) in r.iter().enumerate() {
            self.hint(*h, x, cy, if off.contains(&i) { 0.4 } else { 1. }, true);
            x += ws[i] + gap;
        }
    }
    /// The name of the screen and a word after it, on the left; the clock, battery and Wi-Fi on the right.
    pub fn head(&mut self, name: &str, sub: &str) {
        let left = self.status(true);
        let room = left - 24. - 30.;
        let sw = if sub.is_empty() { 0. } else { self.width(26, sub) + 18. };
        let w = self.fit(30, name, 30., 36., (room - sw).max(room * 0.5), self.t.mu, Al::L);
        if !sub.is_empty() {
            self.fit(26, sub, 30. + w + 18., 36., room - w - 18., self.t.mu.a(0.8), Al::L);
        }
    }
    /// Returns where it starts.
    pub fn status(&mut self, wifi: bool) -> f32 {
        let c = self.t.tx;
        let s = match self.indicator {
            1 => format!("Громкость {}\u{a0}%", self.level),
            2 => format!("Яркость {}\u{a0}%", self.level),
            _ => {
                let (h, m) = now();
                format!("{h}:{m:02}")
            }
        };
        let mut x = 994. - self.time(28, &s, 994., 35., c, Al::R);
        if self.indicator != 0 {
            return x;
        }
        x -= 18. + 41.;
        self.frame(x + 1.5, 24., 38., 22., 3.5, 3., c);
        let low = self.battery <= 15 && !self.charging;
        let w = 31. * (self.battery.clamp(4, 100) as f32) / 100.;
        self.rect(x + 5., 27.5, w, 15., if low { rgb(0xF0524A) } else { c });
        if self.charging {
            let mut p = PathBuilder::new();
            for (i, (a, b)) in [(-6., -10.), (-6., 10.), (8., 0.)].iter().enumerate() {
                let (a, b) = (x - 14. + a, 35. + b);
                if i == 0 { p.move_to(a, b) } else { p.line_to(a, b) }
            }
            p.close();
            self.path(&p.finish().unwrap(), c);
            x -= 24.;
        }
        if wifi && self.wifi {
            x -= 18. + 28.;
            for (r, w) in [(17f32, 3f32), (10., 3.)] {
                let mut p = PathBuilder::new();
                let (cx, cy) = (x + 14., 47. - 2.);
                for i in 0..=12 {
                    let a = (-135. + 90. * i as f32 / 12.) * std::f32::consts::PI / 180.;
                    let (px, py) = (cx + r * a.cos(), cy + r * a.sin());
                    if i == 0 { p.move_to(px, py) } else { p.line_to(px, py) }
                }
                self.stroke(&p.finish().unwrap(), w, c);
            }
            self.circle(x + 14., 43., 3.2, c);
        }
        x
    }
    /// The mark of the chosen row.
    pub fn mark(&mut self, x: f32, cy: f32, c: C) {
        self.round(x, cy - 15., 4., 30., 2., c);
    }
    pub fn bar(&mut self, x: f32, y: f32, w: f32, part: f32) {
        let (ln, ac) = (self.t.ln, self.t.ac);
        self.round(x, y, w, 8., 4., ln);
        if part > 0. {
            self.round(x, y, (w * part.min(1.)).max(8.), 8., 4., ac);
        }
    }
    /// A picture with its shadow, or an empty place while it loads.
    pub fn picture(&mut self, i: Option<&Img>, x: i32, y: i32, w: i32, h: i32, r: f32) {
        match i {
            Some(i) => {
                let (x, y) = (x + (w - i.w as i32) / 2, y + (h - i.h as i32) / 2);
                let c = self.t.shadow;
                self.shadow(x as f32, y as f32 + 9., i.w as f32, i.h as f32, r, 18., c);
                self.img_r(i, x, y, r);
            }
            None => {
                let c = self.t.ln.a(0.5);
                self.round(x as f32, y as f32, w as f32, h as f32, r, c);
            }
        }
    }
    /// A menu over the screen.
    pub fn menu(&mut self, m: &Menu) {
        let mut w: f32 = self.width(24, &m.title).max(224.);
        for i in &m.items {
            w = w.max(self.width(30, i));
        }
        let w = (w + 66.).min(900.).ceil();
        // a long one is drawn in part, with the chosen line inside
        let (n, most) = (m.items.len(), 9);
        let top = m.at.saturating_sub(most / 2).min(n.saturating_sub(most));
        let h = 26. + 52. + 60. * n.min(most) as f32;
        let (x, y) = (((1024. - w) / 2.).round(), ((700. - h) / 2.).round().max(60.));
        let c = self.t.menu;
        self.shadow(x, y + 18., w, h, 18., 44., C(0, 0.45));
        self.round(x, y, w, h, 18., c);
        let (so, mu, tx, ac) = (self.t.so, self.t.mu, self.t.tx, self.t.ac);
        self.fit(24, &m.title, x + 32., y + 12. + 26., w - 64., so, Al::L);
        for (i, t) in m.items.iter().enumerate().skip(top).take(most) {
            let cy = y + 64. + 30. + 60. * (i - top) as f32;
            self.fit(30, t, x + 32., cy, w - 64., if i == m.at { tx } else { mu }, Al::L);
            if i == m.at {
                self.mark(x + 12., cy, ac);
            }
        }
        if n > most {
            let (ln, all) = (self.t.ln, 60. * most as f32);
            let k = all / n as f32;
            self.round(x + w - 12., y + 64. + k * top as f32, 4., k * most as f32, 2., ln);
        }
    }
    /// A short message at the bottom, over the keys' line.
    pub fn toast(&mut self, s: &str) {
        let w = self.width(26, s).min(880.) + 56.;
        let x = ((1024. - w) / 2.).round();
        let (c, tx) = (self.t.menu, self.t.tx);
        self.shadow(x, 612. + 10., w, 60., 18., 30., C(0, 0.4));
        self.round(x, 612., w, 60., 18., c);
        self.fit(26, s, 512., 642., 880., tx, Al::C);
    }
    /// Nothing to show: what it is and what to do.
    pub fn empty(&mut self, title: &str, text: &str) {
        let (tx, mu) = (self.t.tx, self.t.mu);
        let y = self.title(&[60, 52], title, 48., 226., 800., 2, tx);
        self.para(28, 0., text, 48., y + 16., 760., 40., 6, mu);
    }
    /// Rows with a value on the right; the chosen one has the mark. Returns how many fit.
    #[allow(clippy::too_many_arguments)]
    pub fn rows(&mut self, x: f32, y: f32, w: f32, rh: f32, rows: usize, l: &mut crate::List, len: usize, on: bool, get: &mut dyn FnMut(usize) -> (String, String)) {
        let top = l.window(rows, len);
        for i in top..len.min(top + rows) {
            let cy = y + rh * ((i - top) as f32 + 0.5);
            let (n, v) = get(i);
            let cur = i == l.at && on;
            let t = self.t;
            let vw = if v.is_empty() { 0. } else { self.text(24, &v, x + w - 20., cy, if cur { t.ac } else { t.so }, Al::R) + 20. };
            self.fit(28, &n, x + 20., cy, w - 40. - vw, if cur { t.tx } else { t.mu }, Al::L);
            if cur {
                self.mark(x, cy, t.ac);
            }
        }
    }
}

/// Folders two in a row over pictures three in a row: the look of Photos and Videos.
impl G {
    /// A stack of up to three pictures (each 140x104) with a name and a line under it; x, y: its corner.
    #[allow(clippy::too_many_arguments)]
    pub fn folder(&mut self, x: i32, y: i32, pics: &[Option<std::sync::Arc<Img>>], name: &str, sub: &str, on: bool) {
        let t = self.t;
        for i in (0..3).rev() {
            let k = 1. - 0.1 * i as f32;
            let (w, h) = ((140. * k) as i32, (104. * k) as i32);
            let (px, py) = (x + 17 * i as i32 + 140 - w, y + 3 + (104 - h) / 2);
            match pics.get(i) {
                Some(Some(p)) => {
                    let s;
                    let p = if i == 0 { p.as_ref() } else { s = p.cover(w as usize, h as usize); &s };
                    self.img_r(p, px, py, 10.);
                    if i > 0 {
                        self.round(px as f32, py as f32, w as f32, h as f32, 10., C(if self.light { t.bg } else { 0 }, 0.2 * i as f32));
                    }
                }
                Some(None) => self.round(px as f32, py as f32, w as f32, h as f32, 10., rgb(if self.light { 0xD0D0D6 } else { 0x2A2A2C })),
                None => {}
            }
        }
        if on {
            self.frame(x as f32 - 5., y as f32 - 2., 150., 114., 14., 4., t.ac);
        }
        let tx = x as f32 + 196.;
        self.fit(28, name, tx, y as f32 + 38., 260., if on { t.tx } else { t.mu }, Al::L);
        self.fit(24, sub, tx, y as f32 + 74., 260., t.so, Al::L);
    }
    /// One picture of the grid, 301x144, with a word in its corner.
    pub fn cell(&mut self, x: i32, y: i32, pic: Option<&Img>, word: &str, on: bool) {
        let t = self.t;
        match pic {
            Some(p) => self.img_r(p, x, y, 10.),
            None => self.round(x as f32, y as f32, 301., 144., 10., t.ln.a(0.5)),
        }
        if !word.is_empty() {
            let w = self.width(20, word) + 18.;
            self.round(x as f32 + 293. - w, y as f32 + 108., w, 28., 7., C(0, 0.72));
            self.text(20, word, x as f32 + 293. - w / 2., y as f32 + 122., rgb(0xFFFFFF), Al::C);
        }
        if on {
            self.frame(x as f32 - 5., y as f32 - 5., 311., 154., 14., 4., t.ac);
        }
    }
    /// A list as in the launcher: the chosen name large in the middle, its neighbours small above and under it.
    /// `get` gives the name; `sub` and `meta` are lines under the chosen one.
    pub fn names(&mut self, at: usize, len: usize, get: &dyn Fn(usize) -> String, sub: &str, meta: &str, w: f32) {
        let t = self.t;
        for i in 0..at.min(4) {
            let y = 256. - 52. * i as f32;
            self.fit(28, &get(at - 1 - i), 30., y, w - 18., t.so.a(1. - 0.25 * i as f32), Al::L);
        }
        if at >= len {
            return;
        }
        let mut y = self.title(&[52, 46, 40, 34], &get(at), 30., 294., w, 2, t.tx);
        if !sub.is_empty() {
            self.fit(28, sub, 30., y + 24., w, t.tx, Al::L);
            y += 42.;
        }
        if !meta.is_empty() {
            self.fit(24, meta, 30., y + 26., w, t.mu, Al::L);
            y += 42.;
        }
        y += 60.;
        for i in 0..4 {
            if at + 1 + i < len && y < 672. {
                self.fit(28, &get(at + 1 + i), 30., y, w - 18., t.so.a(1. - 0.2 * i as f32), Al::L);
            }
            y += 52.;
        }
    }
    /// A picture with a shadow in the middle of a place of w by h. Returns its box.
    pub fn poster(&mut self, i: &Img, x: i32, y: i32, w: i32, h: i32) -> (i32, i32, i32, i32) {
        let (px, py) = (x + (w - i.w as i32) / 2, y + (h - i.h as i32) / 2);
        let c = if self.light { C(0x1E1E2D, 0.28) } else { C(0, 0.6) };
        self.shadow(px as f32, py as f32 + 9., i.w as f32, i.h as f32, 14., 18., c);
        self.img_r(i, px, py, 14.);
        (px, py, i.w as i32, i.h as i32)
    }
    /// Dark at the top and the bottom, so that words are read over a picture.
    pub fn veil(&mut self) {
        let p = rr(0., 0., 1024., 768., 0.).unwrap();
        let s = [(0., C(0, 0.92)), (0.09, C(0, 0.55)), (0.18, C(0, 0.)), (0.8, C(0, 0.)), (1., C(0, 0.8))];
        self.fill(&p, G::linear((0., 0.), (0., 768.), &s));
    }
}

/// A list of choices over the screen.
#[derive(Clone, Default)]
pub struct Menu {
    pub title: String,
    pub items: Vec<String>,
    pub at: usize,
}
impl Menu {
    pub fn new(title: impl Into<String>, items: &[&str]) -> Menu {
        Menu { title: title.into(), items: items.iter().map(|s| s.to_string()).collect(), at: 0 }
    }
    /// Some(Some(i)): chosen; Some(None): closed.
    pub fn key(&mut self, k: crate::K) -> Option<Option<usize>> {
        let n = self.items.len();
        match k {
            crate::K::Up => self.at = (self.at + n - 1) % n,
            crate::K::Down => self.at = (self.at + 1) % n,
            crate::K::A => return Some(Some(self.at)),
            crate::K::B | crate::K::Menu => return Some(None),
            _ => {}
        }
        None
    }
}
