//! What is inside a file of game music: how many tracks, their names and lengths. The service plays a file with many
//! tracks as one long one, so a track is a stretch of its time (gme_dec.c): its own length, or 150 s, and a 6 s fade.
use std::io::Read;
use std::path::{Path, PathBuf};

pub const EXTS: [&str; 12] = ["nsf", "nsfe", "spc", "gbs", "vgm", "vgz", "hes", "kss", "ay", "sap", "gym", "rsn"];
const FADE: u64 = 6000;
const UNKNOWN: u64 = 150_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub file: usize, // in Cart::files
    pub name: String,
    pub start: u64,
    pub ms: u64,
}
#[derive(Clone, Debug, Default)]
pub struct Cart {
    pub name: String,
    pub files: Vec<PathBuf>,
    pub tracks: Vec<Track>,
}
#[derive(Default, Debug)]
pub struct Info {
    pub game: String,
    pub title: String,
    pub tracks: Vec<(String, u64)>, // name, ms with the fade
}

fn word(b: &[u8]) -> String {
    let b = &b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())];
    let s = String::from_utf8_lossy(b);
    let s = s.trim();
    if s == "<?>" || s.contains('\u{fffd}') { String::new() } else { s.into() }
}
fn le(b: &[u8], o: usize) -> usize {
    b.get(o..o + 4).map_or(0, |v| u32::from_le_bytes(v.try_into().unwrap()) as usize)
}
fn whole(ms: usize) -> u64 {
    (if ms == 0 { UNKNOWN } else { (ms as u64).max(3000) }) + FADE
}
fn many(n: usize) -> Vec<(String, u64)> {
    vec![(String::new(), UNKNOWN + FADE); n.clamp(1, 256)]
}

pub fn info(b: &[u8]) -> Info {
    let at = |o: usize, n: usize| b.get(o..o + n).map(word).unwrap_or_default();
    if b.starts_with(b"NESM\x1a") && b.len() > 0x80 {
        return Info { game: at(0x0e, 32), tracks: many(b[6] as usize), ..Info::default() };
    }
    if b.starts_with(b"GBS") && b.len() > 0x70 {
        return Info { game: at(0x10, 32), tracks: many(b[4] as usize), ..Info::default() };
    }
    if b.starts_with(b"NSFE") {
        return nsfe(b);
    }
    if b.starts_with(b"SNES-SPC700") && b.len() > 0x100 {
        // the text form of the tag; the binary one has other digits here, and then the length is unknown
        let num = |o: usize, n: usize| at(o, n).parse::<usize>().unwrap_or(0);
        let (sec, fade) = (num(0xa9, 3), num(0xac, 5));
        let ms = if sec == 0 { UNKNOWN + FADE } else { (sec * 1000 + fade) as u64 + FADE };
        return Info { game: at(0x4e, 32), title: at(0x2e, 32), tracks: vec![(String::new(), ms)] };
    }
    if b.starts_with(b"Vgm ") {
        let (mut game, mut title) = (String::new(), String::new());
        let g = le(b, 0x14);
        if g > 0 && b.get(0x14 + g..).is_some_and(|t| t.starts_with(b"Gd3 ")) {
            let t: Vec<u16> = b[0x14 + g + 12..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take(4000).collect();
            let v: Vec<String> = t.split(|c| *c == 0).map(String::from_utf16_lossy).collect();
            title = v.first().cloned().unwrap_or_default();
            game = v.get(2).cloned().unwrap_or_default();
        }
        // a loop is played twice
        let (all, lp) = (le(b, 0x18), le(b, 0x20));
        return Info { game, title, tracks: vec![(String::new(), whole((all + lp) * 10 / 441))] };
    }
    Info { tracks: many(1), ..Info::default() }
}
fn nsfe(b: &[u8]) -> Info {
    let (mut n, mut times, mut names, mut game, mut o, mut list) = (1, vec![], vec![], String::new(), 4, false);
    while o + 8 <= b.len() {
        let len = le(b, o);
        let Some(d) = b.get(o + 8..(o + 8).saturating_add(len)) else { break };
        match &b[o + 4..o + 8] {
            b"INFO" if d.len() > 8 => n = d[8] as usize,
            b"time" => times = d.chunks_exact(4).map(|c| i32::from_le_bytes(c.try_into().unwrap()).max(0) as usize).collect(),
            b"tlbl" => names = d.split(|c| *c == 0).map(word).collect(),
            b"auth" => game = word(d),
            b"plst" => list = true,
            b"NEND" => break,
            _ => {}
        }
        o += 8 + len;
    }
    // with an order of its own the numbers do not match: one long track then
    let tracks = if list { many(1) } else { (0..n.clamp(1, 256)).map(|i| (names.get(i).cloned().unwrap_or_default(), whole(times.get(i).copied().unwrap_or(0)))).collect() };
    Info { game, title: String::new(), tracks }
}

fn read(p: &Path) -> Info {
    let mut b = Vec::new();
    let Ok(f) = std::fs::File::open(p) else { return Info { tracks: many(1), ..Info::default() } };
    let _ = f.take(8 << 20).read_to_end(&mut b);
    if b.starts_with(&[0x1f, 0x8b]) {
        let mut o = Vec::new();
        let _ = flate2::read::GzDecoder::new(&b[..]).take(16 << 20).read_to_end(&mut o);
        b = o;
    }
    info(&b)
}
/// A folder of short files is one cartridge; a file with many tracks is one by itself.
pub fn carts(roots: &[PathBuf]) -> Vec<Cart> {
    let mut v = Vec::new();
    roots.iter().for_each(|r| walk(r, 5, &mut v, r));
    v.sort_by(|a, b| kit::natural(&a.name, &b.name));
    v
}
fn walk(d: &Path, deep: u8, out: &mut Vec<Cart>, root: &Path) {
    let mut files = Vec::new();
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if deep > 0 {
                walk(&p, deep - 1, out, root);
            }
        } else if EXTS[..11].contains(&tune::media::ext(&p).as_str()) {
            files.push(p);
        }
    }
    files.sort_by(|a, b| kit::natural(&a.to_string_lossy(), &b.to_string_lossy()));
    let mut set = Cart::default();
    for f in files {
        let i = read(&f);
        let own = tune::title(&f);
        if i.tracks.len() > 1 {
            let mut t = 0;
            let tracks = i.tracks.iter().enumerate().map(|(k, (n, ms))| {
                let s = t;
                t += ms;
                Track { file: 0, name: if n.is_empty() { format!("Трек{}{}", kit::NB, k + 1) } else { n.clone() }, start: s, ms: *ms }
            });
            let tracks = tracks.collect();
            out.push(Cart { name: if i.game.is_empty() { own } else { i.game }, files: vec![f], tracks });
        } else {
            if set.name.is_empty() {
                set.name = i.game.clone();
            } else if !i.game.is_empty() && i.game != set.name {
                set.name = "?".into(); // different games: named after the folder
            }
            set.tracks.push(Track { file: set.files.len(), name: if i.title.is_empty() { own } else { i.title }, start: 0, ms: i.tracks[0].1 });
            set.files.push(f);
        }
    }
    if !set.files.is_empty() {
        if set.name.is_empty() || set.name == "?" {
            set.name = if d == root { "Без папки".into() } else { d.file_name().unwrap_or_default().to_string_lossy().into() };
        }
        out.push(set);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headers() {
        let mut b = vec![0u8; 0x90];
        b[..5].copy_from_slice(b"NESM\x1a");
        b[6] = 12;
        b[0x0e..0x12].copy_from_slice(b"Game");
        let i = info(&b);
        assert_eq!((i.game.as_str(), i.tracks.len(), i.tracks[0].1), ("Game", 12, 156_000));
        let mut e = b"NSFE".to_vec();
        let mut chunk = |n: &[u8], d: &[u8]| {
            e.extend((d.len() as u32).to_le_bytes());
            e.extend(n);
            e.extend(d);
        };
        chunk(b"INFO", &[0, 0, 0, 0, 0, 0, 0, 0, 2, 0]);
        chunk(b"time", &[0x10, 0x27, 0, 0, 0xff, 0xff, 0xff, 0xff]);
        chunk(b"tlbl", b"One\0Two\0");
        chunk(b"NEND", b"");
        let i = info(&e);
        assert_eq!(i.tracks, vec![("One".into(), 16_000), ("Two".into(), 156_000)]);
        // broken files are one track, not a crash
        for n in 0..e.len() {
            info(&e[..n]);
        }
        assert_eq!(info(b"").tracks.len(), 1);
    }
}
