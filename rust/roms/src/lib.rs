//! The games on the card, the way the launcher sees them.
pub mod time;
mod titles;
use kit::{card, natural, shared, Img};
pub use titles::Titles;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Game {
    pub path: PathBuf,
    pub name: String,
    pub console: String, // "Sega Genesis"
    pub tag: String,     // "MD"
}
impl Game {
    /// The file's name without its ending.
    pub fn stem(&self) -> String {
        self.path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
    }
    /// "Sega Genesis (MD)/Aladdin.zip"
    pub fn rel(&self) -> String {
        self.path.strip_prefix(roms()).unwrap_or(&self.path).to_string_lossy().into_owned()
    }
}
pub fn roms() -> PathBuf {
    card().join("Roms")
}
/// "Game Boy Advance (GBA)": name and tag.
pub fn console(folder: &str) -> (String, String) {
    match (folder.rfind('('), folder.rfind(')')) {
        (Some(o), Some(c)) if c > o + 1 => (folder[..o].trim().into(), folder[o + 1..c].trim().into()),
        _ => (folder.trim().into(), String::new()),
    }
}
/// The tag of the console behind the tag of a core: its folder in Cheats/ (CheatMatch_consoleFolders of the firmware).
pub fn dir_of<'a>(tag: &'a str, game: &Path) -> &'a str {
    match tag {
        "MGBA" => "GBA",
        "SUPA" => "SFC",
        "PSX" => "PS",
        "DCX" => "DC",
        "GPGX" => match game.extension().unwrap_or_default().to_string_lossy().to_lowercase().as_str() {
            "gg" => "GG",
            "sms" => "SMS",
            "sg" | "sc" => "SG1000",
            "cue" | "chd" | "iso" | "m3u" => "SEGACD",
            _ => "MD",
        },
        t => t,
    }
}

/// A title to compare by: "The Legend of Zelda - A Link to the Past (USA) [!]" -> "legendofzeldalinktopast"
pub fn norm(s: &str) -> String {
    let s = s.split(['(', '[']).next().unwrap_or("").to_lowercase();
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !["", "the", "disney", "disneys", "a", "s", "and"].contains(w))
        .map(|w| match w {
            "ii" => "2",
            "iii" => "3",
            "iv" => "4",
            w => w,
        })
        .collect()
}

fn ext(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}
/// "Sonic (USA) [!]": "Sonic".
pub fn plain(s: &str) -> String {
    let (mut o, mut deep) = (String::new(), 0);
    for c in s.chars() {
        match c {
            '(' | '[' => deep += 1,
            ')' | ']' => deep = (deep - 1).max(0),
            c if deep == 0 => o.push(if c == '_' { ' ' } else { c }),
            _ => {}
        }
    }
    let o = o.split_whitespace().collect::<Vec<_>>().join(" ");
    if o.is_empty() { s.trim().into() } else { o }
}
/// The names of a folder: map.txt, "<file>\t<name>".
pub fn names(dir: &Path) -> HashMap<String, String> {
    let t = std::fs::read(dir.join("map.txt")).unwrap_or_default();
    String::from_utf8_lossy(&t)
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(f, n)| (f.into(), n.split('\t').next().unwrap_or("").trim().into()))
        .filter(|x: &(String, String)| !x.1.is_empty())
        .collect()
}
/// The firmware's table of arcade sets: "dino" is "Cadillacs and Dinosaurs".
pub fn arcade() -> HashMap<String, String> {
    let t = std::fs::read(card().join(".system/res/arcade/FBN.txt")).unwrap_or_default();
    String::from_utf8_lossy(&t).lines().filter_map(|l| { let mut w = l.split('\t'); Some((w.next()?.to_string(), w.next()?.to_string())) }).collect()
}
pub fn is_arcade(tag: &str) -> bool {
    ["FBN", "MAME", "CPS1", "CPS2", "CPS3", "NEOGEO"].contains(&tag)
}
fn is_game(p: &Path) -> bool {
    const NO: [&str; 28] = [
        "", "txt", "png", "jpg", "jpeg", "webp", "cfg", "srm", "sav", "state", "xml", "dat", "nfo", "pdf", "md", "bin", "img", "sub", "ccd",
        "wav", "mp3", "ogg", "flac", "part", "crdownload", "tmp", "bak", "new",
    ];
    !NO.contains(&ext(p).as_str())
}
fn walk(dir: &Path, deep: u8, out: &mut Vec<Game>, con: &(String, String), sets: &HashMap<String, String>) {
    let map = names(dir);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with('.') {
            continue;
        }
        let p = e.path();
        let Ok(m) = std::fs::metadata(&p) else { continue };
        let mut put = |path: PathBuf, file: &str| {
            let stem = Path::new(file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let set = if is_arcade(&con.1) { sets.get(&stem).cloned() } else { None };
            let name = map.get(file).cloned().or(set).unwrap_or_else(|| plain(&stem));
            // hidden in the launcher
            if !name.starts_with('.') {
                out.push(Game { path, name, console: con.0.clone(), tag: con.1.clone() });
            }
        };
        if m.is_dir() {
            // a game that is a folder: with a disc list of the same name in it
            let disc = ["m3u", "cue"].iter().map(|x| p.join(format!("{n}.{x}"))).find(|d| d.is_file());
            match disc {
                Some(d) => {
                    let n = map.get(&n).cloned().unwrap_or_else(|| plain(&n));
                    if !n.starts_with('.') {
                        out.push(Game { path: d, name: n, console: con.0.clone(), tag: con.1.clone() });
                    }
                }
                None if deep > 0 => walk(&p, deep - 1, out, con, sets),
                None => {}
            }
        } else if m.len() > 0 && is_game(&p) {
            put(p, &n);
        }
    }
}
/// Every game, by name. Ports, PICO-8 carts and engines are not here.
pub fn all() -> Vec<Game> {
    let mut v = Vec::new();
    let sets = arcade();
    for e in std::fs::read_dir(roms()).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let c = console(&n);
        if !n.starts_with('.') && e.path().is_dir() && !["PORTS", "P8", "PRBOOM", "EXTRAS"].contains(&c.1.as_str()) {
            walk(&e.path(), 2, &mut v, &c, &sets);
        }
    }
    v.sort_by(|a, b| natural(&a.name, &b.name));
    v
}

/// "boxart", "screenshot" or "" (the old mixed one): the file, if there is one.
pub fn art(game: &Path, kind: &str) -> Option<PathBuf> {
    let one = |p: &Path| {
        let d = p.parent()?.join(".media");
        let d = if kind.is_empty() { d } else { d.join(kind) };
        let (stem, full) = (p.file_stem()?.to_string_lossy().into_owned(), p.file_name()?.to_string_lossy().into_owned());
        [stem, full].iter().flat_map(|n| ["png", "jpg", "jpeg", "webp"].map(|e| d.join(format!("{n}.{e}")))).find(|f| f.is_file())
    };
    one(game).or_else(|| if ["cue", "m3u"].contains(&ext(game).as_str()) { one(game.parent()?) } else { None })
}
/// Its cover, else anything there is.
pub fn cover(game: &Path) -> Option<PathBuf> {
    ["boxart", "", "screenshot"].iter().find_map(|k| art(game, k))
}
/// A picture in a frame of w by h: a cover fills it, anything of another shape stays whole.
pub fn fitted(i: &Img, w: usize, h: usize) -> Img {
    let (a, b) = (i.w as f32 / i.h as f32, w as f32 / h as f32);
    if (a / b - 1.).abs() < 0.2 { i.cover(w, h) } else { i.inside(w, h, 4.) }
}

/// The launcher starts the game as soon as this program closes.
pub fn start(g: &mut kit::G, game: &Path) -> bool {
    let to = std::env::var("NX_LAUNCH").unwrap_or_else(|_| "/tmp/nextui_launch".into());
    let ok = game.exists() && std::fs::write(to, format!("{}\n", game.display())).is_ok();
    g.quit |= ok;
    ok
}
/// The last games, newest first.
pub fn recent() -> Vec<PathBuf> {
    let t = std::fs::read_to_string(shared().join(".minui/recent.txt")).unwrap_or_default();
    t.lines().filter_map(|l| l.split('\t').next()).map(|p| card().join(p.trim_start_matches("/mnt/SDCARD").trim_start_matches('/'))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_of_games() {
        assert_eq!(plain("Sonic_The Hedgehog (USA) (Rev 1) [!]"), "Sonic The Hedgehog");
        assert_eq!(plain("(broken"), "(broken");
        assert_eq!(console("Game Boy Advance (GBA)"), ("Game Boy Advance".into(), "GBA".into()));
        assert_eq!(console("Разное"), ("Разное".into(), String::new()));
    }
}
