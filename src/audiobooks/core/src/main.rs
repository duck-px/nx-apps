//! NX Redux RU: `abook` — the core of "Аудиокниги" (Audiobooks).
//!
//! ```text
//! abook scan <card> <state>                                   every book with its chapters and place
//! abook mark <card> <state> <book> <file> playing|done|new    what the screen knows and the music service does not
//! ```
//! Output of `scan`: tab-separated lines, read by the screen (abook_ui.c):
//!
//! ```text
//! progress  <done> <total>                                    files whose length is being read
//! book      <path> <title> <author> <queue.m3u> <new|at|done> <file> <ms> <recency>
//! file      <path> <ms>
//! ch        <file> <start ms> <ms> <title>                    an empty title means "Chapter N"
//! ok        <books>
//! ```
//! The state folder keeps lengths (cache.tsv, by size and date), notes.tsv and one queue per book.
//! Positions are only read: the music service writes them.

mod library;
mod media;

use library::{Note, Place};
use media::{Mark, Media};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

const POSITIONS: &str = ".userdata/shared/music-player/book-positions.txt";

fn flat(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

/// Written aside and renamed: a power cut leaves the old file, not half of a new one.
fn save(p: &Path, text: &str) -> io::Result<()> {
    let tmp = p.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    fs::rename(tmp, p)
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xCBF2_9CE4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}

// ------------------------------------------------------------------ lengths, read once per file
const CACHE_HEAD: &str = "#abook 1";
type Cache = HashMap<String, (String, Media)>; // path -> (size:date, what is inside)

fn stamp(p: &Path) -> String {
    fs::metadata(p).map_or(String::new(), |m| {
        let t = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        format!("{}:{}", m.len(), t)
    })
}

fn load_cache(p: &Path) -> Cache {
    let text = fs::read_to_string(p).unwrap_or_default();
    let mut lines = text.lines();
    if lines.next() != Some(CACHE_HEAD) {
        return Cache::new();
    }
    let parse = |l: &str| {
        let mut f = l.split('\t');
        let mut next = || f.next();
        let (path, st, ms) = (next()?, next()?, next()?.parse().ok()?);
        let mut m = Media { ms, title: next()?.into(), artist: next()?.into(), album: next()?.into(), marks: Vec::new() };
        while let (Some(s), Some(t)) = (next(), next()) {
            m.marks.push(Mark { start_ms: s.parse().ok()?, title: t.into() });
        }
        Some((path.to_string(), (st.to_string(), m)))
    };
    lines.filter_map(parse).collect()
}

fn store_cache(p: &Path, c: &Cache) {
    let mut keys: Vec<&String> = c.keys().collect();
    keys.sort();
    let mut s = String::from(CACHE_HEAD) + "\n";
    for k in keys {
        let (st, m) = &c[k];
        s += &format!("{k}\t{st}\t{}\t{}\t{}\t{}", m.ms, flat(&m.title), flat(&m.artist), flat(&m.album));
        for c in &m.marks {
            s += &format!("\t{}\t{}", c.start_ms, flat(&c.title));
        }
        s.push('\n');
    }
    let _ = save(p, &s);
}

// ------------------------------------------------------------------ places
fn load_positions(card: &Path) -> Vec<(String, u64)> {
    let b = fs::read(card.join(POSITIONS)).unwrap_or_default();
    String::from_utf8_lossy(&b).lines().filter_map(|l| l.split_once('\t')).filter_map(|(ms, p)| Some((p.to_string(), ms.parse().ok()?))).collect()
}

/// The book's lines, newest first, and how recent its newest is (0 is the last thing played).
fn lines_of(files: &[PathBuf], pos: &[(String, u64)]) -> (Vec<(usize, u64)>, Option<usize>) {
    let idx: HashMap<&str, usize> = files.iter().enumerate().filter_map(|(i, f)| Some((f.to_str()?, i))).collect();
    let mut rank = None;
    let v = pos.iter().enumerate().filter_map(|(r, (p, ms))| {
        let i = *idx.get(p.as_str())?;
        rank.get_or_insert(r);
        Some((i, *ms))
    });
    let v = v.collect();
    (v, rank)
}

/// notes.tsv: book, current file, done, newest line then; the last one written comes first.
struct Noted {
    book: String,
    file: String,
    done: bool,
    seen: String,
}
fn load_notes(state: &Path) -> Vec<Noted> {
    let t = fs::read_to_string(state.join("notes.tsv")).unwrap_or_default();
    let parse = |l: &str| {
        let f: Vec<&str> = l.split('\t').collect();
        Some(Noted { book: f.first()?.to_string(), file: f.get(1)?.to_string(), done: *f.get(2)? == "1", seen: f.get(3)?.to_string() })
    };
    t.lines().filter_map(parse).collect()
}
fn store_notes(state: &Path, v: &[Noted]) -> io::Result<()> {
    let s: String = v.iter().take(1000).map(|n| format!("{}\t{}\t{}\t{}\n", n.book, n.file, n.done as u8, n.seen)).collect();
    save(&state.join("notes.tsv"), &s)
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

// ------------------------------------------------------------------ commands
fn scan(card: &Path, state: &Path, out: &mut impl Write) -> io::Result<()> {
    fs::create_dir_all(state.join("queue"))?;
    let books = library::find(&library::roots(card));
    let cache_path = state.join("cache.tsv");
    let mut old = load_cache(&cache_path);
    let mut cache = Cache::new();
    let mut todo: Vec<(&PathBuf, String)> = Vec::new();
    for f in books.iter().flat_map(|b| &b.files) {
        let st = stamp(f);
        match old.remove(&text(f)) {
            Some(c) if c.0 == st => {
                cache.insert(text(f), c);
            }
            _ => todo.push((f, st)),
        }
    }
    let changed = !todo.is_empty() || !old.is_empty();
    let mut saved = Instant::now();
    for (i, (f, st)) in todo.iter().enumerate() {
        writeln!(out, "progress\t{}\t{}", i, todo.len())?;
        out.flush()?;
        cache.insert(text(f), (st.clone(), media::read(f)));
        // leaving in the middle of a big library must not start it all over
        if saved.elapsed().as_secs() >= 10 {
            store_cache(&cache_path, &cache);
            saved = Instant::now();
        }
    }
    if changed {
        store_cache(&cache_path, &cache);
    }

    let (pos, notes) = (load_positions(card), load_notes(state));
    for b in &books {
        let media: Vec<Media> = b.files.iter().map(|f| cache.get(&text(f)).map(|c| c.1.clone()).unwrap_or_default()).collect();
        let (title, author) = library::titles(b, &media[0]);
        let path = text(&b.path);
        let index = |f: &str| b.files.iter().position(|x| x.to_str() == Some(f));
        let nr = notes.iter().position(|n| n.book == path);
        let note = nr.and_then(|i| Some(Note { cur: index(&notes[i].file)?, done: notes[i].done, seen: index(&notes[i].seen) }));
        let (lines, rank) = lines_of(&b.files, &pos);
        let (kind, file, ms) = match library::place(b.files.len(), &lines, note.as_ref()) {
            Place::New => ("new", 0, 0),
            Place::At(f, ms) => ("at", f, ms.min(media[f].ms)),
            Place::Done => ("done", 0, 0),
        };
        // the newest book is on top of both lists; 9999 was never opened
        let recency = rank.unwrap_or(9999).min(nr.unwrap_or(9999));
        let queue = state.join("queue").join(format!("{:016x}.m3u", fnv(&path)));
        writeln!(out, "book\t{path}\t{}\t{}\t{}\t{kind}\t{file}\t{ms}\t{recency}", flat(&title), flat(&author), text(&queue))?;
        for (f, m) in b.files.iter().zip(&media) {
            writeln!(out, "file\t{}\t{}", text(f), m.ms)?;
        }
        for c in library::chapters(&b.files, &media) {
            writeln!(out, "ch\t{}\t{}\t{}\t{}", c.file, c.start_ms, c.ms, flat(&c.title))?;
        }
    }
    writeln!(out, "ok\t{}", books.len())?;
    out.flush()
}

fn mark(card: &Path, state: &Path, book: &str, file: &str, what: &str) -> io::Result<()> {
    fs::create_dir_all(state)?;
    let mut notes = load_notes(state);
    notes.retain(|n| n.book != book);
    if what != "new" {
        let inside = |p: &str| p == book || p.strip_prefix(book).is_some_and(|r| r.starts_with('/'));
        let seen = load_positions(card).into_iter().map(|l| l.0).find(|p| inside(p)).unwrap_or_default();
        notes.insert(0, Noted { book: book.into(), file: file.into(), done: what == "done", seen });
    }
    store_notes(state, &notes)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let r = match a[..] {
        ["scan", card, state] => scan(Path::new(card), Path::new(state), &mut io::BufWriter::new(io::stdout().lock())),
        ["mark", card, state, book, file, what @ ("playing" | "done" | "new")] => mark(Path::new(card), Path::new(state), book, file, what),
        _ => {
            eprintln!("usage: abook scan <card> <state> | abook mark <card> <state> <book> <file> playing|done|new");
            std::process::exit(2);
        }
    };
    if let Err(e) = r {
        println!("err\t{}", flat(&e.to_string()));
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(p: &Path, ms: u32) {
        let data = ms * 8; // 8 kHz, 8 bit, mono
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + data).to_le_bytes());
        b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        b.extend(8000u32.to_le_bytes());
        b.extend(8000u32.to_le_bytes());
        b.extend(b"\x01\0\x08\0data");
        b.extend(data.to_le_bytes());
        b.resize(b.len() + data as usize, 128);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, b).unwrap();
    }
    fn run(card: &Path, state: &Path) -> String {
        let mut o = Vec::new();
        scan(card, state, &mut o).unwrap();
        String::from_utf8(o).unwrap()
    }
    fn book_line(out: &str, title: &str) -> Vec<String> {
        let l = out.lines().find(|l| l.starts_with("book") && l.contains(title)).unwrap_or_else(|| panic!("no {title} in\n{out}"));
        l.split('\t').map(String::from).collect()
    }

    #[test]
    fn a_whole_card() {
        let card = std::env::temp_dir().join(format!("abook-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&card);
        let state = card.join(".userdata/shared/audiobooks");
        assert!(run(&card, &state).ends_with("ok\t0\n"));

        let gogol = card.join("Audiobooks/Гоголь - Мёртвые души");
        for i in 1..=11 {
            wav(&gogol.join(format!("{i}.wav")), 1000 * i);
        }
        wav(&card.join("Audiobooks/Чехов/Дядя Ваня/CD1/1.wav"), 1000);
        wav(&card.join("Audiobooks/Чехов/Дядя Ваня/CD2/1.wav"), 2000);
        wav(&card.join("Audiobooks/Чехов/Чайка/1.wav"), 3000);
        wav(&card.join("Audiobooks/Одна.wav"), 4000);
        wav(&card.join("Audiobooks/.hidden/1.wav"), 4000);
        wav(&card.join("Music/Книги/Вий/1.wav"), 5000);
        wav(&card.join("Music/Рок/1.wav"), 5000);
        fs::write(card.join("Audiobooks/Чехов/cover.jpg"), b"x").unwrap();

        let out = run(&card, &state);
        assert!(out.ends_with("ok\t5\n"), "{out}");
        assert!(out.contains("progress\t0\t16"));
        let b = book_line(&out, "Мёртвые души");
        assert_eq!((&b[3][..], &b[5][..], &b[8][..]), ("Гоголь", "new", "9999"));
        assert!(out.contains("10.wav\t10000\nfile")); // natural order: 9, 10, 11
        assert_eq!(book_line(&out, "Дядя Ваня")[3], "Чехов");
        assert!(!out.contains("Рок"));
        // a second look reads no file again; a changed file is read again
        assert!(!run(&card, &state).contains("progress"));
        wav(&gogol.join("3.wav"), 9000);
        let out = run(&card, &state);
        assert!(out.contains("progress\t0\t1\n") && out.contains("3.wav\t9000"));

        // the service wrote a place; then the chapter was finished with the app closed
        let f = |i: u32| text(&gogol.join(format!("{i}.wav")));
        let pos = card.join(POSITIONS);
        fs::create_dir_all(pos.parent().unwrap()).unwrap();
        fs::write(&pos, format!("4000\t{}\n", f(7))).unwrap();
        mark(&card, &state, &text(&gogol), &f(7), "playing").unwrap();
        let b = book_line(&run(&card, &state), "Мёртвые души");
        assert_eq!((&b[5][..], &b[6][..], &b[7][..], &b[8][..]), ("at", "6", "4000", "0"));
        fs::write(&pos, "").unwrap();
        assert_eq!(book_line(&run(&card, &state), "Мёртвые души")[6], "7");
        mark(&card, &state, &text(&gogol), &f(11), "done").unwrap();
        assert_eq!(book_line(&run(&card, &state), "Мёртвые души")[5], "done");
        mark(&card, &state, &text(&gogol), &f(1), "new").unwrap();
        assert_eq!(book_line(&run(&card, &state), "Мёртвые души")[5], "new");
        fs::remove_dir_all(&card).unwrap();
    }

    #[test]
    fn damaged_files_do_not_stop_it() {
        // every reader over the same noise, cut and flipped in many ways
        let dir = std::env::temp_dir().join(format!("abook-noise-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let seeds: [&[u8]; 6] = [
            b"ID3\x04\0\x40\0\0\x0F\x7F\xFF\xFF\xFF\xFFCHAP\0\0\0\xFFx\0\0\0\0\0",
            b"\xFF\xFB\x90\x00XingInfo\0\0\0\x01\xFF\xFF\xFF\xFF",
            b"\0\0\0\x01moov\0\0\0\0\0\0\x10\0\0\0\0\x20mvhd\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\xFF\xFF\xFF\xFFudta",
            b"fLaC\x84\0\0\x20\xFF\xFF\xFF\xFFvendor\xFF\xFF\xFF\xFF",
            b"OggS\0\x02\0\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\0\0\0\0\x01\x13OpusHead\x01\x02\x38\x01\0\0\0\0",
            b"RIFF\xFF\xFF\xFF\xFFWAVEfmt \xFF\xFF\xFF\xFFdata",
        ];
        let mut rnd = 1u32;
        for round in 0..400 {
            let mut b = Vec::new();
            for _ in 0..1 + round % 5 {
                rnd = rnd.wrapping_mul(1664525).wrapping_add(1013904223);
                b.extend(seeds[(rnd >> 16) as usize % 6]);
                b.extend(rnd.to_le_bytes());
            }
            for _ in 0..round % 7 {
                rnd = rnd.wrapping_mul(1664525).wrapping_add(1013904223);
                let i = (rnd >> 8) as usize % b.len();
                b[i] = rnd as u8;
            }
            for e in media::EXTS {
                let p = dir.join(format!("x.{e}"));
                fs::write(&p, &b).unwrap();
                let _ = media::read(&p);
            }
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
