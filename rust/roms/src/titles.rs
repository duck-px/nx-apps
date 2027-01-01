//! Finding a game among the names of a base (No-Intro and the like): cheats, pictures.
use crate::norm;

#[derive(Default, Clone)]
pub struct Titles {
    v: Vec<(String, u32)>, // key, number in `names`
    names: Vec<String>,
}
impl Titles {
    /// `name`: without the file's ending.
    pub fn add(&mut self, name: &str) {
        let n = self.names.len() as u32;
        self.names.push(name.into());
        self.v.push((norm(name), n));
        // "Bare Knuckle _ Streets of Rage (World)": found by either name
        if name.contains(" _ ") {
            self.v.extend(name.split('(').next().unwrap_or("").split(" _ ").map(|p| (norm(p), n)));
        }
    }
    pub fn len(&self) -> usize {
        self.names.len()
    }
    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
    /// The same title; of several, the region of the game's own file, else USA or World, else any; never a beta when
    /// there is a release. With no such title: one that only adds a subtitle.
    pub fn find(&self, title: &str, stem: &str) -> Option<&str> {
        let key = norm(title);
        if key.is_empty() {
            return None;
        }
        if let Some(n) = self.names.iter().find(|n| *n == stem) {
            return Some(n);
        }
        let same: Vec<&str> = self.v.iter().filter(|x| x.0 == key).map(|x| self.names[x.1 as usize].as_str()).collect();
        let region = [("USA", "(U)"), ("Europe", "(E)"), ("Japan", "(J)"), ("World", "(W)")];
        let mine = region.iter().find(|(l, s)| stem.contains(&format!("({l}")) || stem.contains(s)).map(|r| r.0);
        let odd = |n: &str| ["(Beta", "(Unknown", "(Proto", "(Demo", "(Sample"].iter().any(|o| n.contains(o));
        let of = |r: &str| same.iter().filter(|n| n.contains(r)).min_by_key(|n| (odd(n), n.len())).copied();
        if let Some(f) = mine.and_then(of).or_else(|| of("USA")).or_else(|| of("World")).or_else(|| of("")) {
            return Some(f);
        }
        // "Double Dragon 3": "Double Dragon 3 - The Sacred Stones", but never another number
        if key.len() < 8 {
            return None;
        }
        let longer = self.v.iter().filter(|x| x.0.starts_with(&key) && !x.0.as_bytes()[key.len()].is_ascii_digit());
        longer.min_by_key(|x| x.0.len()).map(|x| self.names[x.1 as usize].as_str())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds() {
        let mut t = super::Titles::default();
        for n in ["Sonic (Japan)", "Sonic (USA) (Beta)", "Sonic (USA)", "Double Dragon 3 - The Sacred Stones (USA)", "Adventure Island 2 (USA)", "Bare Knuckle _ Streets of Rage (World)"] {
            t.add(n);
        }
        assert_eq!(t.find("Sonic", "Sonic"), Some("Sonic (USA)"));
        assert_eq!(t.find("Sonic (J) [!]", "Sonic (J) [!]"), Some("Sonic (Japan)"));
        assert!(t.find("Double Dragon III", "x").unwrap().starts_with("Double Dragon 3"));
        assert_eq!(t.find("Adventure Island", "x"), None);
        assert!(t.find("Streets of Rage, The", "x").unwrap().starts_with("Bare"));
        assert_eq!(t.find("", ""), None);
    }
}
