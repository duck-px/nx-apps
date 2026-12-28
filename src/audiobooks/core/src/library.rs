//! Which files make a book, in what order, under what names, and where the reader stopped.

use crate::media::{self, Mark, Media};
use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_FILES: usize = 2000;
const MAX_DEPTH: usize = 8;
const MAX_PATH: usize = 511; // the music service's limit

#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub path: PathBuf, // its folder, or the file when the book is one file
    pub files: Vec<PathBuf>,
    pub parent: String, // the folder it was found in, when that is not a library folder ("Author/Book")
}

// ------------------------------------------------------------------ names
fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
fn stem_of(p: &Path) -> String {
    p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// "2 глава" before "10 глава", letter case aside, "ё" next to "е".
pub fn natural(a: &str, b: &str) -> Ordering {
    let key = |s: &str| s.to_lowercase().replace('ё', "е");
    let (ka, kb) = (key(a), key(b));
    let (mut x, mut y) = (&ka[..], &kb[..]);
    loop {
        let (Some(c), Some(d)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        if c.is_ascii_digit() && d.is_ascii_digit() {
            let cut = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            let (nx, ny) = (cut(x), cut(y));
            let (p, q) = (x[..nx].trim_start_matches('0'), y[..ny].trim_start_matches('0'));
            let o = p.len().cmp(&q.len()).then_with(|| p.cmp(q));
            if o != Ordering::Equal {
                return o;
            }
            (x, y) = (&x[nx..], &y[ny..]);
        } else if c != d {
            return c.cmp(&d);
        } else {
            (x, y) = (&x[c.len_utf8()..], &y[d.len_utf8()..]);
        }
    }
}

/// CD1, "Диск 2", "Часть 3", "Том 1", "04": a part of a book rather than a book.
fn is_part(name: &str) -> bool {
    let n = name.to_lowercase();
    let t = n.trim_matches(|c: char| !c.is_alphanumeric());
    if !t.is_empty() && t.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    ["cd", "disc", "disk", "part", "vol", "volume", "side", "диск", "часть", "том", "кассета", "сторона", "глава"].iter().any(|w| {
        t.strip_prefix(w).is_some_and(|r| {
            let r = r.trim_start_matches([' ', '.', '_', '-', '№', '#']);
            let d = r.chars().take_while(|c| c.is_ascii_digit()).count();
            (d > 0 && !r[d..].starts_with(char::is_alphabetic)) || ["i", "ii", "iii", "iv", "v", "vi", "a", "b", "а", "б"].contains(&r)
        })
    })
}

/// "03 - Глава третья" -> "Глава третья"; a name that is only a number becomes empty.
fn strip_number(s: &str) -> &str {
    let t = s.trim_start_matches(|c: char| c.is_ascii_digit());
    if t.len() == s.len() {
        return s.trim();
    }
    let u = t.trim_start_matches([' ', '.', '-', '_', ')', '–', '—']);
    // "100 лет одиночества" keeps its number: only a separator or a track-like number is cut
    let zero = s.starts_with('0');
    if u.len() < t.len() && (zero || !t.starts_with(' ') || t[1..].starts_with(['-', '–', '—'])) || t.is_empty() {
        u.trim()
    } else {
        s.trim()
    }
}

fn tidy(s: &str) -> String {
    let s = if s.contains(' ') { s.to_string() } else { s.replace('_', " ") };
    // "[2014, аудиокнига, MP3]" at the end says nothing to a reader
    let mut t = s.trim();
    while let Some(i) = t.ends_with(']').then(|| t.rfind('[')).flatten().filter(|i| *i > 0) {
        t = t[..i].trim_end();
    }
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Title and author from the folder name, the tags and the folder above, in that order of trust.
pub fn titles(b: &Book, m: &Media) -> (String, String) {
    let single = b.files.first() == Some(&b.path);
    let raw = tidy(&if single { stem_of(&b.path) } else { name_of(&b.path) });
    for sep in [" - ", " – ", " — "] {
        if let Some((l, r)) = raw.split_once(sep) {
            let (l, r) = (l.trim(), r.trim());
            if l.is_empty() || r.is_empty() || l.chars().all(|c| c.is_ascii_digit()) {
                continue;
            }
            let same = |x: &str| !m.artist.is_empty() && x.to_lowercase() == m.artist.to_lowercase();
            return if same(r) { (l.into(), r.into()) } else { (r.into(), l.into()) };
        }
    }
    let author = if !b.parent.is_empty() { tidy(&b.parent) } else { m.artist.clone() };
    let tag = if !single || m.title.is_empty() { &m.album } else { &m.title };
    // "dead_souls", "book (3)": the tags know better, the more so when they are in Russian
    let dull = !raw.chars().any(char::is_alphabetic) || raw.is_ascii() && (!raw.contains(' ') || !tag.is_ascii());
    let title = if (dull || single) && !tag.is_empty() { tag.clone() } else { raw };
    (title, author)
}

/// Chapter names for a book of several files; empty means "just its number".
pub fn chapter_names(files: &[PathBuf], tags: &[String]) -> Vec<String> {
    let stems: Vec<String> = files.iter().map(|f| tidy(&stem_of(f))).collect();
    let useful = |v: &[String]| {
        let bare: Vec<String> = v.iter().map(|s| s.chars().filter(|c| !c.is_ascii_digit()).collect::<String>().trim().to_lowercase()).collect();
        !bare.iter().any(|s| s.is_empty()) && (bare.len() < 2 || bare.iter().any(|s| *s != bare[0]))
    };
    for v in [&stems[..], tags] {
        if v.len() == files.len() && useful(v) {
            return v.iter().map(|s| strip_number(s).to_string()).collect();
        }
    }
    vec![String::new(); files.len()]
}

// ------------------------------------------------------------------ finding books
struct Dir {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}

fn list(p: &Path) -> Dir {
    let mut d = Dir { files: Vec::new(), dirs: Vec::new() };
    let Ok(rd) = fs::read_dir(p) else { return d };
    for e in rd.flatten() {
        let (path, name) = (e.path(), e.file_name());
        let Some(name) = name.to_str() else { continue };
        if name.starts_with('.') || name.contains(['\n', '\r', '\t']) {
            continue;
        }
        match e.file_type() {
            Ok(t) if t.is_dir() => d.dirs.push(path),
            Ok(t) if t.is_file() && media::EXTS.contains(&media::ext(&path).as_str()) && path.as_os_str().len() <= MAX_PATH => d.files.push(path),
            _ => {} // links are skipped: they can loop
        }
    }
    let by = |a: &PathBuf, b: &PathBuf| natural(&name_of(a), &name_of(b));
    d.files.sort_by(by);
    d.dirs.sort_by(by);
    d
}

fn all_files(p: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH || out.len() >= MAX_FILES {
        return;
    }
    let d = list(p);
    out.extend(d.files);
    for s in d.dirs {
        all_files(&s, depth + 1, out);
    }
    out.truncate(MAX_FILES);
}

fn walk(p: &Path, parent: &str, depth: usize, out: &mut Vec<Book>) {
    if depth > MAX_DEPTH {
        return;
    }
    let d = list(p);
    if !d.files.is_empty() || !d.dirs.is_empty() && d.dirs.iter().all(|s| is_part(&name_of(s))) {
        let mut files = Vec::new();
        all_files(p, depth, &mut files);
        if !files.is_empty() {
            out.push(Book { path: p.into(), files, parent: parent.into() });
        }
        return;
    }
    for s in d.dirs {
        walk(&s, &name_of(p), depth + 1, out);
    }
}

pub fn find(roots: &[PathBuf]) -> Vec<Book> {
    let mut out = Vec::new();
    for r in roots {
        let d = list(r);
        for f in d.files {
            out.push(Book { path: f.clone(), files: vec![f], parent: String::new() });
        }
        for s in d.dirs {
            walk(&s, "", 1, &mut out);
        }
    }
    out
}

/// The library folders that exist, spelled as they are on the card (FAT ignores letter case, so asking
/// for Audiobooks and audiobooks by name would find one folder twice).
pub fn roots(card: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for (dir, names) in [("", &["Audiobooks"][..]), ("Music", &["Аудиокниги", "Audiobooks", "audiobooks", "Книги"][..])] {
        let base = if dir.is_empty() { card.to_path_buf() } else { card.join(dir) };
        let Ok(rd) = fs::read_dir(&base) else { continue };
        let mut v: Vec<String> = rd.flatten().filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().into_string().ok()).collect();
        v.retain(|n| names.iter().any(|w| w.to_lowercase() == n.to_lowercase()));
        v.sort();
        out.extend(v.iter().map(|n| base.join(n)));
    }
    out
}

// ------------------------------------------------------------------ chapters
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub file: usize,
    pub start_ms: u64,
    pub ms: u64,
    pub title: String,
}

pub fn chapters(files: &[PathBuf], media: &[Media]) -> Vec<Chapter> {
    let tags: Vec<String> = media.iter().map(|m| m.title.clone()).collect();
    let names = if files.len() > 1 { chapter_names(files, &tags) } else { vec![String::new()] };
    let mut out = Vec::new();
    for (i, m) in media.iter().enumerate() {
        // files are the chapters, unless one file holds them inside (.m4b)
        let whole = [Mark { start_ms: 0, title: names[i].clone() }];
        let marks = if m.marks.is_empty() || files.len() > 1 && media.iter().any(|m| m.marks.is_empty()) { &whole[..] } else { &m.marks[..] };
        for (k, c) in marks.iter().enumerate() {
            let end = marks.get(k + 1).map_or(m.ms, |n| n.start_ms).max(c.start_ms);
            out.push(Chapter { file: i, start_ms: c.start_ms, ms: end - c.start_ms, title: strip_number(&c.title).to_string() });
        }
    }
    out
}

// ------------------------------------------------------------------ where the reader stopped
/// What the app remembers about a book. The place itself is the music service's business
/// (book-positions.txt, one line per file, newest first), but a finished file leaves no line there, so
/// "finished" and "just started the next chapter" would look like "never opened".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub cur: usize,
    pub done: bool,
    pub seen: Option<usize>, // the book's newest line at that moment
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    New,
    At(usize, u64), // file, ms
    Done,
}

/// `lines`: this book's files in book-positions.txt, newest first.
pub fn place(files: usize, lines: &[(usize, u64)], note: Option<&Note>) -> Place {
    let top = lines.first().copied();
    let saved = |f: usize| lines.iter().find(|l| l.0 == f).map_or(0, |l| l.1);
    let has = |f: usize| lines.iter().any(|l| l.0 == f);
    let Some(n) = note.filter(|n| n.cur < files) else {
        return top.map_or(Place::New, |(f, ms)| Place::At(f, ms));
    };
    if let Some((f, ms)) = top {
        // played on with the app closed (or from "Music"). An older line that only surfaced because the
        // newest file was finished does not count
        if Some(f) != n.seen && (f >= n.cur || n.seen.is_none_or(has)) {
            return Place::At(f, ms);
        }
    }
    if n.done {
        return Place::Done;
    }
    if n.seen == Some(n.cur) && !has(n.cur) {
        // its line is gone: it was heard to the end
        return if n.cur + 1 < files { Place::At(n.cur + 1, 0) } else { Place::Done };
    }
    Place::At(n.cur, saved(n.cur))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pb(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn order() {
        let mut v = ["Глава 10", "глава 2", "Глава 1", "Ёлка", "Енот", "Жук", "01", "1a", "002"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["01", "1a", "002", "Глава 1", "глава 2", "Глава 10", "Ёлка", "Енот", "Жук"]);
        assert_eq!(natural("a", "a"), Ordering::Equal);
        assert_eq!(natural("7", "07"), Ordering::Greater); // equal in value: any fixed order
    }

    #[test]
    fn parts() {
        for y in ["CD1", "cd 02", "Диск 3", "Часть 1", "Часть II", "Том 2", "01", "Part_4", "Диск №2", "Часть 1. Детство"] {
            assert!(is_part(y), "{y}");
        }
        for n in ["Гоголь", "Мёртвые души", "Частная жизнь", "Томас Манн", "1984 год", "Party", "Том Сойер", "Диск"] {
            assert!(!is_part(n), "{n}");
        }
    }

    #[test]
    fn book_titles() {
        let folder = |p: &str, parent: &str| Book { path: p.into(), files: vec![Path::new(p).join("1.mp3")], parent: parent.into() };
        let m = |t: &str, ar: &str, al: &str| Media { title: t.into(), artist: ar.into(), album: al.into(), ..Default::default() };
        let t = |b: &Book, m: &Media| {
            let (a, b) = titles(b, m);
            format!("{a}|{b}")
        };
        assert_eq!(t(&folder("/A/Николай Гоголь - Мёртвые души", ""), &m("", "", "")), "Мёртвые души|Николай Гоголь");
        assert_eq!(t(&folder("/A/Мёртвые души - Николай Гоголь", ""), &m("", "николай гоголь", "")), "Мёртвые души|Николай Гоголь");
        assert_eq!(t(&folder("/A/Гоголь/Вий [2014, MP3]", "Гоголь"), &m("x", "Чтец", "y")), "Вий|Гоголь");
        assert_eq!(t(&folder("/A/Остров_сокровищ", ""), &m("", "Стивенсон", "")), "Остров сокровищ|Стивенсон");
        assert_eq!(t(&folder("/A/dead_souls", ""), &m("", "Гоголь", "Мёртвые души")), "Мёртвые души|Гоголь");
        let one = Book { path: "/A/book.m4b".into(), files: pb(&["/A/book.m4b"]), parent: String::new() };
        assert_eq!(t(&one, &m("Вишнёвый сад", "Чехов", "")), "Вишнёвый сад|Чехов");
        assert_eq!(t(&one, &m("", "", "")), "book|");
    }

    #[test]
    fn chapter_titles() {
        let n = |f: &[&str], t: &[&str]| chapter_names(&pb(f), &t.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(n(&["01 - Приезд.mp3", "02 - Бал.mp3"], &["", ""]), ["Приезд", "Бал"]);
        assert_eq!(n(&["01.mp3", "02.mp3"], &["", ""]), ["", ""]);
        assert_eq!(n(&["gogol_01.mp3", "gogol_02.mp3"], &["01. Приезд", "02. Бал"]), ["Приезд", "Бал"]);
        assert_eq!(n(&["Глава 1.mp3", "Глава 2.mp3"], &["Гоголь", "Гоголь"]), ["", ""]);
        assert_eq!(strip_number("100 лет одиночества"), "100 лет одиночества");
        assert_eq!(strip_number("001 Пролог"), "Пролог");
        assert_eq!(strip_number("7. Чичиков"), "Чичиков");
        assert_eq!(strip_number("12 — Конец"), "Конец");
    }

    #[test]
    fn chapters_inside_and_outside() {
        let k = |s, t: &str| Mark { start_ms: s, title: t.into() };
        let one = Media { ms: 10_000, marks: vec![k(0, "Раз"), k(4000, "")], ..Default::default() };
        let c = chapters(&pb(&["/b.m4b"]), &[one.clone()]);
        assert_eq!(c.iter().map(|c| (c.file, c.start_ms, c.ms, &c.title[..])).collect::<Vec<_>>(), [(0, 0, 4000, "Раз"), (0, 4000, 6000, "")]);
        // two such files: all their chapters; mixed with plain files: files only
        assert_eq!(chapters(&pb(&["/1.m4b", "/2.m4b"]), &[one.clone(), one.clone()]).len(), 4);
        assert_eq!(chapters(&pb(&["/1.m4b", "/2.m4b"]), &[one, Media { ms: 5, ..Default::default() }]).len(), 2);
    }

    #[test]
    fn places() {
        let n = |cur, done, seen| Note { cur, done, seen };
        // never opened here
        assert_eq!(place(5, &[], None), Place::New);
        assert_eq!(place(5, &[(2, 70), (0, 9)], None), Place::At(2, 70)); // started in "Music"
        // chapter 3 just began: the service has not written it yet, chapter 2 left half-heard
        assert_eq!(place(5, &[(1, 50)], Some(&n(2, false, Some(1)))), Place::At(2, 0));
        assert_eq!(place(5, &[(2, 60), (1, 50)], Some(&n(2, false, Some(1)))), Place::At(2, 60));
        // played on with the app closed
        assert_eq!(place(5, &[(4, 80)], Some(&n(2, false, Some(2)))), Place::At(4, 80));
        assert_eq!(place(5, &[], Some(&n(2, false, Some(2)))), Place::At(3, 0));
        assert_eq!(place(5, &[], Some(&n(4, false, Some(4)))), Place::Done);
        // the last chapter ended, an old bookmark of an earlier one came up
        assert_eq!(place(5, &[(1, 50)], Some(&n(4, false, Some(4)))), Place::Done);
        // went back in "Music"
        assert_eq!(place(5, &[(1, 50), (4, 9)], Some(&n(4, false, Some(4)))), Place::At(1, 50));
        // finished, then opened again
        assert_eq!(place(5, &[], Some(&n(4, true, None))), Place::Done);
        assert_eq!(place(5, &[(1, 50)], Some(&n(4, true, Some(1)))), Place::Done);
        assert_eq!(place(5, &[(0, 50), (1, 50)], Some(&n(4, true, Some(1)))), Place::At(0, 50));
        // files were deleted since
        assert_eq!(place(2, &[], Some(&n(4, false, None))), Place::New);
    }
}
