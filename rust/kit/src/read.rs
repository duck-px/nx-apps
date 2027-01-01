//! A page of text to read: headings, paragraphs, lists, keys drawn as on the console.
//!   "# Heading"     a section: L1/R1 go between them
//!   "- text"        a list
//!   "@L1 R1|text"   keys and what they do
//!   "Жмите: Вверх + X, Start"   keys to press one after another
//!   ""              a gap
//! UP/DOWN scroll, LEFT/RIGHT a whole screen.
use crate::draw::*;
use crate::K;

enum Row {
    Head(String),
    Text(String, f32), // and its x
    Dot(String),
    Keys(Vec<Key>, Vec<String>),
    Press(Vec<Key>),
    Gap,
}
#[derive(Clone, Debug, PartialEq)]
enum Key {
    Pic(&'static str),
    Word(String),
    Then, // the next step
}
pub struct Doc {
    src: String,
    rows: Vec<(Row, f32)>, // with heights
    pub top: usize,
}
const X: f32 = 48.;
const Y0: f32 = 100.;
const Y1: f32 = 676.;
const WIDE: f32 = 900.;

fn icon(w: &str) -> Option<&'static str> {
    Some(match w.to_uppercase().as_str() {
        "A" => "a",
        "B" => "b",
        "X" => "x",
        "Y" => "y",
        "L1" => "l1",
        "R1" => "r1",
        "L2" => "l2",
        "R2" => "r2",
        "L3" => "lstick",
        "R3" => "rstick",
        "START" => "start",
        "SELECT" => "select",
        "MENU" => "menu",
        "HOME" => "home",
        "FN" => "fn",
        "F1" => "f1",
        "F2" => "f2",
        "ПИТАНИЕ" => "power",
        "ВВЕРХ" => "dpad_up",
        "ВНИЗ" => "dpad_down",
        "ВЛЕВО" => "dpad_left",
        "ВПРАВО" => "dpad_right",
        "КРЕСТОВИНА" => "dpad",
        "ГРОМКОСТЬ" => "vol_down,vol_up",
        "USB-C" => "usbc",
        "MICROSD" => "sd",
        "НАУШНИКИ" => "jack",
        "СБРОС" => "reset",
        _ => return None,
    })
}
/// "Вверх + X, Start"
fn keys(s: &str) -> Vec<Key> {
    let mut v = Vec::new();
    for (i, step) in s.split(',').map(str::trim).filter(|s| !s.is_empty()).enumerate() {
        if i > 0 {
            v.push(Key::Then);
        }
        for (j, k) in step.split(" + ").enumerate() {
            if j > 0 {
                v.push(Key::Word("+".into()));
            }
            let words: Vec<&str> = k.split_whitespace().collect();
            if words.iter().all(|w| icon(w).is_some()) {
                v.extend(words.iter().flat_map(|w| icon(w).unwrap().split(',')).map(Key::Pic));
            } else {
                v.push(Key::Word(k.trim().into()));
            }
        }
    }
    v
}

impl Doc {
    pub fn new(s: &str) -> Doc {
        Doc { src: s.into(), rows: Vec::new(), top: 0 }
    }
    fn lay(&mut self, g: &mut G) {
        let mut v: Vec<(Row, f32)> = Vec::new();
        let src = std::mem::take(&mut self.src);
        for l in src.lines().map(str::trim_end) {
            if let Some(h) = l.strip_prefix('#') {
                if !v.is_empty() {
                    if matches!(v.last(), Some((Row::Gap, _))) {
                        v.pop();
                    }
                    v.push((Row::Gap, 34.));
                }
                v.push((Row::Head(h.trim_start_matches('#').trim().into()), 58.));
            } else if l.is_empty() {
                if !matches!(v.last(), None | Some((Row::Gap | Row::Head(_), _))) {
                    v.push((Row::Gap, 20.));
                }
            } else if let Some(t) = l.strip_prefix("- ") {
                for (i, w) in g.ty.wrap(t, 28, 0., WIDE - 30., 999).into_iter().enumerate() {
                    v.push((if i == 0 { Row::Dot(w) } else { Row::Text(w, X + 30.) }, 42.));
                }
            } else if let Some((k, t)) = l.strip_prefix('@').and_then(|l| l.split_once('|')) {
                let k = keys(k);
                let w = g.ty.wrap(t, 26, 0., WIDE - 250., 999);
                let h = w.len() as f32 * 38. + 24.;
                v.push((Row::Keys(k, w), h));
            } else if let Some(k) = l.strip_prefix("Жмите:") {
                v.push((Row::Press(keys(k)), 68.));
            } else {
                v.extend(g.ty.wrap(l, 28, 0., WIDE, 999).into_iter().map(|w| (Row::Text(w, X), 42.)));
            }
        }
        self.rows = v;
    }
    /// The last row the page may begin with.
    fn last(&self) -> usize {
        let mut h = 0.;
        for (i, r) in self.rows.iter().enumerate().rev() {
            h += r.1;
            if h > Y1 - Y0 {
                return i + 1;
            }
        }
        0
    }
    /// How many rows are seen whole.
    fn seen(&self) -> usize {
        let mut h = 0.;
        self.rows[self.top..].iter().take_while(|r| { h += r.1; h <= Y1 - Y0 }).count().max(1)
    }
    pub fn key(&mut self, k: K) {
        let (last, n) = (self.last(), self.rows.len());
        if n == 0 {
            return;
        }
        let gap = |i: usize| matches!(self.rows[i].0, Row::Gap);
        match k {
            K::Down => {
                self.top = (self.top + 1).min(last);
                if gap(self.top) {
                    self.top = (self.top + 1).min(last);
                }
            }
            K::Up => {
                self.top = self.top.saturating_sub(1);
                if gap(self.top) {
                    self.top = self.top.saturating_sub(1);
                }
            }
            K::Right => self.top = (self.top + self.seen()).min(last),
            K::Left => {
                let mut h = 0.;
                let up = self.rows[..self.top].iter().rev().take_while(|r| { h += r.1; h <= Y1 - Y0 }).count();
                self.top -= up;
            }
            K::R1 => {
                let to = (self.top + 1..n).find(|i| matches!(self.rows[*i].0, Row::Head(_)));
                self.top = to.unwrap_or(n).min(last);
            }
            K::L1 => self.top = (0..self.top).rev().find(|i| matches!(self.rows[*i].0, Row::Head(_))).unwrap_or(0),
            _ => {}
        }
    }
    /// Does it need more than one screen?
    pub fn long(&self) -> bool {
        self.last() > 0
    }
    pub fn sections(&self) -> usize {
        self.rows.iter().filter(|r| matches!(r.0, Row::Head(_))).count()
    }
    pub fn draw(&mut self, g: &mut G) {
        if self.rows.is_empty() {
            self.lay(g);
        }
        self.top = self.top.min(self.last());
        let t = g.t;
        let mut y = Y0;
        for (r, h) in &self.rows[self.top..] {
            if y + h > Y1 + 1. {
                break;
            }
            match r {
                Row::Head(s) => {
                    g.fit(36, s, X, y + 24., WIDE, t.tx, Al::L);
                }
                Row::Text(s, x) => {
                    g.text(28, s, *x, y + 21., t.mu, Al::L);
                }
                Row::Dot(s) => {
                    g.circle(X + 9., y + 22., 4., t.ac);
                    g.text(28, s, X + 30., y + 21., t.mu, Al::L);
                }
                Row::Keys(k, s) => {
                    // the icons are on the line of the first row of the text
                    line(g, k, X, y + 31., 40, 6.);
                    for (i, l) in s.iter().enumerate() {
                        g.text(26, l, X + 250., y + 31. + 38. * i as f32, t.mu, Al::L);
                    }
                }
                Row::Press(k) => line(g, k, X, y + 32., 46, 10.),
                Row::Gap => {}
            }
            y += h;
        }
        // where we are in the text
        let last = self.last();
        if last > 0 {
            let all: f32 = self.rows.iter().map(|r| r.1).sum();
            let h = ((Y1 - Y0) * (Y1 - Y0) / all).max(40.);
            let at = (Y1 - Y0 - h) * self.top as f32 / last as f32;
            g.round(990., Y0 + at, 4., h, 2., t.so.a(0.6));
        }
    }
}
fn line(g: &mut G, k: &[Key], mut x: f32, cy: f32, h: usize, gap: f32) {
    let t = g.t;
    for k in k {
        match k {
            Key::Pic(n) => {
                if let Some(i) = g.key_img(n, h) {
                    g.img_a(&i, x as i32, cy as i32 - i.h as i32 / 2, 0., 1.);
                    x += i.w as f32 + gap;
                }
            }
            Key::Word(w) => x += g.text(if w == "+" { 28 } else { 26 }, w, x, cy, t.mu, Al::L) + gap,
            Key::Then => x += 18.,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps() {
        let w = |s: &str| Key::Word(s.into());
        assert_eq!(keys("Вверх + X, Start"), [Key::Pic("dpad_up"), w("+"), Key::Pic("x"), Key::Then, Key::Pic("start")]);
        assert_eq!(keys("L1 R1"), [Key::Pic("l1"), Key::Pic("r1")]);
        assert_eq!(keys("SELECT + ГРОМКОСТЬ").len(), 4);
        assert_eq!(keys("любая кнопка"), [w("любая кнопка")]);
    }
}
