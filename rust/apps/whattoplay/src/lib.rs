//! "Во что поиграть": one game after another, its picture on the whole screen. X another one,
//! Y only those never played, A starts it.
use kit::*;
use roms::Game;
use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

struct What {
    all: Vec<Game>,
    played: HashMap<String, u64>, // file under Roms: seconds
    bag: Vec<usize>,              // still to be shown: nothing comes twice until all have been
    past: Vec<usize>,             // LEFT goes back
    at: Option<usize>,
    fresh: bool,
    seed: u64,
    load: Loader,
}
/// All shuffled; those in `later` (the games of the last days) go to the end.
fn shuffle(mut v: Vec<usize>, seed: &mut u64, later: &dyn Fn(usize) -> bool) -> Vec<usize> {
    for i in (1..v.len()).rev() {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        v.swap(i, (*seed % (i as u64 + 1)) as usize);
    }
    // taken from the end
    v.sort_by_key(|i| !later(*i));
    v
}
impl What {
    fn new(_g: &mut G) -> What {
        let played = roms::time::played().unwrap_or_default().into_iter().map(|p| (p.file, p.sec)).collect();
        let seed = std::env::var("NX_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or_else(|| SystemTime::now().duration_since(UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64)) | 1;
        let mut w = What { all: roms::all(), played, bag: vec![], past: vec![], at: None, fresh: false, seed, load: Loader::new() };
        w.next();
        w
    }
    fn sec(&self, i: usize) -> u64 {
        self.played.get(&self.all[i].rel()).copied().unwrap_or(0)
    }
    fn next(&mut self) {
        if self.bag.is_empty() {
            let v = (0..self.all.len()).filter(|i| !self.fresh || self.sec(*i) == 0).collect();
            let last: Vec<_> = roms::recent().into_iter().take(6).collect();
            let (all, at) = (&self.all, self.at);
            self.bag = shuffle(v, &mut self.seed, &|i| Some(i) == at || last.contains(&all[i].path));
        }
        if let Some(i) = self.bag.pop() {
            self.past.extend(self.at);
            self.at = Some(i);
        } else {
            self.at = None;
        }
    }
}
impl App for What {
    fn key(&mut self, g: &mut G, k: K) {
        match k {
            K::B | K::Menu => g.quit = true,
            K::X | K::Right | K::R1 => self.next(),
            K::Left | K::L1 => {
                if let Some(p) = self.past.pop() {
                    self.bag.extend(self.at);
                    self.at = Some(p);
                }
            }
            K::Y => {
                self.fresh = !self.fresh;
                self.bag.clear();
                self.past.clear();
                if self.at.is_none_or(|i| self.fresh && self.sec(i) > 0) {
                    self.at = None;
                    self.next();
                }
            }
            K::A => {
                if let Some(i) = self.at {
                    let p = self.all[i].path.clone();
                    roms::start(g, &p);
                }
            }
            _ => {}
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        self.load.poll()
    }
    fn draw(&mut self, g: &mut G) {
        let y_key = ("y", if self.fresh { "Все игры" } else { "Только неигранные" });
        let Some(i) = self.at else {
            g.glow();
            g.head("Во что поиграть?", "");
            if self.all.is_empty() {
                g.empty("Игр пока нет", "Положите их на карту в папку Roms и откройте программу снова.");
                g.foot(&[("b", "Выйти")], &[]);
            } else {
                g.empty("Вы сыграли во всё", "Неигранных игр на карте не осталось.");
                g.foot(&[("b", "Выйти")], &[y_key]);
            }
            return;
        };
        let game = self.all[i].clone();
        let sec = self.sec(i);
        let shot = roms::art(&game.path, "screenshot").and_then(|p| self.load.get(&p, W, H, Fit::Cover).flatten());
        let cover = if roms::art(&game.path, "screenshot").is_some() { None } else { roms::cover(&game.path) };
        let line = match sec {
            0 => format!("{}. Вы{NB}в{NB}неё ещё не{NB}играли.", game.console),
            s => format!("{}. Вы{NB}играли {}.", game.console, hours(s)),
        };
        // the next one is read ahead
        if let Some(p) = self.bag.last().and_then(|n| roms::art(&self.all[*n].path, "screenshot")) {
            if shot.is_some() {
                self.load.get(&p, W, H, Fit::Cover);
            }
        }
        let keys = [y_key, ("x", "Другая"), ("a", "Играть")];
        if let Some(s) = shot {
            g.dark(|g| {
                g.img(&s, 0, 0);
                let p = rr(0., 0., 1024., 768., 0.).unwrap();
                let v = [(0., C(0, 0.92)), (0.09, C(0, 0.55)), (0.2, C(0, 0.)), (0.35, C(0, 0.)), (0.78, C(0, 0.93)), (1., C(0, 0.96))];
                g.fill(&p, G::linear((0., 0.), (0., 768.), &v));
                let t = g.t;
                g.head("Во что поиграть?", if self.fresh { "Неигранные" } else { "" });
                // from the bottom up: a long name takes two lines
                let n = if g.width(68, &game.name) > 860. { 2. } else { 1. };
                let y = g.title(&[68, 60, 52], &game.name, 48., 560. - 76. * n, 870., 2, t.tx);
                g.fit(28, &line, 48., y + 30., 900., t.tx, Al::L);
                g.foot(&[("b", "Выйти")], &keys);
            });
        } else {
            g.glow();
            let t = g.t;
            g.head("Во что поиграть?", if self.fresh { "Неигранные" } else { "" });
            let pic = cover.and_then(|c| self.load.get(&c, 420, 470, Fit::Zoom).flatten());
            let y = g.title(&[60, 52, 44, 38], &game.name, 48., 226., if pic.is_some() { 460. } else { 860. }, 4, t.tx);
            g.para(28, 0., &line, 48., y + 14., 440., 40., 3, t.mu);
            if let Some(p) = pic {
                g.poster(&p, 540, 150, 440, 470);
            }
            g.foot(&[("b", "Выйти")], &keys);
        }
    }
}
app!(What::new);

#[cfg(test)]
mod tests {
    #[test]
    fn all_once_recent_last() {
        let mut s = 99;
        let v = super::shuffle((0..50).collect(), &mut s, &|i| i < 6);
        let mut w = v.clone();
        w.sort();
        assert_eq!(w, (0..50).collect::<Vec<_>>());
        assert!(v[..6].iter().all(|i| *i < 6)); // the end of the vector goes first
        assert_ne!(v[6..], (6..50).collect::<Vec<_>>()[..]);
        assert!(super::shuffle(vec![], &mut s, &|_| false).is_empty());
    }
}
