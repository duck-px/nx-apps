//! The canvas: 1024x768, everything in its pixels.
use crate::img::Img;
use crate::text::Type;
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::*;
pub use tiny_skia::{Path, PathBuilder};

pub const W: usize = 1024;
pub const H: usize = 768;

/// A colour, 0xRRGGBB and how much of it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct C(pub u32, pub f32);
pub const fn rgb(c: u32) -> C {
    C(c, 1.)
}
impl C {
    pub fn a(self, a: f32) -> C {
        C(self.0, self.1 * a)
    }
    fn sk(self) -> Color {
        let v = |s: u32| (self.0 >> s & 255) as f32 / 255.;
        Color::from_rgba(v(16), v(8), v(0), self.1.clamp(0., 1.)).unwrap()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Al {
    L,
    C,
    R,
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: u32,
    pub glow: u32,
    pub tx: C,
    pub mu: C,
    pub so: C,
    pub ln: C,
    pub ac: C,
    pub menu: C,
    pub shadow: C,
}
const DARK: Theme = Theme {
    bg: 0x151517,
    glow: 0x4A4A47,
    tx: rgb(0xF9F6EF),
    mu: rgb(0xC9C5BB),
    so: rgb(0xA09C94),
    ln: C(0xF9F6EF, 0.16),
    ac: rgb(0x3DB2FF),
    menu: rgb(0x2A2A2C),
    shadow: C(0, 0.6),
};
const LIGHT: Theme = Theme {
    bg: 0xE4E4E9,
    glow: 0xFCFCFD,
    tx: rgb(0x1A1A1E),
    mu: rgb(0x5C5C66),
    so: rgb(0x62626C),
    ln: C(0x1A1A1E, 0.18),
    ac: rgb(0x0A66BA),
    menu: rgb(0xFBFBFC),
    shadow: C(0x1E1E2D, 0.28),
};

type Mask8 = (usize, usize, Vec<u8>);

/// Everything an app draws with and knows about the device.
pub struct G {
    pub pm: Pixmap,
    pub t: Theme,
    pub light: bool,
    pub accent: u32,
    pub battery: i32,
    pub charging: bool,
    pub wifi: bool,
    pub xbox: bool,
    /// 1 volume, 2 brightness: shown instead of the clock, with `level` in percent.
    pub indicator: i32,
    pub level: i32,
    pub held: u32,
    pub quit: bool,
    pub dirty: bool,
    pub ty: Type,
    pub(crate) keys: HashMap<(String, bool, usize), Option<Rc<Img>>>,
    shadows: HashMap<[i32; 4], Rc<Mask8>>,
    grounds: Vec<(i64, Vec<u8>)>,
    pub(crate) minute: (i32, i32),
}

pub fn rr(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.).min(h / 2.);
    if w <= 0. || h <= 0. {
        return None;
    }
    if r < 0.5 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(x, y, w, h)?));
    }
    const K: f32 = 0.5523;
    let k = r * (1. - K);
    let (x1, y1) = (x + w, y + h);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(x1 - r, y);
    p.cubic_to(x1 - k, y, x1, y + k, x1, y + r);
    p.line_to(x1, y1 - r);
    p.cubic_to(x1, y1 - k, x1 - k, y1, x1 - r, y1);
    p.line_to(x + r, y1);
    p.cubic_to(x + k, y1, x, y1 - k, x, y1 - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + k, x + k, y, x + r, y);
    p.close();
    p.finish()
}

impl G {
    pub(crate) fn new() -> G {
        let ty = Type::load(&crate::card().join(".system/res/font1-cyrillic.ttf"));
        G {
            pm: Pixmap::new(W as u32, H as u32).unwrap(),
            t: DARK,
            light: false,
            accent: 0,
            battery: 100,
            charging: false,
            wifi: false,
            xbox: false,
            indicator: 0,
            level: 0,
            held: 0,
            quit: false,
            dirty: true,
            ty,
            keys: HashMap::new(),
            shadows: HashMap::new(),
            grounds: Vec::new(),
            minute: (-1, -1),
        }
    }
    /// Draws as in the dark theme, whatever is chosen: over a picture. `f` sees the dark one.
    pub fn dark(&mut self, f: impl FnOnce(&mut G)) {
        let (t, l) = (self.t, self.light);
        (self.t, self.light) = (if l { DARK } else { t }, false); // the chosen accent stays when it can be read
        f(self);
        (self.t, self.light) = (t, l);
    }
    pub(crate) fn set_theme(&mut self, light: bool, accent: u32) {
        self.t = if light { LIGHT } else { DARK };
        self.t.ac = rgb(accent);
        (self.light, self.accent, self.dirty) = (light, accent, true);
    }
    #[allow(dead_code)]
    pub(crate) fn pixels(&self) -> &[u8] {
        self.pm.data()
    }
    pub fn save(&self, p: &str) {
        self.pm.save_png(p).expect("cannot save the picture");
    }

    // ---------------------------------------------------------------- shapes
    pub fn path(&mut self, p: &Path, c: C) {
        let paint = Paint { shader: Shader::SolidColor(c.sk()), anti_alias: true, ..Default::default() };
        self.pm.fill_path(p, &paint, FillRule::Winding, Transform::identity(), None);
    }
    /// An SVG-like path given by its text ("M3 8 L.. C.. A is not known"), scaled and moved.
    pub fn stroke(&mut self, p: &Path, width: f32, c: C) {
        let paint = Paint { shader: Shader::SolidColor(c.sk()), anti_alias: true, ..Default::default() };
        let s = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.pm.stroke_path(p, &paint, &s, Transform::identity(), None);
    }
    pub fn fill(&mut self, p: &Path, shader: Shader) {
        let paint = Paint { shader, anti_alias: true, ..Default::default() };
        self.pm.fill_path(p, &paint, FillRule::Winding, Transform::identity(), None);
    }
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: C) {
        self.round(x, y, w, h, 0., c)
    }
    pub fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: C) {
        if let Some(p) = rr(x, y, w, h, r) {
            self.path(&p, c)
        }
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, c: C) {
        if let Some(p) = PathBuilder::from_circle(x, y, r) {
            self.path(&p, c)
        }
    }
    /// The four sides outside of a picture: the chosen one.
    pub fn frame(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, c: C) {
        if let Some(p) = rr(x, y, w, h, r) {
            self.stroke(&p, width, c)
        }
    }
    /// From (x0, y0) to (x1, y1).
    pub fn linear(p0: (f32, f32), p1: (f32, f32), stops: &[(f32, C)]) -> Shader<'static> {
        let s: Vec<_> = stops.iter().map(|(o, c)| GradientStop::new(*o, c.sk())).collect();
        LinearGradient::new(p0.into(), p1.into(), s, SpreadMode::Pad, Transform::identity())
            .unwrap_or(Shader::SolidColor(stops[0].1.sk()))
    }
    pub fn radial(c: (f32, f32), r: f32, stops: &[(f32, C)]) -> Shader<'static> {
        let s: Vec<_> = stops.iter().map(|(o, c)| GradientStop::new(*o, c.sk())).collect();
        RadialGradient::new(c.into(), 0., c.into(), r, s, SpreadMode::Pad, Transform::identity())
            .unwrap_or(Shader::SolidColor(stops[0].1.sk()))
    }
    /// A soft shadow of a rounded box, `blur` as in CSS.
    pub fn shadow(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32, c: C) {
        let key = [w as i32, h as i32, r as i32, blur as i32];
        let m = self.shadows.entry(key).or_insert_with(|| Rc::new(blurred(w, h, r, blur))).clone();
        let b = blur as i32;
        self.mask(&m, x as i32 - b, y as i32 - b, c);
        if self.shadows.len() > 40 {
            self.shadows.clear();
        }
    }
    fn mask(&mut self, m: &Mask8, x: i32, y: i32, c: C) {
        blend(self.pm.data_mut(), &m.2, m.0, m.1, x, y, c);
    }

    // ---------------------------------------------------------------- grounds
    /// A ground that costs much to draw: `make` runs once per key and theme.
    pub fn ground(&mut self, key: u32, make: impl FnOnce(&mut G)) {
        let k = (key as i64) << 33 | (self.light as i64) << 32 | self.accent as i64;
        if let Some(i) = self.grounds.iter().position(|g| g.0 == k) {
            self.pm.data_mut().copy_from_slice(&self.grounds[i].1);
            return;
        }
        make(self);
        if self.grounds.len() >= 4 {
            self.grounds.remove(0);
        }
        self.grounds.push((k, self.pm.data().to_vec()));
    }
    /// The usual ground: a soft light on the right.
    pub fn glow(&mut self) {
        self.ground(0, |g| {
            let (b, l) = (g.t.bg, g.t.glow);
            g.pm.fill(rgb(b).sk());
            let s = [0., 0.25, 0.5, 0.75, 1.].into_iter().zip([1., 0.84, 0.5, 0.16, 0.]);
            let stops: Vec<_> = s.map(|(o, a)| (o, C(l, a))).collect();
            // the light is an ellipse, 480 by 360
            let sh = RadialGradient::new(
                (0., 0.).into(),
                0.,
                (0., 0.).into(),
                480.,
                stops.iter().map(|(o, c)| GradientStop::new(*o, c.sk())).collect(),
                SpreadMode::Pad,
                Transform::from_row(1., 0., 0., 0.75, 700., 390.),
            );
            if let Some(shader) = sh {
                let p = PathBuilder::from_rect(Rect::from_xywh(0., 0., W as f32, H as f32).unwrap());
                g.fill(&p, shader);
            }
        });
    }
    pub fn clear(&mut self, c: u32) {
        self.pm.fill(rgb(c).sk());
    }

    // ---------------------------------------------------------------- pictures
    pub fn img(&mut self, i: &Img, x: i32, y: i32) {
        self.img_a(i, x, y, 0., 1.)
    }
    /// With round corners.
    pub fn img_r(&mut self, i: &Img, x: i32, y: i32, r: f32) {
        self.img_a(i, x, y, r, 1.)
    }
    pub fn img_a(&mut self, i: &Img, x: i32, y: i32, r: f32, alpha: f32) {
        let al = (alpha.clamp(0., 1.) * 256.) as u32;
        let (iw, ih) = (i.w as i32, i.h as i32);
        let d = self.pm.data_mut();
        let ri = r.ceil() as i32;
        for sy in 0.max(-y)..ih.min(H as i32 - y) {
            let (x0, x1) = (0.max(-x), iw.min(W as i32 - x));
            if x0 >= x1 {
                return;
            }
            let src = &i.px[((sy * iw + x0) * 4) as usize..((sy * iw + x1) * 4) as usize];
            let o = (((y + sy) * W as i32 + x + x0) * 4) as usize;
            let dst = &mut d[o..o + src.len()];
            // how far into a corner this row is
            let cy = if sy < ri { r - sy as f32 - 0.5 } else if sy >= ih - ri { sy as f32 + 0.5 - (ih as f32 - r) } else { 0. };
            if al == 256 && i.opaque && cy <= 0. {
                dst.copy_from_slice(src);
                continue;
            }
            for (n, (s, t)) in src.chunks_exact(4).zip(dst.chunks_exact_mut(4)).enumerate() {
                let sx = x0 + n as i32;
                let mut k = al;
                if cy > 0. && (sx < ri || sx >= iw - ri) {
                    let cx = if sx < ri { r - sx as f32 - 0.5 } else { sx as f32 + 0.5 - (iw as f32 - r) };
                    if cx > 0. {
                        k = (k as f32 * (r + 0.5 - (cx * cx + cy * cy).sqrt()).clamp(0., 1.)) as u32;
                    }
                }
                let inv = 256 - (s[3] as u32 * k * 257 >> 16);
                for c in 0..4 {
                    t[c] = ((s[c] as u32 * k + t[c] as u32 * inv) >> 8).min(255) as u8;
                }
            }
        }
    }

    // ---------------------------------------------------------------- text
    /// One line on its middle `cy` (the middle of the capitals). Returns its width.
    pub fn text(&mut self, px: u16, s: &str, x: f32, cy: f32, c: C, al: Al) -> f32 {
        self.text_t(px, 0., s, x, cy, c, al)
    }
    /// With letters `track` px further apart (headings: a little closer).
    #[allow(clippy::too_many_arguments)]
    pub fn text_t(&mut self, px: u16, track: f32, s: &str, x: f32, cy: f32, c: C, al: Al) -> f32 {
        let w = self.ty.width(s, px, track);
        let mut at = match al {
            Al::L => x,
            Al::C => x - w / 2.,
            Al::R => x - w,
        };
        let base = (cy + px as f32 * 0.364).round() as i32;
        let mut last = None;
        for ch in s.chars() {
            if let Some(l) = last {
                at += self.ty.kern(l, ch, px) + track;
            }
            let gl = self.ty.glyph(ch, px);
            blend(self.pm.data_mut(), &gl.a, gl.w, gl.h, at.round() as i32 + gl.x, base - gl.y - gl.h as i32, c);
            at += gl.adv;
            last = Some(ch);
        }
        w
    }
    /// Digits of one width: running time stands still.
    pub fn time(&mut self, px: u16, s: &str, x: f32, cy: f32, c: C, al: Al) -> f32 {
        let cell = self.ty.width("0", px, 0.);
        let ws: Vec<f32> = s
            .chars()
            .map(|ch| if ch.is_ascii_digit() { cell } else { self.ty.width(ch.encode_utf8(&mut [0; 4]), px, 0.) })
            .collect();
        let w: f32 = ws.iter().sum();
        let mut at = match al {
            Al::L => x,
            Al::C => x - w / 2.,
            Al::R => x - w,
        };
        for (ch, cw) in s.chars().zip(ws) {
            self.text(px, ch.encode_utf8(&mut [0; 4]), at + cw / 2., cy, c, Al::C);
            at += cw;
        }
        w
    }
    pub fn width(&mut self, px: u16, s: &str) -> f32 {
        self.ty.width(s, px, 0.)
    }
    /// Cut with "…" to fit `max`.
    #[allow(clippy::too_many_arguments)]
    pub fn fit(&mut self, px: u16, s: &str, x: f32, cy: f32, max: f32, c: C, al: Al) -> f32 {
        let t = self.ty.fit(s, px, 0., max);
        self.text(px, &t, x, cy, c, al)
    }
    /// Lines of `lh`, `y` is the top of the first. Returns the bottom.
    #[allow(clippy::too_many_arguments)]
    pub fn para(&mut self, px: u16, track: f32, s: &str, x: f32, y: f32, max: f32, lh: f32, lines: usize, c: C) -> f32 {
        let v = self.ty.wrap(s, px, track, max, lines);
        for (i, l) in v.iter().enumerate() {
            self.text_t(px, track, l, x, y + lh * (i as f32 + 0.5), c, Al::L);
        }
        y + lh * v.len() as f32
    }
    /// A heading of 1..=`lines` lines in the largest of `sizes` that fits. Returns the bottom.
    pub fn title(&mut self, sizes: &[u16], s: &str, x: f32, y: f32, max: f32, lines: usize, c: C) -> f32 {
        let mut px = sizes[0];
        for &p in sizes {
            px = p;
            let v = self.ty.wrap(s, p, -(p as f32) * 0.02, max, 99);
            if v.len() <= lines && !v.iter().any(|l| l.ends_with('…')) {
                break;
            }
        }
        // lines of about the same length: "Streets / of Rage 2", not "Streets of Rage / 2"
        let (track, mut w) = (-(px as f32) * 0.02, max);
        let n = self.ty.wrap(s, px, track, max, 99).len();
        if n > 1 && n <= lines {
            while w > max * 0.4 {
                let v = self.ty.wrap(s, px, track, w - 12., 99);
                if v.len() > n || v.iter().any(|l| l.ends_with('…')) {
                    break;
                }
                w -= 12.;
            }
        }
        self.para(px, track, s, x, y, w, (px as f32 * 1.08).round(), lines, c)
    }
}

/// Puts an 8 bit mask of one colour on the canvas.
fn blend(d: &mut [u8], a: &[u8], w: usize, h: usize, x: i32, y: i32, c: C) {
    let (x0, x1) = (0.max(-x), (w as i32).min(W as i32 - x));
    if x0 >= x1 {
        return;
    }
    let al = (c.1.clamp(0., 1.) * 256.) as u32;
    let col = [c.0 >> 16 & 255, c.0 >> 8 & 255, c.0 & 255];
    for sy in 0.max(-y)..(h as i32).min(H as i32 - y) {
        let row = &a[sy as usize * w + x0 as usize..sy as usize * w + x1 as usize];
        let o = (((y + sy) * W as i32 + x + x0) * 4) as usize;
        for (m, t) in row.iter().zip(d[o..o + row.len() * 4].chunks_exact_mut(4)) {
            if *m == 0 {
                continue;
            }
            let k = (*m as u32 * al * 257) >> 16;
            for i in 0..3 {
                t[i] = ((col[i] * k + t[i] as u32 * (256 - k)) >> 8) as u8;
            }
        }
    }
}

fn blurred(w: f32, h: f32, r: f32, blur: f32) -> Mask8 {
    let b = blur as usize;
    let (mw, mh) = (w as usize + 2 * b, h as usize + 2 * b);
    let mut pm = Pixmap::new(mw as u32, mh as u32).unwrap();
    if let Some(p) = rr(b as f32, b as f32, w, h, r) {
        pm.fill_path(&p, &Paint::default(), FillRule::Winding, Transform::identity(), None);
    }
    let mut a: Vec<u8> = pm.data().chunks_exact(4).map(|p| p[3]).collect();
    // three passes of a box: close to a Gauss of blur / 2
    let k = (b / 3).max(1);
    for _ in 0..3 {
        a = pass(&a, mw, mh, k);
        a = pass(&a, mh, mw, k);
    }
    (mw, mh, a)
}
/// A box of 2k+1 along the rows, the result turned: two passes give both directions and the first position back.
fn pass(a: &[u8], w: usize, h: usize, k: usize) -> Vec<u8> {
    let mut o = vec![0; a.len()];
    let n = (2 * k + 1) as u32;
    for y in 0..h {
        let row = &a[y * w..(y + 1) * w];
        let mut s: u32 = row[..k.min(w)].iter().map(|v| *v as u32).sum();
        for x in 0..w {
            s += row.get(x + k).map_or(0, |v| *v as u32);
            if x > k {
                s -= row[x - k - 1] as u32;
            }
            o[x * h + y] = (s / n) as u8;
        }
    }
    o
}

/// A closed shape from its corners.
pub fn poly(p: &[(f32, f32)]) -> Path {
    let mut b = PathBuilder::new();
    b.move_to(p[0].0, p[0].1);
    for q in &p[1..] {
        b.line_to(q.0, q.1);
    }
    b.close();
    b.finish().expect("a shape of no size")
}
/// Around a point, degrees clockwise.
pub fn turn(deg: f32, x: f32, y: f32) -> Transform {
    Transform::from_rotate_at(deg, x, y)
}
