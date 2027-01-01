//! Text: the firmware's font, glyphs kept ready.
use fontdue::{Font, FontSettings};
use std::collections::HashMap;

pub struct Glyph {
    pub w: usize,
    pub h: usize,
    pub x: i32,
    pub y: i32, // of the bottom edge, up from the base line
    pub adv: f32,
    pub a: Vec<u8>,
}
pub struct Type {
    font: Font,
    cache: HashMap<(char, u16), Glyph>,
}
impl Type {
    pub fn load(path: &std::path::Path) -> Type {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("no font {}: {e}", path.display()));
        let font = Font::from_bytes(bytes, FontSettings { scale: 40., ..Default::default() }).expect("a broken font");
        Type { font, cache: HashMap::new() }
    }
    pub fn glyph(&mut self, c: char, px: u16) -> &Glyph {
        // the no-break space looks like a space; what the font does not have is a "?"
        let c = if c == '\u{a0}' { ' ' } else { c };
        let font = &self.font;
        self.cache.entry((c, px)).or_insert_with(|| {
            let c = if font.lookup_glyph_index(c) == 0 && !c.is_whitespace() { '?' } else { c };
            let (m, a) = font.rasterize(c, px as f32);
            Glyph { w: m.width, h: m.height, x: m.xmin, y: m.ymin, adv: m.advance_width, a }
        })
    }
    pub fn kern(&self, a: char, b: char, px: u16) -> f32 {
        self.font.horizontal_kern(a, b, px as f32).unwrap_or(0.)
    }
    /// The width with `track` px added after each letter.
    pub fn width(&mut self, s: &str, px: u16, track: f32) -> f32 {
        let mut w = 0.;
        let mut last = None;
        for c in s.chars() {
            if let Some(l) = last {
                w += self.kern(l, c, px) + track;
            }
            w += self.glyph(c, px).adv;
            last = Some(c);
        }
        w
    }
    /// Cut with "…" to fit.
    pub fn fit(&mut self, s: &str, px: u16, track: f32, max: f32) -> String {
        if self.width(s, px, track) <= max {
            return s.to_string();
        }
        let v: Vec<char> = s.chars().collect();
        let (mut lo, mut hi) = (0, v.len());
        let make = |n: usize| {
            let t: String = v[..n].iter().collect();
            format!("{}…", t.trim_end_matches([' ', ',', '.', '-', ':', '\u{a0}']))
        };
        while lo < hi {
            let mid = (lo + hi).div_ceil(2);
            if self.width(&make(mid), px, track) <= max {
                lo = mid
            } else {
                hi = mid - 1
            }
        }
        make(lo)
    }
    /// Words into lines; a word longer than a line is cut. The last of `lines` takes "…" when there is more.
    pub fn wrap(&mut self, s: &str, px: u16, track: f32, max: f32, lines: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for para in s.split('\n') {
            let mut cur = String::new();
            for w in para.split(' ').filter(|w| !w.is_empty()) {
                let t = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
                if cur.is_empty() || self.width(&t, px, track) <= max {
                    cur = t
                } else {
                    out.push(std::mem::replace(&mut cur, w.to_string()));
                }
            }
            out.push(cur);
        }
        if out.len() > lines {
            let rest = out[lines - 1..].join(" ");
            out.truncate(lines - 1);
            out.push(rest);
        }
        out.iter().map(|l| self.fit(l, px, track, max)).collect()
    }
}
