//! Pictures from thumbnails.libretro.com: no account is needed, they are named after the games.
use kit::Img;
use roms::{dir_of, Titles};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tune::net::{escape, fetch, Miss};

const ARCADE: &[&str] = &["FBNeo - Arcade Games", "MAME"];
/// Tag of the console -> folders of the server.
fn systems(tag: &str) -> &'static [&'static str] {
    match tag {
        "FC" | "NES" => &["Nintendo - Nintendo Entertainment System"],
        "FDS" => &["Nintendo - Family Computer Disk System"],
        "SFC" | "SNES" => &["Nintendo - Super Nintendo Entertainment System"],
        "N64" => &["Nintendo - Nintendo 64"],
        "GB" | "SGB" => &["Nintendo - Game Boy", "Nintendo - Game Boy Color"],
        "GBC" => &["Nintendo - Game Boy Color", "Nintendo - Game Boy"],
        "GBA" => &["Nintendo - Game Boy Advance"],
        "NDS" => &["Nintendo - Nintendo DS"],
        "VB" => &["Nintendo - Virtual Boy"],
        "PKM" | "POKE" | "POKEMINI" => &["Nintendo - Pokemon Mini"],
        "MD" => &["Sega - Mega Drive - Genesis"],
        "SMS" => &["Sega - Master System - Mark III"],
        "GG" => &["Sega - Game Gear"],
        "SG1000" => &["Sega - SG-1000"],
        "SEGACD" => &["Sega - Mega-CD - Sega CD"],
        "32X" => &["Sega - 32X"],
        "SATURN" | "SS" => &["Sega - Saturn"],
        "DC" => &["Sega - Dreamcast"],
        "PS" => &["Sony - PlayStation"],
        "PSP" => &["Sony - PlayStation Portable"],
        "PCE" => &["NEC - PC Engine - TurboGrafx 16", "NEC - PC Engine CD - TurboGrafx-CD"],
        "PCECD" => &["NEC - PC Engine CD - TurboGrafx-CD"],
        "SGFX" => &["NEC - PC Engine SuperGrafx"],
        "NGP" => &["SNK - Neo Geo Pocket"],
        "NGPC" => &["SNK - Neo Geo Pocket Color", "SNK - Neo Geo Pocket"],
        "NEOCD" => &["SNK - Neo Geo CD"],
        "A2600" => &["Atari - 2600"],
        "A5200" => &["Atari - 5200"],
        "A7800" => &["Atari - 7800"],
        "LYNX" => &["Atari - Lynx"],
        "COLECO" => &["Coleco - ColecoVision"],
        "MSX" => &["Microsoft - MSX", "Microsoft - MSX2"],
        "C64" => &["Commodore - 64"],
        "AMIGA" | "PUAE" => &["Commodore - Amiga"],
        "CPC" => &["Amstrad - CPC"],
        "WS" => &["Bandai - WonderSwan", "Bandai - WonderSwan Color"],
        "WSC" => &["Bandai - WonderSwan Color", "Bandai - WonderSwan"],
        "DOS" => &["DOS"],
        t if roms::is_arcade(t) => ARCADE,
        _ => &[],
    }
}
pub fn known(tag: &str, game: &Path) -> &'static [&'static str] {
    let zip = game.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip") || e.eq_ignore_ascii_case("7z"));
    match dir_of(tag, game) {
        "DC" if zip => ARCADE, // Naomi and Atomiswave sets
        t => systems(t),
    }
}
fn root() -> String {
    std::env::var("NX_THUMBS_URL").unwrap_or_else(|_| "https://thumbnails.libretro.com".into())
}
/// The names of a page with a list of files: href="Sonic%20%28USA%29.png"
fn names(html: &str) -> Titles {
    let mut t = Titles::default();
    for l in html.split("href=\"").skip(1) {
        let Some(n) = l.split('"').next().and_then(|n| n.strip_suffix(".png")) else { continue };
        let b = n.as_bytes();
        let (mut o, mut i) = (Vec::new(), 0);
        while i < b.len() {
            let hex = || std::str::from_utf8(b.get(i + 1..i + 3)?).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
            match (b[i], if b[i] == b'%' { hex() } else { None }) {
                (_, Some(c)) => {
                    o.push(c);
                    i += 3;
                }
                (c, None) => {
                    o.push(c);
                    i += 1;
                }
            }
        }
        let n = String::from_utf8_lossy(&o).replace("&amp;", "&");
        if !n.contains('/') {
            t.add(&n);
        }
    }
    t
}
type Names = Arc<OnceLock<Option<Titles>>>;
/// What the server has, asked for once for each console.
#[derive(Default)]
pub struct Shelf(Mutex<HashMap<&'static str, Names>>);
impl Shelf {
    fn of(&self, sys: &'static str) -> Names {
        let cell = self.0.lock().unwrap().entry(sys).or_default().clone();
        cell.get_or_init(|| {
            let b = fetch(&format!("{}/{}/Named_Boxarts/", root(), escape(sys)), 24 << 20).ok()?;
            Some(names(&String::from_utf8_lossy(&b))).filter(|t| !t.is_empty())
        });
        cell
    }
}
/// What the server puts in the place of characters a file name cannot have.
fn clean(s: &str) -> String {
    s.replace(['&', '*', '/', ':', '`', '<', '>', '?', '\\', '|', '"'], "_")
}
/// Without the list: the names such games usually have there.
fn guesses(stem: &str) -> Vec<String> {
    let bare = stem.split(['(', '[']).next().unwrap_or("").trim();
    let mut v = vec![stem.to_string()];
    let mut order = vec!["USA", "Europe", "Japan", "World", "USA, Europe", "Japan, USA"];
    for (code, r) in [("(E)", "Europe"), ("(J)", "Japan"), ("(W)", "World"), ("(Europe", "Europe"), ("(Japan", "Japan")] {
        if stem.contains(code) {
            order.retain(|o| *o != r);
            order.insert(0, r);
        }
    }
    v.extend(order.iter().map(|r| format!("{bare} ({r})")));
    v.push(bare.into());
    v
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bad {
    None,
    Net,
    Card,
}
/// Where the launcher looks for the picture of a game: next to its file, or to its folder.
pub fn place(game: &Path, kind: &str) -> PathBuf {
    let stem = |p: &Path| p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let dir = game.parent().unwrap_or(game);
    let own = dir.file_name().unwrap_or_default().to_string_lossy() == stem(game).as_str() && dir.parent() != Some(&roms::roms());
    let (d, n) = if own { (dir.parent().unwrap_or(dir), dir.file_name().unwrap_or_default().to_string_lossy().into_owned()) } else { (dir, stem(game)) };
    d.join(".media").join(kind).join(format!("{n}.png"))
}
fn save(b: &[u8], to: &Path) -> Result<(), Bad> {
    let i = Img::decode(b).ok_or(Bad::None)?;
    // no larger than the menus draw it
    let small = if i.w > 640 || i.h > 480 { i.inside(640, 480, 1.).png() } else { None };
    let new = to.with_extension("new");
    let ok = std::fs::create_dir_all(to.parent().unwrap()).and_then(|_| std::fs::write(&new, small.as_deref().unwrap_or(b))).and_then(|_| std::fs::rename(&new, to));
    if ok.is_err() {
        let _ = std::fs::remove_file(&new);
        return Err(Bad::Card);
    }
    Ok(())
}
/// Finds and saves the box and the screenshot. `title`: the full name of an arcade set.
pub fn find(shelf: &Shelf, tag: &str, game: &Path, title: &str, say: &dyn Fn(&str)) -> Result<PathBuf, Bad> {
    let stem = game.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let arcade = known(tag, game) == ARCADE;
    say("searching");
    let mut net = false;
    let mut get = |sys: &str, kind: &str, name: &str| match fetch(&format!("{}/{}/{kind}/{}.png", root(), escape(sys), escape(&clean(name))), 12 << 20) {
        Ok(b) => Some(b),
        Err(m) => {
            net |= m == Miss::Net;
            None
        }
    };
    for sys in known(tag, game) {
        let list = shelf.of(sys);
        let names: Vec<String> = match list.get().and_then(|t| t.as_ref()) {
            Some(t) => {
                let v = if arcade { [title, &stem] } else { [&stem, title] };
                v.iter().find_map(|n| t.find(n, &stem)).map(|n| vec![n.to_string()]).unwrap_or_default()
            }
            None if arcade => vec![title.into(), stem.clone()],
            None => guesses(&stem),
        };
        for n in names.iter().filter(|n| !n.is_empty()) {
            let Some(b) = get(sys, "Named_Boxarts", n) else { continue };
            say("downloading");
            let shot = get(sys, "Named_Snaps", n).or_else(|| get(sys, "Named_Titles", n));
            say("saving");
            let to = place(game, "boxart");
            save(&b, &to)?;
            if let Some(s) = shot {
                let p = place(game, "screenshot");
                // a frame the user has made stays
                if !p.exists() {
                    let _ = save(&s, &p);
                }
            }
            return Ok(to);
        }
    }
    Err(if net { Bad::Net } else { Bad::None })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn list_of_files() {
        let t = names(r#"<a href="../">..</a><a href="Sonic%20The%20Hedgehog%20%28USA%2C%20Europe%29.png">Sonic..</a> <a href="Tom%20_%20Jerry.png">x</a><a href="bad%2">"#);
        assert_eq!(t.len(), 2);
        assert_eq!(t.find("Sonic The Hedgehog", "Sonic The Hedgehog"), Some("Sonic The Hedgehog (USA, Europe)"));
    }
    #[test]
    fn guess() {
        assert_eq!(guesses("Contra (E) [!]")[1], "Contra (Europe)");
        assert_eq!(clean("Q*bert: 1/2"), "Q_bert_ 1_2");
        assert_eq!(known("MGBA", Path::new("a.gba")), ["Nintendo - Game Boy Advance"]);
        assert!(known("PORTS", Path::new("a.sh")).is_empty());
    }
}
