//! "Игровое время": how much and what was played. A one game, there X deletes its record and A starts it.
use kit::*;
use roms::time::{self, Played};
use std::path::PathBuf;

struct Row {
    p: Played,
    name: String,
    console: String,
    path: PathBuf,
}
struct Time {
    rows: Option<Vec<Row>>, // None: no database
    week: [u64; 7],         // the last seven days, today is the last
    today: usize,           // 0: Monday
    l: List,
    one: bool,
    ask: Option<Menu>,
    load: Loader,
}
fn day(t: i64) -> i64 {
    let d = local(t);
    // days that do not mind the change of a zone or of summer time: from the date itself
    let (y, m) = (d.year as i64 + 1900 - (d.mon < 2) as i64, (d.mon as i64 + 10) % 12);
    365 * y + y / 4 - y / 100 + y / 400 + (m * 306 + 5) / 10 + d.mday as i64
}
/// Seconds of each of the last seven days; what went past midnight belongs to the next day.
fn week(runs: &[(i64, u64)], now: i64, day: &dyn Fn(i64) -> i64) -> [u64; 7] {
    let (mut w, today) = ([0; 7], day(now));
    for &(from, sec) in runs {
        let end = from.saturating_add(sec.min(7 * 86400) as i64);
        let mut a = from;
        while a < end {
            let b = end.min(a + 60);
            let ago = today - day(a);
            if (0..7).contains(&ago) {
                w[6 - ago as usize] += (b - a) as u64;
            }
            a = b;
        }
    }
    w
}
impl Time {
    fn new(_g: &mut G) -> Time {
        let now = unix(std::time::SystemTime::now());
        let mut t = Time { rows: None, week: [0; 7], today: (local(now).wday as usize + 6) % 7, l: List::default(), one: false, ask: None, load: Loader::new() };
        t.read();
        t
    }
    fn read(&mut self) {
        let now = unix(std::time::SystemTime::now());
        self.week = week(&time::since(now - 9 * 86400), now, &day);
        let sets = roms::arcade();
        let mut maps = std::collections::HashMap::new();
        self.rows = time::played().map(|v| {
            v.into_iter()
                .map(|p| {
                    let path = roms::roms().join(&p.file);
                    let top = p.file.split('/').next().unwrap_or("");
                    let (console, tag) = roms::console(top);
                    let dir = path.parent().unwrap_or(&path).to_path_buf();
                    let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let stem = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                    let map = maps.entry(dir.clone()).or_insert_with(|| roms::names(&dir));
                    let set = if roms::is_arcade(&tag) { sets.get(&stem).cloned() } else { None };
                    let name = map.get(&file).map(|n| n.trim_start_matches('.').to_string()).or(set);
                    let name = name.unwrap_or_else(|| roms::plain(if p.name.is_empty() { &stem } else { &p.name }));
                    Row { p, name, console, path }
                })
                .collect()
        });
    }
    fn len(&self) -> usize {
        self.rows.as_ref().map_or(0, Vec::len)
    }
}
impl App for Time {
    fn key(&mut self, g: &mut G, k: K) {
        let n = self.len();
        if let Some(m) = &mut self.ask {
            match m.key(k) {
                Some(Some(1)) => {
                    self.ask = None;
                    let id = self.rows.as_ref().map_or(0, |r| r[self.l.at].p.id);
                    let ok = time::forget(id);
                    self.read();
                    self.l.at = self.l.at.min(self.len().saturating_sub(1));
                    if !ok || self.rows.iter().flatten().any(|r| r.p.id == id) {
                        self.ask = Some(Menu::new("Запись не удалилась: карта защищена от записи", &["Понятно"]));
                    } else {
                        self.one = false;
                    }
                }
                Some(_) => self.ask = None,
                None => {}
            }
            return;
        }
        match k {
            K::B if self.one => self.one = false,
            K::B | K::Menu => g.quit = true,
            K::Up => self.l.go(-1, n),
            K::Down => self.l.go(1, n),
            K::Left | K::L1 if self.one => self.l.go(-1, n),
            K::Right | K::R1 if self.one => self.l.go(1, n),
            K::Left | K::L1 => self.l.go(-7, n),
            K::Right | K::R1 => self.l.go(7, n),
            K::A if n == 0 => {}
            K::A if !self.one => self.one = true,
            K::A => {
                let p = self.rows.as_ref().unwrap()[self.l.at].path.clone();
                roms::start(g, &p);
            }
            K::X if self.one => {
                let r = &self.rows.as_ref().unwrap()[self.l.at];
                self.ask = Some(Menu::new(format!("Удалить {}? Игра и сохранения останутся.", hours(r.p.sec)), &["Нет", "Да, удалить"]));
            }
            _ => {}
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        self.load.poll()
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let t = g.t;
        let n = self.len();
        let Some(rows) = self.rows.as_ref().filter(|r| !r.is_empty()) else {
            g.head("Игровое время", "");
            g.empty("Пока пусто", "Поиграйте во что-нибудь, и здесь появится время. Приставка считает его сама.");
            g.foot(&[("b", "Выйти")], &[]);
            return;
        };
        if self.one {
            let r = &rows[self.l.at];
            g.head("Игровое время", &format!("{} из{NB}{n}", self.l.at + 1));
            let y = g.title(&[60, 52, 44, 38], &r.name, 30., 196., 470., 4, t.tx);
            let mut y = y + 14.;
            if !r.console.is_empty() {
                g.fit(24, &r.console, 30., y + 14., 470., t.so, Al::L);
                y += 44.;
            }
            y += 22.;
            g.text(38, &hours(r.p.sec), 30., y + 18., t.tx, Al::L);
            y += 58.;
            let one = r.p.sec / r.p.times.max(1);
            let times = count(r.p.times, "запуск", "запуска", "запусков");
            let line = if r.p.times > 1 { format!("{times}, в{NB}среднем по{NB}{}", hours(one)) } else { times };
            g.fit(24, &line, 30., y + 12., 470., t.mu, Al::L);
            if r.p.last > 1_500_000_000 {
                let w = when(r.p.last);
                let w = w.split(',').next().unwrap_or("").replace("Сегодня", "сегодня").replace("Вчера", "вчера");
                g.fit(24, &format!("Последний раз {w}"), 30., y + 46., 470., t.mu, Al::L);
            }
            if let Some(c) = roms::cover(&r.path) {
                if let Some(Some(i)) = self.load.get(&c, 420, 470, Fit::Zoom) {
                    g.poster(&i, 540, 150, 440, 470);
                }
            }
            let there = r.path.exists();
            if there {
                g.foot(&[("b", "Назад")], &[("dpad_leftright", "Листать"), ("x", "Удалить запись"), ("a", "Играть")]);
            } else {
                g.fit(24, "Игры больше нет на карте", 30., y + 92., 470., t.so, Al::L);
                g.foot(&[("b", "Назад")], &[("dpad_leftright", "Листать"), ("x", "Удалить запись")]);
            }
        } else {
            g.head("Игровое время", "");
            let all: u64 = rows.iter().map(|r| r.p.sec).sum();
            g.title(&[76, 64, 54], &hours(all), 48., 112., 410., 1, t.tx);
            g.text(28, &format!("за{NB}всё время"), 48., 226., t.mu, Al::L);
            let most = *self.week.iter().max().unwrap();
            for (i, s) in self.week.iter().enumerate() {
                let (x, h) = (48. + 54. * i as f32, (164. * *s as f32 / most.max(1800) as f32).max(4.));
                let on = i == 6;
                g.round(x, 502. - h, 34., h, h.min(14.) / 2., if on { t.ac } else { t.ln });
                g.text(20, ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"][(self.today + 1 + i) % 7], x + 17., 524., if on { t.tx } else { t.so }, Al::C);
            }
            let w: u64 = self.week.iter().sum();
            let line = if w == 0 { "За неделю ни разу не играли".to_string() } else { format!("За{NB}неделю {}", hours(w)) };
            g.text(24, &line, 48., 583., t.mu, Al::L);
            let rows: Vec<(String, String)> = rows.iter().map(|r| (r.name.clone(), hours(r.p.sec))).collect();
            g.rows(490., 104., 500., 72., 8, &mut self.l, n, true, &mut |i| rows[i].clone());
            g.foot(&[("b", "Выйти")], &[("a", "Подробнее")]);
        }
        if let Some(m) = &self.ask {
            g.menu(m);
        }
    }
}
app!(Time::new);

#[cfg(test)]
mod tests {
    #[test]
    fn a_night_is_two_days() {
        let d = |t: i64| t / 86400;
        let now = 100 * 86400 + 3600;
        // half an hour before midnight and an hour after it, a game a week ago, one eight days ago
        let w = super::week(&[(100 * 86400 - 1800, 5400), (94 * 86400, 60), (92 * 86400, 600), (now + 9999999, 60)], now, &d);
        assert_eq!(w, [60, 0, 0, 0, 0, 1800, 3600]);
    }
    #[test]
    fn days_follow_each_other() {
        let t = 1_700_000_000;
        for i in 0..800 {
            assert_eq!(super::day(t + (i + 1) * 86400) - super::day(t + i * 86400), 1);
        }
    }
}
