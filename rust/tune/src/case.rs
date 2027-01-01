//! The case of the music apps: plain, light or dark, in the spirit of the radios of the sixties.
use kit::*;

#[derive(Clone, Copy)]
pub struct Case {
    pub top: u32,
    pub bottom: u32,
    pub hole: u32,
    pub edge: C,
    pub tx: C,
    pub mu: C,
    pub or: C,
    pub knob: [u32; 2],
    pub knob_edge: C,
    pub push: [u32; 2],
    pub shadow: C,
}
const L: Case = Case {
    top: 0xEFEDE6,
    bottom: 0xE2DFD6,
    hole: 0x2B2A27,
    edge: C(0xFFFFFF, 0.9),
    tx: rgb(0x1E1D1B),
    mu: rgb(0x5D5A53),
    or: rgb(0xC8420A),
    knob: [0xFAF9F5, 0xDDDACF],
    knob_edge: C(0xFFFFFF, 0.7),
    push: [0xFBFAF6, 0xD8D5CB],
    shadow: C(0x3C3728, 0.38),
};
const D: Case = Case {
    top: 0x262625,
    bottom: 0x1A1A19,
    hole: 0x050505,
    edge: C(0xFFFFFF, 0.16),
    tx: rgb(0xF3F1EA),
    mu: rgb(0xB3B0A7),
    or: rgb(0xFF7A2E),
    knob: [0x4A4A48, 0x2A2A29],
    knob_edge: C(0xFFFFFF, 0.09),
    push: [0x4B4B49, 0x2C2C2B],
    shadow: C(0, 0.55),
};

pub fn case(g: &G) -> Case {
    if g.light { L } else { D }
}

impl Case {
    pub fn body(&self, g: &mut G) {
        let p = rr(0., 0., 1024., 768., 0.).unwrap();
        g.fill(&p, G::linear((0., 0.), (0., 768.), &[(0., rgb(self.top)), (1., rgb(self.bottom))]));
    }
    pub fn head(&self, g: &mut G, name: &str, sub: &str) {
        let room = g.status(false) - 54.;
        let w = g.text(30, name, 30., 36., self.tx, Al::L);
        g.fit(26, sub, 48. + w, 36., room - w - 18., self.mu, Al::L);
    }
    /// A hole of the grille; `on`: lit.
    pub fn hole(&self, g: &mut G, x: f32, y: f32, r: f32, on: bool) {
        g.circle(x, y + 1.5, r, self.edge);
        g.circle(x, y, r, if on { self.or } else { rgb(self.hole) });
    }
    /// A round push button of radius r.
    pub fn push(&self, g: &mut G, x: f32, y: f32, r: f32, on: bool) {
        g.shadow(x - r, y - r + 4., 2. * r, 2. * r, r, 7., self.shadow);
        g.circle(x, y, r + 1.5, self.shadow.a(0.4));
        let p = PathBuilder::from_circle(x, y, r).unwrap();
        let s = if on { [self.or, self.or] } else { self.push.map(rgb) };
        g.fill(&p, G::linear((x, y - r), (x, y + r), &[(0., s[0]), (1., s[1])]));
    }
    /// The big knob; `turn` 0..=1: where its dot is.
    pub fn knob(&self, g: &mut G, x: f32, y: f32, r: f32, turn: f32) {
        g.shadow(x - r, y - r + 14., 2. * r, 2. * r, r, 26., self.shadow);
        let p = PathBuilder::from_circle(x, y, r).unwrap();
        let sh = G::radial((x - r * 0.24, y - r * 0.44), r * 1.3, &[(0., rgb(self.knob[0])), (1., rgb(self.knob[1]))]);
        g.fill(&p, sh);
        g.stroke(&PathBuilder::from_circle(x, y, r - 1.).unwrap(), 2., self.knob_edge);
        let a = (-225. + 270. * turn.clamp(0., 1.)) * std::f32::consts::PI / 180.;
        g.circle(x + a.cos() * r * 0.68, y + a.sin() * r * 0.68, 7., self.or);
    }
    /// The scale of time.
    pub fn scale(&self, g: &mut G) {
        for i in 0..=60 {
            let x = 48. + i as f32 * 15.4;
            let big = i % 10 == 0;
            let (w, y, h) = if big { (2.5, 566., 28.) } else { (1.5, 575., 10.) };
            g.rect(x, y, w, h, self.tx.a(if big { 1. } else { 0.5 }));
        }
    }
    /// Its needle, and the times under it.
    pub fn needle(&self, g: &mut G, pos: i64, len: i64) {
        let k = if len > 0 { (pos as f32 / len as f32).clamp(0., 1.) } else { 0. };
        g.round(48. + 924. * k - 2., 554., 4., 52., 2., self.or);
        g.time(24, &clock(pos.max(0) as u64 / 1000), 48., 626., self.or, Al::L);
        if len > 0 {
            g.time(24, &format!("−{}", clock((len - pos).max(0) as u64 / 1000)), 974., 626., self.mu, Al::R);
        }
    }
    /// A list beside the picture: rows of 62 px from y 80, seven of them.
    pub fn list(&self, g: &mut G, x: f32, w: f32, l: &mut List, len: usize, get: &mut dyn FnMut(usize) -> (String, String, bool)) {
        let top = l.window(7, len);
        for i in top..len.min(top + 7) {
            let cy = 111. + 62. * (i - top) as f32;
            let (n, v, now) = get(i);
            let cur = i == l.at;
            let c = if now { self.or } else if cur { self.tx } else { self.mu };
            let vw = if v.is_empty() { 0. } else { g.text(24, &v, x + w, cy, if now { self.or } else { self.mu }, Al::R) + 20. };
            g.fit(28, &n, x + 20., cy, w - 20. - vw, c, Al::L);
            if cur {
                g.mark(x, cy, self.or);
            }
        }
    }
    /// The same over the whole width.
    pub fn wide(&self, g: &mut G, l: &mut List, len: usize, get: &mut dyn FnMut(usize) -> (String, String, bool)) {
        let top = l.window(9, len);
        for i in top..len.min(top + 9) {
            let cy = 118. + 64. * (i - top) as f32;
            let (n, v, now) = get(i);
            let cur = i == l.at;
            let c = if now { self.or } else if cur { self.tx } else { self.mu };
            let vw = if v.is_empty() { 0. } else { g.text(24, &v, 976., cy, if now { self.or } else { self.mu }, Al::R) + 20. };
            g.fit(28, &n, 48., cy, 928. - vw, c, Al::L);
            if cur {
                g.mark(30., cy, self.or);
            }
        }
    }
    /// A word in place of a list or a picture.
    pub fn empty(&self, g: &mut G, title: &str, text: &str) {
        let y = g.title(&[60, 52], title, 48., 200., 860., 2, self.tx);
        g.para(28, 0., text, 48., y + 16., 800., 40., 6, self.mu);
    }
    /// A question or a message in the colours of the case.
    pub fn toast(&self, g: &mut G, s: &str) {
        g.toast(s)
    }
}

/// A compact disc with `art` (or a night city) in the middle of it.
pub fn disc(g: &mut G, cx: f32, cy: f32, art: Option<&Img>, c: &Case) {
    let dark = !g.light;
    // the well it lies in
    let (w0, w1) = if dark { (0x0C0C0B, 0x3B3B39) } else { (0xC9C6BB, 0xF4F2EC) };
    let p = PathBuilder::from_circle(cx, cy, 220.).unwrap();
    g.fill(&p, G::linear((cx, cy - 220.), (cx, cy + 220.), &[(0., rgb(w0)), (1., rgb(w1))]));
    let (a, b) = if dark { (0x0B0B0B, 0x171716) } else { (0x9D9A8F, 0xD3D0C6) };
    let p = PathBuilder::from_circle(cx, cy, 216.).unwrap();
    g.fill(&p, G::radial((cx, cy), 216., &[(0., rgb(b)), (0.94, rgb(b)), (1., rgb(a))]));
    g.shadow(cx - 202., cy - 194., 404., 404., 202., 18., C(0, 0.4));
    const S: [(f32, u32); 18] = [
        (0., 0xD9DADD), (0.05, 0xF7F7F8), (0.10, 0xC9CCD2), (0.14, 0xBFE3E6), (0.18, 0xD8C9EE), (0.22, 0xF3D9C9),
        (0.27, 0xD5D7DA), (0.38, 0xAEB2B8), (0.47, 0xD9DADD), (0.54, 0xFAFAFA), (0.59, 0xCFD2D6), (0.63, 0xC6E6D6),
        (0.67, 0xC7D3F0), (0.71, 0xEFD2DF), (0.76, 0xD2D4D8), (0.88, 0xABAFB5), (0.96, 0xD0D2D6), (1., 0xD9DADD),
    ];
    let (r, x0, y0) = (202f32, (cx - 202.) as i32, (cy - 202.) as i32);
    let mut px = vec![0u8; 404 * 404 * 4];
    for y in 0..404 {
        for x in 0..404 {
            let (dx, dy) = (x as f32 + 0.5 - r, y as f32 + 0.5 - r);
            let d = (dx * dx + dy * dy).sqrt();
            let cov = (r - d + 0.5).clamp(0., 1.);
            if cov <= 0. {
                continue;
            }
            let t = ((dx.atan2(-dy) / std::f32::consts::TAU) - 20. / 360.).rem_euclid(1.);
            let k = S.iter().position(|s| s.0 > t).unwrap_or(S.len() - 1).max(1);
            let (lo, hi) = (S[k - 1], S[k]);
            let f = (t - lo.0) / (hi.0 - lo.0);
            // fine grooves, a light rim, a sheen from the upper left
            let groove = if d as i32 % 4 == 0 { 0.955 } else { 1. };
            let rim = if d > r - 9. { 0.16 } else { 0. } + if d > r - 2. { 0.4 } else { 0. };
            let sheen = (0.3 - ((dx * 0.5 + dy * 0.87) / r + 1.) * 0.44).max(0.);
            for (i, s) in [16, 8, 0].into_iter().enumerate() {
                let v = |c: u32| (c >> s & 255) as f32;
                let v = (v(lo.1) + (v(hi.1) - v(lo.1)) * f) * groove;
                let v = v + (255. - v) * (rim + sheen).min(1.);
                px[(y * 404 + x) * 4 + i] = (v * cov) as u8;
            }
            px[(y * 404 + x) * 4 + 3] = (255. * cov) as u8;
        }
    }
    g.img(&Img { w: 404, h: 404, px, opaque: false }, x0, y0);
    let lr = 125.;
    match art {
        Some(i) => g.img_r(&i.cover(250, 250), (cx - lr) as i32, (cy - lr) as i32, lr),
        None => {
            let i = city();
            g.img_r(&i, (cx - lr) as i32, (cy - lr) as i32, lr)
        }
    }
    g.circle(cx, cy, 38., C(0, 0.18));
    g.circle(cx, cy, 36., C(0xECEEF0, 0.92));
    // the spindle
    g.shadow(cx - 26., cy - 20., 52., 52., 26., 10., c.shadow);
    let p = PathBuilder::from_circle(cx, cy, 26.).unwrap();
    g.fill(&p, G::radial((cx - 6., cy - 11.), 34., &[(0., rgb(c.knob[0])), (1., rgb(c.knob[1]))]));
}
/// A song without a picture gets a night city.
fn city() -> Img {
    let (w, k) = (250usize, 1.25f32);
    let mut px = vec![0u8; w * w * 4];
    let houses = [(0, 160, 200, 40), (22, 118, 24, 82), (50, 138, 20, 62), (74, 128, 18, 72), (112, 134, 22, 66), (138, 112, 16, 88), (158, 128, 24, 72)];
    let lamps = [(29, 126), (36, 138), (144, 122), (80, 138), (165, 138)];
    for y in 0..w {
        for x in 0..w {
            let (fx, fy) = (x as f32 / k, y as f32 / k);
            let d = ((fx - 100.).powi(2) + (fy - 58.).powi(2)).sqrt();
            let mix = |a: u32, b: u32, t: f32| {
                let t = t.clamp(0., 1.);
                [16, 8, 0].map(|s| ((a >> s & 255) as f32 * (1. - t) + (b >> s & 255) as f32 * t) as u8)
            };
            let mut c = if d < 27.8 { mix(0xF08A3C, 0xF6B05A, (27.8 - d) * k) } else { mix(0x17324A, 0xF08A3C, (40.4 - d) * k) };
            let (ix, iy) = (fx as i32, fy as i32);
            if houses.iter().any(|h| ix >= h.0 && ix < h.0 + h.2 && iy >= h.1 && iy < h.1 + h.3) {
                c = mix(0x0C1C2A, 0, 0.);
            }
            if lamps.iter().any(|l| ix >= l.0 && ix < l.0 + 4 && iy >= l.1 && iy < l.1 + 6) {
                c = mix(0xF6B05A, 0, 0.);
            }
            let o = (y * w + x) * 4;
            px[o..o + 3].copy_from_slice(&c);
            px[o + 3] = 255;
        }
    }
    Img { w, h: w, px, opaque: true }
}

/// The name of a song: two large lines, or three small ones when it is long. Returns the bottom, 250 at most.
pub fn heading(g: &mut G, s: &str, x: f32, max: f32, c: C) -> f32 {
    for (px, lines) in [(76, 2), (64, 2), (52, 2), (44, 3), (38, 4)] {
        if g.ty.wrap(s, px, -(px as f32) * 0.02, max, 99).len() <= lines || px == 38 {
            return g.title(&[px], s, x, 80., max, lines, c);
        }
    }
    80.
}
