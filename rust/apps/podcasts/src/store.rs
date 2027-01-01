//! Subscriptions and episodes, in the files of the old "Музыка" (podcast.c), so that nothing is lost either way.
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const MOST: usize = 500; // episodes of a show

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Show {
    pub url: String,
    pub id: String,
    pub itunes: String,
    pub title: String,
    pub author: String,
    pub art: String,
    pub updated: i64,
    pub count: usize,
    pub new: usize,
    pub rest: Value, // fields of the old program that are not shown here
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ep {
    pub guid: String,
    pub title: String,
    pub url: String,
    pub about: String,
    pub sec: u64,
    pub date: i64,
    pub file: PathBuf, // empty: not on the card
    pub new: bool,
    pub bytes: u64,
}

pub fn dir() -> PathBuf {
    tune::state().join("podcast")
}
pub fn json(p: &Path) -> Value {
    std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null)
}
pub fn put(p: &Path, v: &Value) -> bool {
    tune::save(p, &serde_json::to_string_pretty(v).unwrap_or_default())
}
fn s(v: &Value, k: &str) -> String {
    v[k].as_str().unwrap_or("").to_string()
}
fn n(v: &Value, k: &str) -> i64 {
    v[k].as_f64().unwrap_or(0.) as i64
}
/// The old program keeps texts in arrays of this size: longer ones it would cut in the middle of a letter.
pub fn cut(t: &str, max: usize) -> String {
    let mut e = t.len().min(max - 1);
    while !t.is_char_boundary(e) {
        e -= 1;
    }
    t[..e].to_string()
}
/// The name of a show's folder, as podcast.c makes it.
pub fn show_id(itunes: &str, url: &str) -> String {
    if !itunes.is_empty() && itunes.chars().all(|c| c.is_ascii_digit()) {
        return cut(itunes, 17);
    }
    let (mut a, mut b) = (5381u32, 0u32);
    for c in url.bytes() {
        a = a.wrapping_mul(33).wrapping_add(c as u32);
        b = b.wrapping_mul(31).wrapping_add(c as u32);
    }
    format!("{a:08x}{b:08x}")
}
pub fn shows() -> Vec<Show> {
    let v = json(&dir().join("subscriptions.json"));
    let safe = |id: String, url: &str, it: &str| if id.is_empty() || id.contains(['/', '.']) { show_id(it, url) } else { id };
    v.as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["feed_url"].as_str().is_some_and(|u| u.starts_with("http")))
        .map(|v| Show {
            url: s(v, "feed_url"),
            id: safe(s(v, "feed_id"), &s(v, "feed_url"), &s(v, "itunes_id")),
            itunes: s(v, "itunes_id"),
            title: s(v, "title"),
            author: s(v, "author"),
            art: s(v, "artwork_url"),
            updated: n(v, "last_updated"),
            count: n(v, "episode_count").max(0) as usize,
            new: n(v, "new_episode_count").max(0) as usize,
            rest: v.clone(),
        })
        .collect()
}
pub fn save_shows(v: &[Show]) -> bool {
    let a: Vec<Value> = v
        .iter()
        .map(|w| {
            let mut o = if w.rest.is_object() { w.rest.clone() } else { json!({"description": ""}) };
            for (k, x) in [("feed_url", &w.url), ("feed_id", &w.id), ("itunes_id", &w.itunes), ("title", &w.title), ("author", &w.author), ("artwork_url", &w.art)] {
                o[k] = json!(x);
            }
            o["last_updated"] = json!(w.updated);
            o["episode_count"] = json!(w.count);
            o["new_episode_count"] = json!(w.new);
            o
        })
        .collect();
    put(&dir().join("subscriptions.json"), &Value::Array(a))
}
fn episodes_file(id: &str) -> PathBuf {
    dir().join(id).join("episodes.json")
}
pub fn episodes(id: &str) -> Vec<Ep> {
    json(&episodes_file(id))
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| {
            let file = PathBuf::from(s(v, "local_path"));
            Ep {
                guid: s(v, "guid"),
                title: s(v, "title"),
                url: s(v, "url"),
                about: s(v, "description"),
                sec: n(v, "duration").max(0) as u64,
                date: n(v, "pub_date"),
                file: if v["downloaded"] == true && file.is_file() { file } else { PathBuf::new() },
                new: v["is_new"] == true,
                bytes: n(v, "bytes").max(0) as u64,
            }
        })
        .collect()
}
pub fn save_episodes(id: &str, v: &[Ep]) -> bool {
    let a: Vec<Value> = v
        .iter()
        .map(|e| {
            let mut o = json!({"guid": e.guid, "title": e.title, "url": e.url, "description": e.about, "duration": e.sec, "pub_date": e.date,
                "progress": 0, "downloaded": !e.file.as_os_str().is_empty(), "is_new": e.new, "bytes": e.bytes});
            if !e.file.as_os_str().is_empty() {
                o["local_path"] = json!(e.file.to_string_lossy());
            }
            o
        })
        .collect();
    put(&episodes_file(id), &Value::Array(a))
}
/// Fresh episodes over the old ones: what is on the card stays, and stays known. Returns how many are new.
pub fn merge(old: &[Ep], mut fresh: Vec<Ep>) -> (Vec<Ep>, usize) {
    let mut new = 0;
    for e in &mut fresh {
        match old.iter().find(|o| o.guid == e.guid) {
            Some(o) => (e.file, e.new) = (o.file.clone(), o.new),
            None => e.new = !old.is_empty(),
        }
        new += e.new as usize;
    }
    // an episode that left the feed but is on the card
    fresh.extend(old.iter().filter(|o| !o.file.as_os_str().is_empty() && !fresh.iter().any(|e| e.guid == o.guid)).cloned().collect::<Vec<_>>());
    (fresh, new)
}

// ---------------------------------------------------------------- places
/// Where each episode was left, seconds; -1: heard to the end.
pub struct Places(Vec<(String, String, i64)>);
impl Places {
    pub fn read() -> Places {
        let v = json(&dir().join("progress.json"));
        Places(v.as_array().into_iter().flatten().map(|v| (s(v, "feed_url"), s(v, "guid"), n(v, "position"))).collect())
    }
    pub fn get(&self, url: &str, guid: &str) -> i64 {
        self.0.iter().find(|p| p.0 == url && p.1 == guid).map_or(0, |p| p.2)
    }
    pub fn set(&mut self, url: &str, guid: &str, sec: i64) {
        self.0.retain(|p| !(p.0 == url && p.1 == guid));
        self.0.push((url.into(), guid.into(), sec));
        // the old program holds this many
        let extra = self.0.len().saturating_sub(500);
        self.0.drain(..extra);
        let a: Vec<Value> = self.0.iter().map(|p| json!({"feed_url": p.0, "guid": p.1, "position": p.2})).collect();
        put(&dir().join("progress.json"), &Value::Array(a));
    }
}
/// The service's own note about long files, ms. It goes on with it when this program is closed.
pub fn service_place(f: &Path) -> Option<i64> {
    let t = std::fs::read_to_string(tune::state().join("book-positions.txt")).ok()?;
    let f = f.to_string_lossy();
    t.lines().filter_map(|l| l.split_once('\t')).find(|l| l.1 == f).and_then(|l| l.0.parse().ok())
}

/// A name for FAT32, cut to a sane length.
pub fn file_name(t: &str) -> String {
    let v: String = t.chars().map(|c| if c.is_control() || "/\\:*?\"<>|'`$!&;(){}[]#~".contains(c) { '_' } else { c }).collect();
    let v = cut(v.trim(), 150);
    let v = v.trim_matches([' ', '.']);
    if v.is_empty() { "_".into() } else { v.into() }
}

// ---------------------------------------------------------------- RSS
fn entity(t: &str) -> String {
    let mut o = String::with_capacity(t.len());
    let mut r = t;
    while let Some(i) = r.find('&') {
        o += &r[..i];
        r = &r[i..];
        let Some(e) = r.char_indices().take(12).find(|c| c.1 == ';').map(|c| c.0) else {
            o.push('&');
            r = &r[1..];
            continue;
        };
        let w = &r[1..e];
        let c = match w {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "laquo" => Some('«'),
            "raquo" => Some('»'),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            _ => w.strip_prefix('#').and_then(|n| match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok(),
                None => n.parse().ok(),
            }).and_then(char::from_u32),
        };
        match c {
            Some(c) => o.push(c),
            None => o += &r[..=e],
        }
        r = &r[e + 1..];
    }
    o + r
}
/// Plain words of a text that may hold CDATA, entities (twice over) and tags.
fn words(t: &str) -> String {
    let t = t.replace("<![CDATA[", "").replace("]]>", "");
    let t = entity(&entity(&t));
    let (mut o, mut tag) = (String::new(), false);
    let v: Vec<char> = t.chars().collect();
    for (i, &c) in v.iter().enumerate() {
        match c {
            '<' if v.get(i + 1).is_some_and(|n| n.is_ascii_alphabetic() || *n == '/') => {
                tag = true;
                o.push(' ');
            }
            '>' if tag => tag = false,
            _ if !tag => o.push(c),
            _ => {}
        }
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// The text of the first <name …>…</name>.
fn tag<'a>(x: &'a str, name: &str) -> Option<&'a str> {
    let (open, _, inner) = find(x, name, 0)?;
    let _ = open;
    inner
}
/// (attributes, end, text) of a tag from `from` on.
fn find<'a>(x: &'a str, name: &str, from: usize) -> Option<(&'a str, usize, Option<&'a str>)> {
    let pat = format!("<{name}");
    let mut o = from;
    loop {
        let i = o + x[o..].find(&pat)?;
        let a = i + pat.len();
        if !x[a..].starts_with([' ', '>', '/', '\n', '\r', '\t']) {
            o = a;
            continue;
        }
        let e = a + x[a..].find('>')?;
        if x[..e].ends_with('/') {
            return Some((&x[a..e - 1], e + 1, None));
        }
        let end = format!("</{name}");
        // the end after CDATA: it may hold anything
        let t = e + 1;
        let body = &x[t..];
        let skip = if body.trim_start().starts_with("<![CDATA[") { body.find("]]>").unwrap_or(0) } else { 0 };
        let z = t + skip + body[skip..].find(&end)?;
        return Some((&x[a..e], z, Some(&x[t..z])));
    }
}
fn attr(a: &str, k: &str) -> Option<String> {
    let mut o = 0;
    loop {
        let i = o + a[o..].find(k)?;
        let r = a[i + k.len()..].trim_start();
        let own = i == 0 || a[..i].ends_with([' ', '\n', '\t', '\r']);
        if let (true, Some(r)) = (own, r.strip_prefix('=')) {
            let r = r.trim_start();
            let q = r.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            return Some(entity(r[1..].split(q).next()?).trim().into());
        }
        o = i + k.len();
    }
}
/// "3725", "62:05", "1:02:05".
pub fn seconds(t: &str) -> u64 {
    t.trim().split(':').try_fold(0u64, |a, p| p.trim().split('.').next().unwrap_or("").parse::<u64>().ok().map(|p| (a.min(1 << 30)) * 60 + p)).unwrap_or(0)
}
/// "Tue, 05 Mar 2024 08:00:00 +0300" as unix time; the zone is not worth the trouble.
pub fn date(t: &str) -> i64 {
    let w: Vec<&str> = t.split(|c: char| c == ',' || c == ' ' || c == '-').filter(|w| !w.is_empty()).collect();
    let mon = |w: &str| w.get(..3).and_then(|m| "janfebmaraprmayjunjulaugsepoctnovdec".find(&m.to_lowercase())).filter(|i| i % 3 == 0).map(|i| i as i64 / 3 + 1);
    let Some(m) = w.iter().position(|w| mon(w).is_some()) else { return 0 };
    let (Some(d), Some(y)) = (m.checked_sub(1).and_then(|i| w[i].parse::<i64>().ok()), w.get(m + 1).and_then(|y| y.parse::<i64>().ok())) else { return 0 };
    let hms: Vec<i64> = w.get(m + 2).map_or(vec![], |t| t.split(':').filter_map(|n| n.parse().ok()).collect());
    let mm = mon(w[m]).unwrap();
    let y = if y < 100 { y + 2000 } else { y };
    // days since 1970
    let (yy, mp) = (if mm <= 2 { y - 1 } else { y }, (mm + 9) % 12);
    let days = 365 * yy + yy.div_euclid(4) - yy.div_euclid(100) + yy.div_euclid(400) + (mp * 153 + 2) / 5 + d - 1 - 719_468;
    days * 86400 + hms.first().unwrap_or(&0) * 3600 + hms.get(1).unwrap_or(&0) * 60
}
/// The show and its episodes, newest first.
pub fn feed(b: &[u8]) -> Option<(Show, Vec<Ep>)> {
    let head = String::from_utf8_lossy(&b[..b.len().min(200)]).to_lowercase();
    let x = if head.contains("windows-1251") { cp1251(b) } else { String::from_utf8_lossy(b).into_owned() };
    let chan = find(&x, "channel", 0).map(|c| c.0.as_ptr() as usize - x.as_ptr() as usize).or_else(|| x.find("<channel"))?;
    let first = x[chan..].find("<item").map_or(x.len(), |i| chan + i);
    let top = &x[chan..first];
    let mut w = Show { title: cut(&words(tag(top, "title").unwrap_or("")), 256), author: cut(&words(tag(top, "itunes:author").unwrap_or("")), 128), ..Show::default() };
    w.art = find(top, "itunes:image", 0).and_then(|t| attr(t.0, "href")).unwrap_or_default();
    let mut v: Vec<Ep> = Vec::new();
    let mut o = first;
    while v.len() < MOST {
        let Some((_, end, Some(i))) = find(&x, "item", o) else { break };
        o = end;
        let Some(enc) = find(i, "enclosure", 0) else { continue };
        let Some(url) = attr(enc.0, "url").filter(|u| u.starts_with("http")) else { continue };
        let guid = words(tag(i, "guid").unwrap_or(""));
        let guid = cut(if guid.is_empty() { &url } else { &guid }, 128);
        if v.iter().any(|e| e.guid == guid) {
            continue;
        }
        v.push(Ep {
            guid,
            title: cut(&words(tag(i, "title").unwrap_or("Без названия")), 256),
            about: cut(&words(tag(i, "description").unwrap_or("")), 400),
            sec: seconds(&words(tag(i, "itunes:duration").unwrap_or(""))),
            date: date(&words(tag(i, "pubDate").unwrap_or(""))),
            bytes: attr(enc.0, "length").and_then(|l| l.parse().ok()).filter(|l| *l > 100_000).unwrap_or(0),
            url,
            ..Ep::default()
        });
    }
    // some feeds go from the first episode on
    if v.len() > 1 && v[0].date > 0 && v[0].date < v[v.len() - 1].date {
        v.reverse();
    }
    (!w.title.is_empty() || !v.is_empty()).then_some((w, v))
}
fn cp1251(b: &[u8]) -> String {
    b.iter()
        .map(|&c| match c {
            0..=0x7f => c as char,
            0xc0..=0xff => char::from_u32(0x410 + c as u32 - 0xc0).unwrap(),
            0xa8 => 'Ё',
            0xb8 => 'ё',
            0xab => '«',
            0xbb => '»',
            0x96 => '–',
            0x97 => '—',
            0x85 => '…',
            0xb9 => '№',
            _ => ' ',
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const F: &str = r#"<?xml version="1.0"?><rss><channel><title>Мой &amp; твой</title><itunes:author>Кто-то</itunes:author><itunes:image href="https://a/b.jpg"/>
<item><title><![CDATA[Первый </title> <b>выпуск</b>]]></title><guid isPermaLink="false">1</guid><enclosure type="audio/mpeg" url="https://a/1.mp3?x=1&amp;y=2" length="5000000"/><itunes:duration>1:02:05</itunes:duration><pubDate>Tue, 05 Mar 2024 08:00:00 +0300</pubDate></item>
<item><title>Без файла</title></item>
<item><title>Второй &#8212; &amp;laquo;два&amp;raquo;</title><guid/><enclosure url='https://a/2.mp3' length='0'/><itunes:duration>125</itunes:duration></item></channel></rss>"#;
    #[test]
    fn rss() {
        let (w, v) = feed(F.as_bytes()).unwrap();
        assert_eq!((w.title.as_str(), w.author.as_str(), w.art.as_str()), ("Мой & твой", "Кто-то", "https://a/b.jpg"));
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].title.as_str(), v[0].url.as_str(), v[0].sec, v[0].bytes, v[0].date), ("Первый выпуск", "https://a/1.mp3?x=1&y=2", 3725, 5_000_000, 1_709_625_600));
        assert_eq!((v[1].title.as_str(), v[1].guid.as_str(), v[1].sec), ("Второй — «два»", "https://a/2.mp3", 125));
        // cut anywhere it is not a crash
        for n in 0..F.len() {
            feed(&F.as_bytes()[..n]);
        }
    }
    #[test]
    fn ids_like_the_old_program() {
        assert_eq!(show_id("123456", "x"), "123456");
        assert_eq!(show_id("", "a"), format!("{:08x}{:08x}", 5381u32 * 33 + 97, 97));
        assert_eq!(cut("Яблоко", 4), "Я");
        assert_eq!(file_name("Выпуск 5: «да?»."), "Выпуск 5_ «да_»");
        assert_eq!(file_name(".."), "_");
    }
    #[test]
    fn merging() {
        let e = |g: &str| Ep { guid: g.into(), ..Ep::default() };
        let mut old = vec![e("1"), e("0")];
        old[1].file = "/x.mp3".into();
        let (v, n) = merge(&old, vec![e("2"), e("1")]);
        assert_eq!((v.len(), n, v[0].new, v[1].new, v[2].guid.as_str()), (3, 1, true, false, "0"));
        assert_eq!(merge(&[], vec![e("2")]).1, 0);
    }
}
