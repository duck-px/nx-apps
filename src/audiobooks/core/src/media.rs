//! Lengths, tags and chapters of audio files, read straight from the containers.
//!
//! Nothing here trusts the file: every read is bounds-checked and every size is capped, so a damaged
//! download costs a wrong length at worst.

use std::fs::File;
use std::io::{BufReader, Read, Seek};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub start_ms: u64,
    pub title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Media {
    pub ms: u64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub marks: Vec<Mark>,
}

/// The formats the firmware's music service plays that a book can come in.
pub const EXTS: [&str; 8] = ["mp3", "m4b", "m4a", "flac", "ogg", "opus", "wav", "aac"];
const MAX_TAG: u64 = 64 << 20; // covers make big tags
const MAX_TEXT: usize = 4096;
const MAX_MARKS: usize = 2000;

pub fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
}

pub fn read(p: &Path) -> Media {
    let Ok(f) = File::open(p) else { return Media::default() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut r = Src { r: BufReader::with_capacity(32 << 10, f), len };
    let mut m = match ext(p).as_str() {
        "mp3" => mp3(&mut r),
        "m4b" | "m4a" => mp4(&mut r),
        "flac" => flac(&mut r),
        "ogg" | "opus" => ogg(&mut r),
        "wav" => wav(&mut r),
        "aac" => adts(&mut r),
        _ => None,
    }
    .unwrap_or_default();
    tidy_marks(&mut m);
    m
}

/// Chapters in order, inside the file, the first one from the very beginning.
fn tidy_marks(m: &mut Media) {
    let ms = m.ms;
    m.marks.retain(|c| ms == 0 || c.start_ms + 500 < ms);
    m.marks.sort_by_key(|c| c.start_ms);
    m.marks.dedup_by_key(|c| c.start_ms);
    if m.marks.len() < 2 {
        m.marks.clear();
    } else if m.marks[0].start_ms < 3000 {
        m.marks[0].start_ms = 0;
    } else {
        m.marks.insert(0, Mark::default());
    }
}

// ------------------------------------------------------------------ reading
struct Src {
    r: BufReader<File>,
    len: u64,
}
impl Src {
    fn at(&mut self, pos: u64, n: usize) -> Option<Vec<u8>> {
        if pos.checked_add(n as u64)? > self.len {
            return None;
        }
        self.seek(pos)?;
        let mut b = vec![0; n];
        self.r.read_exact(&mut b).ok()?;
        Some(b)
    }
    /// Up to n bytes: less at the end of the file.
    fn some(&mut self, pos: u64, n: usize) -> Vec<u8> {
        let n = (self.len.saturating_sub(pos)).min(n as u64) as usize;
        self.at(pos, n).unwrap_or_default()
    }
    fn seek(&mut self, pos: u64) -> Option<()> {
        // seek_relative keeps the buffer: walking frames would be slow without it
        let cur = self.r.stream_position().ok()?;
        self.r.seek_relative(pos as i64 - cur as i64).ok()
    }
}

fn be16(b: &[u8], i: usize) -> Option<u64> {
    Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u64)
}
fn be32(b: &[u8], i: usize) -> Option<u64> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as u64)
}
fn be64(b: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(i..i + 8)?.try_into().ok()?))
}
fn le32(b: &[u8], i: usize) -> Option<u64> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?) as u64)
}
fn ratio_ms(units: u64, rate: u64) -> u64 {
    if rate == 0 {
        return 0;
    }
    ((units as u128 * 1000 / rate as u128).min(u64::MAX as u128 / 4)) as u64
}

// ------------------------------------------------------------------ text
fn clean(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn cp1251(b: &[u8]) -> String {
    const HI: &str = "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏђ‘’“”•–— ™љ›њќћџ ЎўЈ¤Ґ¦§Ё©Є«¬ ®Ї°±Ііґµ¶·ё№є»јЅѕї";
    let hi: Vec<char> = HI.chars().collect();
    b.iter()
        .map(|&c| match c {
            0..=0x7F => c as char,
            0x80..=0xBF => hi.get(c as usize - 0x80).copied().unwrap_or(' '),
            _ => char::from_u32(0x410 + (c as u32 - 0xC0)).unwrap_or(' '),
        })
        .collect()
}

/// "Latin-1" bytes of old Russian tags are really UTF-8 or Windows-1251.
fn legacy(b: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(b) {
        return s.into();
    }
    let high = b.iter().filter(|c| **c >= 0x80).count();
    let cyr = b.iter().filter(|c| **c >= 0xC0 || **c == 0xA8 || **c == 0xB8).count();
    // a word or more of them: Cyrillic; a lone accent: Western
    if high >= 3 && cyr * 4 >= high * 3 {
        cp1251(b)
    } else {
        b.iter().map(|c| *c as char).collect()
    }
}

/// The same for a string that a tagger already widened to Unicode byte by byte ("Ãîãîëü").
fn unmojibake(s: String) -> String {
    let odd = s.chars().filter(|c| ('\u{C0}'..='\u{FF}').contains(c)).count();
    let all = s.chars().filter(|c| c.is_alphabetic()).count();
    if odd >= 3 && odd * 10 >= all * 7 && s.chars().all(|c| (c as u32) < 256) {
        return legacy(&s.chars().map(|c| c as u8).collect::<Vec<_>>());
    }
    s
}

fn id3_text(b: &[u8]) -> String {
    let Some((&enc, t)) = b.split_first() else { return String::new() };
    let t = &t[..t.len().min(MAX_TEXT)];
    let wide = |t: &[u8], le: bool| {
        let u: Vec<u16> = t
            .chunks_exact(2)
            .map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) })
            .take_while(|c| *c != 0)
            .collect();
        String::from_utf16_lossy(&u)
    };
    let s = match enc {
        1 if t.starts_with(&[0xFE, 0xFF]) => wide(&t[2..], false),
        1 if t.starts_with(&[0xFF, 0xFE]) => wide(&t[2..], true),
        1 => wide(t, true),
        2 => wide(t, false),
        _ => legacy(t.split(|c| *c == 0).next().unwrap_or(&[])),
    };
    clean(&unmojibake(s))
}

// ------------------------------------------------------------------ MP3
fn syncsafe(v: u64) -> u64 {
    (v & 0x7F) | (v >> 1 & 0x3F80) | (v >> 2 & 0x1F_C000) | (v >> 3 & 0xFE0_0000)
}

/// Frames of one ID3v2 tag body: (id, data).
fn id3_frames(b: &[u8], ver: u8, mut f: impl FnMut(&[u8], &[u8])) {
    let (idl, hl) = if ver == 2 { (3, 6) } else { (4, 10) };
    let mut p = 0;
    while let Some(h) = b.get(p..p + hl) {
        if h[0] == 0 {
            break;
        }
        let n = match ver {
            2 => (h[3] as u64) << 16 | (h[4] as u64) << 8 | h[5] as u64,
            4 => {
                let raw = be32(h, 4).unwrap_or(0);
                // iTunes writes plain sizes in v2.4 tags too
                if raw & 0x8080_8080 != 0 { raw } else { syncsafe(raw) }
            }
            _ => be32(h, 4).unwrap_or(0),
        } as usize;
        let Some(d) = p.checked_add(hl).and_then(|s| b.get(s..s.checked_add(n)?)) else { break };
        f(&h[..idl], d);
        p += hl + n;
    }
}

fn id3v2(r: &mut Src, m: &mut Media) -> u64 {
    let mut end = 0;
    // some files carry two tags in a row
    for _ in 0..4 {
        let h = r.some(end, 10);
        if h.len() < 10 || &h[..3] != b"ID3" {
            break;
        }
        let (ver, flags) = (h[3], h[5]);
        let n = syncsafe(be32(&h, 6).unwrap_or(0));
        let start = end + 10;
        end = start + n + if flags & 0x10 != 0 { 10 } else { 0 };
        if n > MAX_TAG || !(2..=4).contains(&ver) {
            continue;
        }
        let mut b = r.some(start, n as usize);
        if flags & 0x80 != 0 && ver < 4 {
            let mut o = Vec::with_capacity(b.len());
            let mut prev = 0;
            for c in b {
                if !(prev == 0xFF && c == 0) {
                    o.push(c);
                }
                prev = c;
            }
            b = o;
        }
        let mut body = &b[..];
        if flags & 0x40 != 0 && ver > 2 {
            let x = be32(body, 0).unwrap_or(0);
            let skip = if ver == 4 { syncsafe(x) } else { x + 4 };
            body = body.get(skip as usize..).unwrap_or(&[]);
        }
        let mut band = String::new();
        id3_frames(body, ver, |id, d| match id {
            b"TIT2" | b"TT2" => m.title = id3_text(d),
            b"TALB" | b"TAL" => m.album = id3_text(d),
            b"TPE1" | b"TP1" => m.artist = id3_text(d),
            b"TPE2" | b"TP2" => band = id3_text(d),
            b"CHAP" if m.marks.len() < MAX_MARKS => {
                let z = d.iter().position(|c| *c == 0).unwrap_or(d.len());
                if let (Some(s), Some(sub)) = (be32(d, z + 1), d.get(z + 17..)) {
                    let mut t = String::new();
                    id3_frames(sub, ver, |id, d| {
                        if id == b"TIT2" {
                            t = id3_text(d)
                        }
                    });
                    m.marks.push(Mark { start_ms: s, title: t });
                }
            }
            _ => {}
        });
        if !band.is_empty() {
            m.artist = band; // the author; TPE1 is often the reader
        }
    }
    end
}

struct Frame {
    len: u64,
    rate: u64,
    samples: u64,
    kbps: u64,
    side: usize, // from the header to the Xing tag
    kind: u32,   // version, layer and rate: the same in every frame of a file
}

fn mp3_frame(b: &[u8]) -> Option<Frame> {
    let h = be32(b, 0)? as u32;
    if h >> 21 != 0x7FF {
        return None;
    }
    let (ver, layer, br, sr) = (h >> 19 & 3, h >> 17 & 3, (h >> 12 & 15) as usize, (h >> 10 & 3) as usize);
    if ver == 1 || layer == 0 || br == 0 || br == 15 || sr == 3 {
        return None;
    }
    const V1L1: [u64; 15] = [0, 32, 64, 96, 128, 160, 192, 224, 256, 288, 320, 352, 384, 416, 448];
    const V1L2: [u64; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384];
    const V1L3: [u64; 15] = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const V2L1: [u64; 15] = [0, 32, 48, 56, 64, 80, 96, 112, 128, 144, 160, 176, 192, 224, 256];
    const V2L23: [u64; 15] = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    let v1 = ver == 3;
    let kbps = match (v1, layer) {
        (true, 3) => V1L1[br],
        (true, 2) => V1L2[br],
        (true, _) => V1L3[br],
        (false, 3) => V2L1[br],
        (false, _) => V2L23[br],
    };
    let rate = [44100, 48000, 32000][sr] >> match ver { 3 => 0, 2 => 1, _ => 2 };
    let pad = (h >> 9 & 1) as u64;
    let samples = match (layer, v1) { (3, _) => 384, (1, false) => 576, _ => 1152 };
    let len = if layer == 3 { (12000 * kbps / rate + pad) * 4 } else { samples / 8 * 1000 * kbps / rate + pad };
    let mono = h >> 6 & 3 == 3;
    let side = match (v1, mono) { (true, false) => 32, (true, true) | (false, false) => 17, _ => 9 };
    Some(Frame { len, rate, samples, kbps, side: 4 + side, kind: h & 0x001E_0C00 })
}

/// The first frame at or after pos that another frame of the same kind follows.
fn mp3_sync(r: &mut Src, pos: u64, span: usize) -> Option<(u64, Frame)> {
    let b = r.some(pos, span + 4096);
    for i in 0..b.len().saturating_sub(4) {
        if b[i] != 0xFF {
            continue;
        }
        let Some(f) = mp3_frame(&b[i..]) else { continue };
        let next = i + f.len as usize;
        let last = pos + next as u64 >= r.len;
        if last || b.get(next..).and_then(mp3_frame).is_some_and(|n| n.kind == f.kind) {
            return Some((pos + i as u64, f));
        }
    }
    None
}

fn mp3(r: &mut Src) -> Option<Media> {
    let mut m = Media::default();
    let tag_end = id3v2(r, &mut m);
    let mut end = r.len;
    if let Some(t) = r.len.checked_sub(128).and_then(|p| r.at(p, 128)).filter(|t| &t[..3] == b"TAG") {
        end -= 128;
        for (to, a, b) in [(&mut m.title, 3, 33), (&mut m.artist, 33, 63), (&mut m.album, 63, 93)] {
            if to.is_empty() {
                *to = clean(&legacy(t[a..b].split(|c| *c == 0).next().unwrap_or(&[])));
            }
        }
    }
    let Some((start, f)) = mp3_sync(r, tag_end, 256 << 10) else { return Some(m) };
    let head = r.some(start, 256);
    // the frame count, when the encoder wrote one
    let mut frames = 0;
    if head.get(f.side..f.side + 4).is_some_and(|t| t == b"Xing" || t == b"Info") {
        if be32(&head, f.side + 4)? & 1 != 0 {
            frames = be32(&head, f.side + 8)?;
        }
    } else if head.get(36..40) == Some(b"VBRI") {
        frames = be32(&head, 50)?;
    }
    if frames > 0 {
        m.ms = ratio_ms(frames * f.samples, f.rate);
        // a file cut short, or several glued together under the first one's header
        let kbps = (end - start) * 8 / m.ms.max(1);
        if (7..=330).contains(&kbps) {
            return Some(m);
        }
    }
    // a constant bitrate (the same all through the file) needs no counting
    let span = end.saturating_sub(start);
    let same = span > 1 << 20
        && (1..24).all(|i| mp3_sync(r, start + span / 24 * i, 4096).is_some_and(|(_, g)| g.kbps == f.kbps && g.kind == f.kind));
    m.ms = if same { span * 8 / f.kbps } else { ratio_ms(mp3_count(r, start, end) * f.samples, f.rate) };
    Some(m)
}

fn mp3_count(r: &mut Src, mut p: u64, end: u64) -> u64 {
    let (mut n, mut lost) = (0, 0);
    while p + 4 <= end {
        match r.at(p, 4).as_deref().and_then(mp3_frame) {
            Some(f) => {
                n += 1;
                p += f.len;
            }
            None => {
                lost += 1;
                match mp3_sync(r, p + 1, 64 << 10) {
                    Some((q, _)) if lost < 200 => p = q,
                    _ => break,
                }
            }
        }
    }
    n
}

// ------------------------------------------------------------------ AAC (ADTS)
fn adts(r: &mut Src) -> Option<Media> {
    let mut m = Media::default();
    let mut p = id3v2(r, &mut m);
    let (mut n, mut rate) = (0u64, 0u64);
    while let Some(h) = r.at(p, 7) {
        if h[0] != 0xFF || h[1] & 0xF6 != 0xF0 {
            break;
        }
        const R: [u64; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
        rate = *R.get((h[2] >> 2 & 15) as usize)?;
        let len = (h[3] as u64 & 3) << 11 | (h[4] as u64) << 3 | h[5] as u64 >> 5;
        if len < 7 {
            break;
        }
        n += (h[6] as u64 & 3) + 1;
        p += len;
    }
    m.ms = ratio_ms(n * 1024, rate);
    Some(m)
}

// ------------------------------------------------------------------ MP4
/// The boxes inside [a, b): (kind, body start, body end).
fn boxes(r: &mut Src, a: u64, b: u64) -> Vec<([u8; 4], u64, u64)> {
    let (mut out, mut p) = (Vec::new(), a);
    while p + 8 <= b && out.len() < 4096 {
        let Some(h) = r.at(p, 8) else { break };
        let kind: [u8; 4] = [h[4], h[5], h[6], h[7]];
        let (mut n, mut hl) = (be32(&h, 0).unwrap_or(0), 8);
        if n == 1 {
            n = r.at(p + 8, 8).and_then(|x| be64(&x, 0)).unwrap_or(0);
            hl = 16;
        } else if n == 0 {
            n = b - p;
        }
        let Some(e) = p.checked_add(n).filter(|e| n >= hl && *e <= b) else { break };
        out.push((kind, p + hl, e));
        p = e;
    }
    out
}
fn child(r: &mut Src, at: (u64, u64), path: &[&[u8; 4]]) -> Option<(u64, u64)> {
    let mut at = at;
    for k in path {
        let b = boxes(r, at.0, at.1).into_iter().find(|b| &b.0 == *k)?;
        at = (b.1, b.2);
    }
    Some(at)
}
fn body(r: &mut Src, at: (u64, u64), cap: u64) -> Option<Vec<u8>> {
    let n = at.1 - at.0;
    if n > cap { None } else { r.at(at.0, n as usize) }
}
/// Timescale and length of an mvhd or mdhd box.
fn clock(b: &[u8]) -> Option<(u64, u64)> {
    if *b.first()? == 1 { Some((be32(b, 20)?, be64(b, 24)?)) } else { Some((be32(b, 12)?, be32(b, 16)?)) }
}

fn mp4(r: &mut Src) -> Option<Media> {
    let mut m = Media::default();
    let len = r.len;
    let moov = child(r, (0, len), &[b"moov"])?;
    if let Some(b) = child(r, moov, &[b"mvhd"]).and_then(|a| body(r, a, 256)) {
        let (scale, dur) = clock(&b)?;
        m.ms = ratio_ms(dur, scale);
    }
    let traks: Vec<(u64, u64)> = boxes(r, moov.0, moov.1).into_iter().filter(|b| &b.0 == b"trak").map(|b| (b.1, b.2)).take(32).collect();
    let mut chap_ids: Vec<u64> = Vec::new();
    for &t in &traks {
        let Some(h) = child(r, t, &[b"mdia", b"hdlr"]).and_then(|a| body(r, a, 4096)) else { continue };
        if h.get(8..12) != Some(b"soun") {
            continue;
        }
        if let Some((s, d)) = child(r, t, &[b"mdia", b"mdhd"]).and_then(|a| body(r, a, 256)).and_then(|b| clock(&b)) {
            if s > 0 && d > 0 {
                m.ms = ratio_ms(d, s); // what the player counts
            }
        }
        if let Some(b) = child(r, t, &[b"tref", b"chap"]).and_then(|a| body(r, a, 256)) {
            chap_ids = b.chunks_exact(4).filter_map(|c| be32(c, 0)).collect();
        }
    }
    if let Some(udta) = child(r, moov, &[b"udta"]) {
        if let Some(ilst) = child(r, udta, &[b"meta"]).and_then(|a| child(r, (a.0 + 4, a.1), &[b"ilst"])) {
            let mut band = String::new();
            for (k, a, b) in boxes(r, ilst.0, ilst.1) {
                let to = match &k {
                    b"\xA9nam" => &mut m.title,
                    b"\xA9alb" => &mut m.album,
                    b"\xA9ART" => &mut m.artist,
                    b"aART" => &mut band,
                    _ => continue,
                };
                if let Some(d) = child(r, (a, b), &[b"data"]).and_then(|a| body(r, a, 64 << 10)) {
                    let t = d.get(8..).unwrap_or(&[]);
                    *to = clean(&unmojibake(String::from_utf8_lossy(&t[..t.len().min(MAX_TEXT)]).into_owned()));
                }
            }
            if !band.is_empty() {
                m.artist = band;
            }
        }
        if let Some(b) = child(r, udta, &[b"chpl"]).and_then(|a| body(r, a, 1 << 20)) {
            chpl(&b, &mut m);
        }
    }
    // the chapter text track: full titles and no limit of 255, so it wins
    for &t in &traks {
        let id = child(r, t, &[b"tkhd"]).and_then(|a| body(r, a, 256)).and_then(|b| be32(&b, if *b.first()? == 1 { 20 } else { 12 }));
        if id.is_some_and(|i| chap_ids.contains(&i)) {
            if let Some(v) = text_track(r, t).filter(|v| v.len() >= m.marks.len().max(2)) {
                m.marks = v;
                break;
            }
        }
    }
    Some(m)
}

/// Nero chapters: a count, then 100 ns start times with short titles.
fn chpl(b: &[u8], m: &mut Media) {
    let mut p = if b.first() == Some(&1) { 9 } else { 5 };
    while let (Some(t), Some(&n)) = (be64(b, p), b.get(p + 8)) {
        let Some(s) = b.get(p + 9..p + 9 + n as usize) else { break };
        m.marks.push(Mark { start_ms: t / 10_000, title: clean(&legacy(s)) });
        p += 9 + n as usize;
        if m.marks.len() >= MAX_MARKS {
            break;
        }
    }
}

fn text_track(r: &mut Src, trak: (u64, u64)) -> Option<Vec<Mark>> {
    const CAP: u64 = 4 << 20;
    let (scale, _) = child(r, trak, &[b"mdia", b"mdhd"]).and_then(|a| body(r, a, 256)).and_then(|b| clock(&b))?;
    let stbl = child(r, trak, &[b"mdia", b"minf", b"stbl"])?;
    let get = |r: &mut Src, k: &[u8; 4]| child(r, stbl, &[k]).and_then(|a| body(r, a, CAP));
    let (stts, stsz, stsc) = (get(r, b"stts")?, get(r, b"stsz")?, get(r, b"stsc")?);
    let offs: Vec<u64> = match get(r, b"stco") {
        Some(b) => b.get(8..)?.chunks_exact(4).filter_map(|c| be32(c, 0)).collect(),
        None => get(r, b"co64")?.get(8..)?.chunks_exact(8).filter_map(|c| be64(c, 0)).collect(),
    };
    let fixed = be32(&stsz, 4)?;
    let count = (be32(&stsz, 8)? as usize).min(MAX_MARKS);
    let mut starts = Vec::new();
    let mut t = 0u64;
    for c in stts.get(8..)?.chunks_exact(8) {
        for _ in 0..be32(c, 0)? {
            if starts.len() >= count {
                break;
            }
            starts.push(t);
            t = t.checked_add(be32(c, 4)?)?;
        }
    }
    let runs: Vec<(u64, u64)> = stsc.get(8..)?.chunks_exact(12).filter_map(|c| Some((be32(c, 0)?, be32(c, 4)?))).collect();
    let (mut out, mut s) = (Vec::new(), 0usize);
    for (i, &off) in offs.iter().enumerate() {
        let per = runs.iter().rev().find(|x| x.0 <= i as u64 + 1)?.1;
        let mut p = off;
        for _ in 0..per {
            if s >= starts.len() {
                return Some(out);
            }
            let n = if fixed > 0 { fixed } else { be32(&stsz, 12 + s * 4)? };
            let d = r.some(p, n.min(MAX_TEXT as u64) as usize);
            let l = be16(&d, 0).unwrap_or(0) as usize;
            let txt = d.get(2..2 + l).unwrap_or(&[]);
            let title = if txt.starts_with(&[0xFE, 0xFF]) {
                String::from_utf16_lossy(&txt[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>())
            } else {
                legacy(txt)
            };
            out.push(Mark { start_ms: ratio_ms(starts[s], scale), title: clean(&title) });
            p = p.checked_add(n)?;
            s += 1;
        }
    }
    Some(out)
}

// ------------------------------------------------------------------ FLAC, Ogg, WAV
fn hms(s: &str) -> Option<u64> {
    let mut ms = 0f64;
    for p in s.trim().split(':') {
        ms = ms * 60.0 + p.parse::<f64>().ok().filter(|v| (0.0..1e6).contains(v))?;
    }
    Some((ms * 1000.0).round() as u64)
}

fn vorbis_comment(b: &[u8], m: &mut Media) -> Option<()> {
    let mut p = 4 + le32(b, 0)? as usize;
    let n = le32(b, p)?;
    p += 4;
    let mut names: Vec<(u32, String)> = Vec::new();
    let mut band = String::new();
    for _ in 0..n.min(10_000) {
        let l = le32(b, p)? as usize;
        let s = b.get(p + 4..p.checked_add(4)?.checked_add(l)?)?;
        p += 4 + l;
        let s = String::from_utf8_lossy(&s[..s.len().min(MAX_TEXT)]);
        let Some((k, v)) = s.split_once('=') else { continue };
        let v = clean(&unmojibake(v.into()));
        match k.to_ascii_uppercase().as_str() {
            "TITLE" => m.title = v,
            "ALBUM" => m.album = v,
            "ARTIST" => m.artist = v,
            "ALBUMARTIST" => band = v,
            k => {
                if let Some(x) = k.strip_prefix("CHAPTER") {
                    if let Some(i) = x.strip_suffix("NAME").and_then(|i| i.parse().ok()) {
                        names.push((i, v));
                    } else if let (Ok(i), Some(t)) = (x.parse::<u32>(), hms(&v)) {
                        if m.marks.len() < MAX_MARKS {
                            m.marks.push(Mark { start_ms: t, title: format!("\u{1}{i}") });
                        }
                    }
                }
            }
        }
    }
    for c in &mut m.marks {
        let i = c.title.strip_prefix('\u{1}').and_then(|i| i.parse::<u32>().ok());
        c.title = names.iter().find(|n| Some(n.0) == i).map(|n| n.1.clone()).unwrap_or_default();
    }
    if !band.is_empty() {
        m.artist = band;
    }
    Some(())
}

fn flac(r: &mut Src) -> Option<Media> {
    let mut m = Media::default();
    let mut p = id3v2(r, &mut m);
    if r.at(p, 4)? != b"fLaC" {
        return Some(m);
    }
    p += 4;
    loop {
        let h = r.at(p, 4)?;
        let n = be32(&h, 0)? & 0xFF_FFFF;
        match h[0] & 0x7F {
            0 => {
                let v = be64(&r.at(p + 4, 34)?, 10)?;
                m.ms = ratio_ms(v & 0xF_FFFF_FFFF, v >> 44);
            }
            4 => {
                let b = r.at(p + 4, n as usize)?;
                let _ = vorbis_comment(&b, &mut m);
            }
            _ => {}
        }
        p += 4 + n;
        if h[0] & 0x80 != 0 || p >= r.len {
            return Some(m);
        }
    }
}

fn ogg(r: &mut Src) -> Option<Media> {
    let mut m = Media::default();
    // the first packets: who we are, then the comments (they may span pages)
    let (mut p, mut serial, mut pkt, mut first) = (0u64, None, Vec::new(), Vec::new());
    'pages: while pkt.len() < (16 << 20) {
        let h = r.some(p, 27);
        if h.get(..4) != Some(b"OggS") || h.len() < 27 {
            break;
        }
        let segs = r.at(p + 27, h[26] as usize)?;
        let mut d = p + 27 + segs.len() as u64;
        let mine = *serial.get_or_insert(le32(&h, 14)?) == le32(&h, 14)?;
        for s in segs {
            if mine {
                pkt.extend(r.at(d, s as usize)?);
                if s < 255 {
                    if first.is_empty() {
                        first = std::mem::take(&mut pkt);
                    } else {
                        break 'pages;
                    }
                }
            }
            d += s as u64;
        }
        p = d;
    }
    let (rate, skip) = if first.starts_with(b"OpusHead") {
        (48000, u16::from_le_bytes([*first.get(10)?, *first.get(11)?]) as u64)
    } else if first.starts_with(b"\x01vorbis") {
        (le32(&first, 12)?, 0)
    } else {
        return Some(m);
    };
    if let Some(c) = pkt.strip_prefix(b"OpusTags").or(pkt.strip_prefix(b"\x03vorbis")) {
        let _ = vorbis_comment(c, &mut m);
    }
    // the last page knows the length
    let from = r.len.saturating_sub(128 << 10);
    let tail = r.some(from, 128 << 10);
    for i in (0..tail.len().saturating_sub(26)).rev() {
        if &tail[i..i + 4] == b"OggS" && le32(&tail, i + 14) == serial {
            let g = u64::from_le_bytes(tail[i + 6..i + 14].try_into().ok()?);
            if g != u64::MAX {
                m.ms = ratio_ms(g.saturating_sub(skip), rate);
                break;
            }
        }
    }
    Some(m)
}

fn wav(r: &mut Src) -> Option<Media> {
    let h = r.at(0, 12)?;
    if &h[..4] != b"RIFF" || &h[8..] != b"WAVE" {
        return None;
    }
    let (mut p, mut per_sec) = (12, 0);
    while let Some(c) = r.at(p, 8) {
        let n = le32(&c, 4)?;
        match &c[..4] {
            b"fmt " => per_sec = le32(&r.at(p + 8, 16)?, 8)?,
            b"data" => return Some(Media { ms: ratio_ms(n.min(r.len - p - 8), per_sec), ..Default::default() }),
            _ => {}
        }
        p += 8 + n + (n & 1);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_russian_tags() {
        assert_eq!(id3_text(b"\x00\xCD\xE8\xEA\xEE\xEB\xE0\xE9 \xC3\xEE\xE3\xEE\xEB\xFC"), "Николай Гоголь");
        assert_eq!(id3_text("\u{0}Caf\u{e9}".chars().map(|c| c as u8).collect::<Vec<_>>().as_slice()), "Café");
        assert_eq!(unmojibake("Ãîãîëü".into()), "Гоголь");
        assert_eq!(unmojibake("Émile Zola".into()), "Émile Zola");
        assert_eq!(id3_text(b"\x01\xFF\xFE\x13\x04\x4B\x04\x00\x00"), "Гы");
        assert_eq!(cp1251(b"\xA8\xB8\xAB\xBB\x97\xB9"), "Ёё«»—№");
    }

    #[test]
    fn marks_are_tidied() {
        let k = |t| Mark { start_ms: t, title: String::new() };
        let mut m = Media { ms: 100_000, marks: vec![k(50_000), k(10_000), k(10_000), k(100_000)], ..Default::default() };
        tidy_marks(&mut m);
        assert_eq!(m.marks.iter().map(|c| c.start_ms).collect::<Vec<_>>(), [0, 10_000, 50_000]);
        let mut one = Media { ms: 9000, marks: vec![k(0)], ..Default::default() };
        tidy_marks(&mut one);
        assert!(one.marks.is_empty());
    }

    #[test]
    fn mp3_headers() {
        let f = mp3_frame(&[0xFF, 0xFB, 0x90, 0x00]).unwrap(); // MPEG1 L3 128 kbps 44100
        assert_eq!((f.len, f.rate, f.samples, f.kbps), (417, 44100, 1152, 128));
        let f = mp3_frame(&[0xFF, 0xF3, 0x40, 0xC0]).unwrap(); // MPEG2 L3 32 kbps 22050 mono
        assert_eq!((f.len, f.rate, f.samples, f.side), (104, 22050, 576, 13));
        assert!(mp3_frame(&[0xFF, 0xFF, 0xFF, 0xFF]).is_none());
    }
}
