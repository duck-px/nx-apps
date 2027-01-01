//! What is known of the awards without the network: the server's answers and the journals in .userdata/shared/.ra,
//! kept by the firmware (common/ra_offline.c).
use kit::{card, natural, shared};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default)]
pub struct Award {
    pub title: String,
    pub text: String,
    pub points: u32,
    pub badge: String,
    pub when: Option<i64>, // earned
    pub waiting: bool,     // the server does not know of it yet
    pub rarity: f32,       // of all players, in percent; 0: unknown
}
#[derive(Clone, Debug, Default)]
pub struct Game {
    pub id: u32,
    session: u32,
    pub title: String,
    pub rom: Option<PathBuf>,
    pub awards: Vec<Award>,
}
impl Game {
    pub fn got(&self) -> usize {
        self.awards.iter().filter(|a| a.when.is_some()).count()
    }
    pub fn last(&self) -> Option<&Award> {
        self.awards.iter().filter(|a| a.when.is_some()).max_by_key(|a| a.when)
    }
    /// The award's own picture, coloured or grey.
    pub fn badge(&self, a: &Award) -> PathBuf {
        let folder = self.rom.as_ref().and_then(|r| r.strip_prefix(roms::roms()).ok()).and_then(|r| r.components().next());
        let dir = match folder {
            Some(f) => roms::roms().join(f).join(".retroachievements/badges"),
            None => root().join("cache/badges"),
        };
        dir.join(self.id.to_string()).join(format!("{}{}.png", a.badge, if a.when.is_some() { "" } else { "_lock" }))
    }
}
fn root() -> PathBuf {
    shared().join(".ra")
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Sets {
    game_id: u32,
    title: Option<String>,
    rich_presence_game_id: Option<u32>,
    #[serde(default)]
    sets: Vec<Set>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Set {
    #[serde(default)]
    achievements: Vec<Def>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Def {
    #[serde(rename = "ID")]
    id: u32,
    title: Option<String>,
    description: Option<String>,
    #[serde(default)]
    flags: u32,
    #[serde(default)]
    points: u32,
    badge_name: Option<String>,
    rarity: Option<f32>,
}
#[derive(Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct Session {
    unlocks: Vec<Unlock>,
    hardcore_unlocks: Vec<Unlock>,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Unlock {
    #[serde(rename = "ID")]
    id: u32,
    #[serde(default)]
    when: i64,
}
#[derive(Deserialize)]
struct Line {
    a: u32,
    m: String,
    t: i64,
}
/// Awards of a journal: (the game's fingerprint, the award) and when.
fn journal(name: &str) -> HashMap<(String, u32), i64> {
    let t = std::fs::read(root().join("pending").join(name)).unwrap_or_default();
    String::from_utf8_lossy(&t).lines().filter_map(|l| serde_json::from_str::<Line>(l).ok()).map(|l| ((l.m, l.a), l.t)).collect()
}
/// The awards that wait for the network.
pub fn waiting() -> usize {
    journal("unlocks.jsonl").len()
}

/// The server's warning about the emulator, not an award.
const HIDDEN: u32 = 101000001;

fn read_one(dir: &Path, wait: &HashMap<(String, u32), i64>, sent: &HashMap<(String, u32), i64>) -> Option<Game> {
    let hash = dir.file_name()?.to_string_lossy().into_owned();
    let s: Sets = serde_json::from_slice(&std::fs::read(dir.join("sets.json")).ok()?).ok()?;
    let session = s.rich_presence_game_id.filter(|i| *i > 0).unwrap_or(s.game_id);
    let e: Session = std::fs::read(root().join(format!("cache/sessions/{session}.json"))).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let known: HashMap<u32, i64> = e.hardcore_unlocks.iter().chain(&e.unlocks).map(|u| (u.id, u.when)).collect();
    let mut awards = Vec::new();
    for d in s.sets.into_iter().flat_map(|s| s.achievements) {
        if d.flags != 3 || d.id == HIDDEN {
            continue; // 3: the published ones
        }
        let key = (hash.clone(), d.id);
        let (when, waiting) = match (known.get(&d.id), wait.get(&key), sent.get(&key)) {
            (Some(t), _, _) => (Some(*t), false),
            (None, Some(t), _) => (Some(*t), true),
            (None, None, t) => (t.copied(), false),
        };
        let title = d.title.unwrap_or_default();
        awards.push(Award {
            title: title.trim_start_matches("[m]").trim_end_matches("[m]").trim().into(),
            text: d.description.unwrap_or_default(),
            points: d.points,
            badge: d.badge_name.unwrap_or_default(),
            when,
            waiting,
            rarity: d.rarity.unwrap_or(0.),
        });
    }
    if awards.is_empty() {
        return None;
    }
    let rom = std::fs::read_to_string(dir.join("rom.txt")).ok().map(|t| {
        let t = t.trim();
        if t.starts_with('/') { PathBuf::from(t) } else { card().join(t) }
    });
    Some(Game { id: s.game_id, session, title: s.title.unwrap_or_default(), rom: rom.filter(|r| r.is_file()), awards })
}
/// Every game whose awards are on the card. The discs of a game are one game: its list of discs, if there is one.
pub fn games() -> Vec<Game> {
    let (wait, sent) = (journal("unlocks.jsonl"), journal("confirmed.jsonl"));
    let mut v: Vec<Game> = Vec::new();
    let mut names: HashMap<PathBuf, HashMap<String, String>> = HashMap::new();
    for e in std::fs::read_dir(root().join("cache/games")).into_iter().flatten().flatten() {
        let Some(mut g) = read_one(&e.path(), &wait, &sent) else { continue };
        if let Some(r) = &g.rom {
            // the name the launcher shows
            let dir = r.parent().unwrap_or(r).to_path_buf();
            let m = names.entry(dir.clone()).or_insert_with(|| roms::names(&dir));
            if let Some(n) = m.get(&*r.file_name().unwrap_or_default().to_string_lossy()) {
                g.title = n.clone();
            }
        }
        if g.title.is_empty() {
            g.title = "Без названия".into();
        }
        match v.iter_mut().find(|x| x.session == g.session) {
            Some(x) => {
                let list = |g: &Game| g.rom.as_ref().is_some_and(|r| r.extension().is_some_and(|e| e.eq_ignore_ascii_case("m3u")));
                let (mut keep, other) = if list(&g) || x.rom.is_none() { (g, std::mem::take(x)) } else { (std::mem::take(x), g) };
                if other.got() > keep.got() && other.awards.len() == keep.awards.len() {
                    keep.awards = other.awards;
                }
                *x = keep;
            }
            None => v.push(g),
        }
    }
    v.sort_by(|a, b| natural(&a.title, &b.title));
    v
}
