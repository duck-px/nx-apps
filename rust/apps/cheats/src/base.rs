//! Which file of libretro-database (CC BY-SA 4.0) belongs to which game, and where the emulator looks for it.
use roms::{dir_of, Game, Titles};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// The console's folder in Cheats/ -> the folder of the database.
const MAP: [(&str, &str); 33] = [
    ("FC", "Nintendo - Nintendo Entertainment System"),
    ("FDS", "Nintendo - Family Computer Disk System"),
    ("GB", "Nintendo - Game Boy"),
    ("SGB", "Nintendo - Game Boy"),
    ("GBC", "Nintendo - Game Boy Color"),
    ("GBA", "Nintendo - Game Boy Advance"),
    ("SFC", "Nintendo - Super Nintendo Entertainment System"),
    ("VB", "Nintendo - Virtual Boy"),
    ("N64", "Nintendo - Nintendo 64"),
    ("NDS", "Nintendo - Nintendo DS"),
    ("SMS", "Sega - Master System - Mark III"),
    ("GG", "Sega - Game Gear"),
    ("MD", "Sega - Mega Drive - Genesis"),
    ("32X", "Sega - 32X"),
    ("SEGACD", "Sega - Mega-CD - Sega CD"),
    ("SG1000", "Sega - SG-1000"),
    ("DC", "Sega - Dreamcast"),
    ("PS", "Sony - PlayStation"),
    ("PSP", "Sony - PlayStation Portable"),
    ("PCE", "NEC - PC Engine - TurboGrafx 16"),
    ("A2600", "Atari - 2600"),
    ("A5200", "Atari - 5200"),
    ("A7800", "Atari - 7800"),
    ("LYNX", "Atari - Lynx"),
    ("COLECO", "Coleco - ColecoVision"),
    ("NGP", "SNK - Neo Geo Pocket"),
    ("NGPC", "SNK - Neo Geo Pocket Color"),
    ("WS", "Bandai - WonderSwan"),
    ("WSC", "Bandai - WonderSwan Color"),
    ("FBN", "FBNeo - Arcade Games"),
    ("MSX", "Microsoft - MSX"),
    ("MSX", "Microsoft - MSX2"),
    ("PRBOOM", "PrBoom"),
];

#[derive(Default)]
pub struct Base {
    pub commit: String,
    dirs: HashMap<&'static str, Titles>, // folder of the database: its files
}
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub folder: &'static str,
    pub file: String,
}
impl Base {
    pub fn read(t: &'static str) -> Base {
        let mut b = Base::default();
        let mut now = "";
        for l in t.lines() {
            if let Some(h) = l.strip_prefix('#') {
                b.commit = h.split('\t').nth(1).unwrap_or("").into();
            } else if let Some(f) = l.strip_prefix('=') {
                now = f;
            } else if !l.contains("(Rumbles)") {
                b.dirs.entry(now).or_default().add(l.trim_end_matches(".cht"));
            }
        }
        b
    }
    pub fn find(&self, g: &Game) -> Option<Hit> {
        let arcade = roms::is_arcade(&g.tag);
        let tag = if arcade { "FBN" } else { dir_of(&g.tag, &g.path) };
        let stem = g.stem();
        MAP.iter().filter(|m| m.0 == tag).find_map(|m| {
            // arcade sets are short names ("dino"): the full title was found for them
            let names = if arcade { [&g.name, &stem] } else { [&stem, &g.name] };
            let t = self.dirs.get(m.1)?;
            names.iter().find_map(|n| t.find(n, &stem)).map(|n| Hit { folder: m.1, file: format!("{n}.cht") })
        })
    }
    pub fn knows(tag: &str, g: &Path) -> bool {
        roms::is_arcade(tag) || MAP.iter().any(|m| m.0 == dir_of(tag, g))
    }
}

/// The file for a game: the first name the emulator tries, "Aladdin.zip.cht".
pub fn place(g: &Game) -> PathBuf {
    let n = g.path.file_name().unwrap_or_default().to_string_lossy();
    kit::card().join("Cheats").join(dir_of(&g.tag, &g.path)).join(format!("{n}.cht"))
}
/// What is on the card for it already, under any name it could have come with.
pub fn have(g: &Game, hit: Option<&Hit>) -> Option<PathBuf> {
    let p = place(g);
    let d = p.parent()?.to_path_buf();
    let mut v = vec![p, d.join(format!("{}.cht", g.stem())), d.join(format!("{}.cht", roms::plain(&g.stem()))), d.join(format!("{}.cht", g.name))];
    v.extend(hit.map(|h| d.join(&h.file)));
    v.into_iter().find(|p| std::fs::metadata(p).is_ok_and(|m| m.len() > 0))
}
/// "cheats = 14" or "cheats = "14""; 0: not a cheat file.
pub fn cheats(b: &[u8]) -> u32 {
    let t = String::from_utf8_lossy(b);
    let mut l = t.lines().filter_map(|l| l.trim().strip_prefix("cheats")).filter_map(|l| l.trim().strip_prefix('='));
    l.next().and_then(|v| v.trim().trim_matches('"').parse().ok()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn game(p: &str, name: &str, tag: &str) -> Game {
        Game { path: p.into(), name: name.into(), tag: tag.into(), ..Game::default() }
    }
    #[test]
    fn finds() {
        let b = Base::read(include_str!("../cheats.idx"));
        assert_eq!(b.commit.len(), 40);
        let f = |p: &str, n: &str, t: &str| b.find(&game(p, n, t)).map(|h| h.file);
        assert!(f("Aladdin.zip", "Аладдин", "MD").unwrap().contains("Aladdin"));
        assert!(f("Streets of Rage 2.zip", "Улицы ярости 2", "MD").unwrap().contains("Streets of Rage"));
        assert!(f("kof94.zip", "The King of Fighters 94", "MAME").is_some());
        assert!(f("Metroid Fusion (Europe).zip", "", "MGBA").unwrap().contains("Metroid Fusion"));
        assert_eq!(f("Аладдин.zip", "Аладдин", "MD"), None::<String>);
        assert_eq!(f("x.zip", "x", "PORTS"), None);
    }
    #[test]
    fn folders_of_the_emulator() {
        assert_eq!(dir_of("MGBA", Path::new("a.gba")), "GBA");
        assert_eq!(dir_of("GPGX", Path::new("a.GG")), "GG");
        assert_eq!(dir_of("CPS2", Path::new("a.zip")), "CPS2");
    }
    #[test]
    fn counts() {
        assert_eq!(cheats(b"cheats = 14\n\ncheat0_desc = \"x\""), 14);
        assert_eq!(cheats(b"\r\ncheats = \"3\"\r\n"), 3);
        assert_eq!(cheats(b"404: Not Found"), 0);
    }
}
