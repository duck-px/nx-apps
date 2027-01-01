//! Pictures: PNG, JPEG, WebP; area scaling; loading in the background.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Premultiplied RGBA.
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
    pub opaque: bool,
}
/// More than this many pixels are not worth the memory of the device.
const MAX: usize = 50_000_000;

impl Img {
    fn new(w: usize, h: usize, mut px: Vec<u8>) -> Img {
        let mut opaque = true;
        for p in px.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a != 255 {
                opaque = false;
                for c in &mut p[..3] {
                    *c = ((*c as u32 * a + 127) / 255) as u8;
                }
            }
        }
        Img { w, h, px, opaque }
    }
    pub fn open(path: &Path) -> Option<Img> {
        Self::decode(&std::fs::read(path).ok()?)
    }
    pub fn decode(b: &[u8]) -> Option<Img> {
        if b.starts_with(b"\x89PNG") {
            let mut d = png::Decoder::new(std::io::Cursor::new(b));
            d.set_transformations(png::Transformations::normalize_to_color8());
            let mut r = d.read_info().ok()?;
            let mut buf = vec![0; r.output_buffer_size().filter(|n| *n <= MAX * 4)?];
            let i = r.next_frame(&mut buf).ok()?;
            let (w, h) = (i.width as usize, i.height as usize);
            let buf = &buf[..i.buffer_size()];
            let px = match i.color_type {
                png::ColorType::Rgba => buf.to_vec(),
                png::ColorType::Rgb => buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect(),
                png::ColorType::Grayscale => buf.iter().flat_map(|&v| [v, v, v, 255]).collect(),
                png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).flat_map(|p| [p[0], p[0], p[0], p[1]]).collect(),
                _ => return None,
            };
            Some(Img::new(w, h, px))
        } else if b.starts_with(&[0xFF, 0xD8]) {
            use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
            let o = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGBA);
            let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(b), o);
            d.decode_headers().ok()?;
            let (w, h) = d.dimensions()?;
            if w * h > MAX {
                return None;
            }
            Some(Img::new(w, h, d.decode().ok()?))
        } else if b.len() > 12 && &b[8..12] == b"WEBP" {
            let mut d = image_webp::WebPDecoder::new(std::io::Cursor::new(b)).ok()?;
            let (w, h) = d.dimensions();
            let (w, h) = (w as usize, h as usize);
            if w * h > MAX {
                return None;
            }
            let mut buf = vec![0; d.output_buffer_size()?];
            let alpha = d.has_alpha();
            d.read_image(&mut buf).ok()?;
            let px = if alpha { buf } else { buf.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect() };
            Some(Img::new(w, h, px))
        } else {
            None
        }
    }
    /// To exactly w x h: the part `from` (x, y, w, h) averaged.
    fn area(&self, from: (f32, f32, f32, f32), w: usize, h: usize) -> Img {
        let axis = |start: f32, len: f32, n: usize, max: usize| -> Vec<(usize, Vec<u32>)> {
            let k = len / n as f32;
            (0..n)
                .map(|i| {
                    let (mut a, mut b) = (start + i as f32 * k, start + (i + 1) as f32 * k);
                    if k < 1. {
                        // enlarging: between the two nearest
                        let c = (a + b) / 2.;
                        (a, b) = (c - 0.5, c + 0.5);
                    }
                    let (a, b) = (a.max(0.), b.min(max as f32));
                    let (i0, i1) = (a.floor() as usize, (b.ceil() as usize).clamp(a.floor() as usize + 1, max));
                    let i0 = i0.min(max - 1);
                    let ws: Vec<f32> = (i0..i1.max(i0 + 1))
                        .map(|p| ((p as f32 + 1.).min(b) - (p as f32).max(a)).max(1e-4))
                        .collect();
                    let sum: f32 = ws.iter().sum();
                    let mut q: Vec<u32> = ws.iter().map(|v| (v / sum * 4096.) as u32).collect();
                    let miss = 4096 - q.iter().sum::<u32>();
                    q[0] += miss;
                    (i0, q)
                })
                .collect()
        };
        let xs = axis(from.0, from.2, w, self.w);
        let ys = axis(from.1, from.3, h, self.h);
        let mut out = vec![0u8; w * h * 4];
        let mut rows: HashMap<usize, Vec<u16>> = HashMap::new();
        for (y, (y0, wy)) in ys.iter().enumerate() {
            rows.retain(|k, _| k >= y0);
            let mut acc = vec![0u32; w * 4];
            for (j, wv) in wy.iter().enumerate() {
                let sy = y0 + j;
                let row = rows.entry(sy).or_insert_with(|| {
                    let src = &self.px[sy * self.w * 4..(sy + 1) * self.w * 4];
                    let mut r = Vec::with_capacity(w * 4);
                    for (x0, wx) in &xs {
                        let mut s = [0u32; 4];
                        for (i, wv) in wx.iter().enumerate() {
                            let p = &src[(x0 + i) * 4..(x0 + i) * 4 + 4];
                            for c in 0..4 {
                                s[c] += p[c] as u32 * wv;
                            }
                        }
                        r.extend(s.map(|v| (v >> 6) as u16)); // 14 bits
                    }
                    r
                });
                for (a, r) in acc.iter_mut().zip(row.iter()) {
                    *a += *r as u32 * wv;
                }
            }
            for (o, a) in out[y * w * 4..(y + 1) * w * 4].iter_mut().zip(&acc) {
                *o = ((a + (1 << 17)) >> 18).min(255) as u8;
            }
        }
        Img { w, h, px: out, opaque: self.opaque }
    }
    pub fn png(&self) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, self.w as u32, self.h as u32);
        e.set_color(if self.opaque { png::ColorType::Rgb } else { png::ColorType::Rgba });
        let mut w = e.write_header().ok()?;
        if self.opaque {
            w.write_image_data(&self.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>()).ok()?;
        } else {
            let un = |c: u8, a: u8| if a == 0 { 0 } else { ((c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8 };
            w.write_image_data(&self.px.chunks_exact(4).flat_map(|p| [un(p[0], p[3]), un(p[1], p[3]), un(p[2], p[3]), p[3]]).collect::<Vec<_>>()).ok()?;
        }
        w.finish().ok()?;
        Some(out)
    }
    /// Fills w x h, cutting what sticks out.
    pub fn cover(&self, w: usize, h: usize) -> Img {
        let k = (self.w as f32 / w as f32).min(self.h as f32 / h as f32);
        let (sw, sh) = (w as f32 * k, h as f32 * k);
        self.area(((self.w as f32 - sw) / 2., (self.h as f32 - sh) / 2., sw, sh), w, h)
    }
    /// All of it inside w x h (never enlarged past `most` times).
    pub fn inside(&self, w: usize, h: usize, most: f32) -> Img {
        let k = (w as f32 / self.w as f32).min(h as f32 / self.h as f32).min(most);
        let (nw, nh) = ((self.w as f32 * k).round().max(1.) as usize, (self.h as f32 * k).round().max(1.) as usize);
        self.area((0., 0., self.w as f32, self.h as f32), nw, nh)
    }
    pub fn turned(&self, quarter: u8) -> Img {
        let (w, h) = if quarter % 2 == 1 { (self.h, self.w) } else { (self.w, self.h) };
        let mut px = vec![0; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let (sx, sy) = match quarter % 4 {
                    1 => (y, self.h - 1 - x),
                    2 => (self.w - 1 - x, self.h - 1 - y),
                    3 => (self.w - 1 - y, x),
                    _ => (x, y),
                };
                let (d, s) = ((y * w + x) * 4, (sy * self.w + sx) * 4);
                px[d..d + 4].copy_from_slice(&self.px[s..s + 4]);
            }
        }
        Img { w, h, px, opaque: self.opaque }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Fit {
    Cover,
    Inside,
    /// Inside, but small pictures (pixel art, screenshots) may be enlarged.
    Zoom,
}
type Ask = (PathBuf, usize, usize, Fit);

/// Pictures read and scaled by two threads. `get` gives what is ready and asks for the rest; the newest ask first.
pub struct Loader {
    want: Arc<(Mutex<Vec<Ask>>, std::sync::Condvar)>,
    rx: Receiver<(Ask, Option<Img>)>,
    have: HashMap<Ask, (Option<Arc<Img>>, u64)>,
    bytes: usize,
    clock: u64,
    _tx: Sender<(Ask, Option<Img>)>,
}
const KEEP: usize = 48 << 20;

impl Default for Loader {
    fn default() -> Self {
        Self::new()
    }
}
impl Loader {
    pub fn new() -> Loader {
        let (tx, rx) = channel();
        let want: Arc<(Mutex<Vec<Ask>>, std::sync::Condvar)> = Arc::default();
        for _ in 0..2 {
            let (want, tx) = (want.clone(), tx.clone());
            std::thread::spawn(move || loop {
                let ask = {
                    let mut q = want.0.lock().unwrap();
                    loop {
                        if let Some(a) = q.pop() {
                            break a;
                        }
                        q = want.1.wait(q).unwrap();
                    }
                };
                let img = Img::open(&ask.0).filter(|i| i.w > 0 && i.h > 0).map(|i| match ask.3 {
                    Fit::Cover => i.cover(ask.1, ask.2),
                    Fit::Inside => i.inside(ask.1, ask.2, 1.),
                    Fit::Zoom => i.inside(ask.1, ask.2, 8.),
                });
                if tx.send((ask, img)).is_err() {
                    return;
                }
            });
        }
        Loader { want, rx, have: HashMap::new(), bytes: 0, clock: 0, _tx: tx }
    }
    /// Some(None): the file cannot be read. None: not yet.
    pub fn get(&mut self, p: &Path, w: usize, h: usize, fit: Fit) -> Option<Option<Arc<Img>>> {
        self.clock += 1;
        let ask = (p.to_path_buf(), w, h, fit);
        if let Some((i, used)) = self.have.get_mut(&ask) {
            *used = self.clock;
            return Some(i.clone());
        }
        let mut q = self.want.0.lock().unwrap();
        q.retain(|a| *a != ask);
        q.push(ask);
        if q.len() > 40 {
            q.remove(0);
        }
        drop(q);
        self.want.1.notify_one();
        None
    }
    /// Something new has come: draw again.
    pub fn poll(&mut self) -> bool {
        let mut new = false;
        while let Ok((ask, img)) = self.rx.try_recv() {
            new = true;
            self.clock += 1;
            self.bytes += img.as_ref().map_or(0, |i| i.px.len());
            if let Some((Some(old), _)) = self.have.insert(ask, (img.map(Arc::new), self.clock)) {
                self.bytes -= old.px.len();
            }
        }
        while self.bytes > KEEP && self.have.len() > 1 {
            let k = self.have.iter().min_by_key(|(_, v)| v.1).map(|(k, _)| k.clone()).unwrap();
            if let Some((Some(i), _)) = self.have.remove(&k) {
                self.bytes -= i.px.len();
            }
        }
        new
    }
    /// The file has changed or is gone.
    pub fn forget(&mut self, p: &Path) {
        let bytes = &mut self.bytes;
        self.have.retain(|k, v| {
            let keep = k.0 != p;
            if !keep {
                *bytes -= v.0.as_ref().map_or(0, |i| i.px.len());
            }
            keep
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scale() {
        let px: Vec<u8> = (0..64).flat_map(|i| if i % 2 == 0 { [0, 0, 0, 255] } else { [200, 200, 200, 255] }).collect();
        let i = Img::new(8, 8, px);
        let s = i.cover(4, 4);
        assert!(s.px.chunks(4).all(|p| (99..=101).contains(&p[0]) && p[3] == 255));
        assert_eq!((i.inside(100, 40, 8.).w, i.inside(100, 40, 1.).w), (40, 8));
        assert_eq!(i.cover(20, 10).px.len(), 800);
    }
    #[test]
    fn png_and_back() {
        let i = Img::new(1, 2, vec![200, 100, 0, 128, 9, 9, 9, 255]);
        let j = Img::decode(&i.png().unwrap()).unwrap();
        assert!(i.px.iter().zip(&j.px).all(|(a, b)| a.abs_diff(*b) < 2) && !j.opaque);
    }
    #[test]
    fn turn() {
        let i = Img::new(2, 1, vec![1, 1, 1, 255, 2, 2, 2, 255]);
        let t = i.turned(1);
        assert_eq!((t.w, t.h, t.px[0], t.px[4]), (1, 2, 1, 2));
        assert_eq!(i.turned(2).px[0], 2);
    }
    #[test]
    fn broken() {
        assert!(Img::decode(b"\x89PNG\r\n\x1a\nxx").is_none());
        assert!(Img::decode(&[0xFF, 0xD8, 0, 0]).is_none());
        assert!(Img::decode(b"").is_none());
    }
}
