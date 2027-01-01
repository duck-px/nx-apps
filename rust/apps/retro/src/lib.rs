//! "Ретро достижения": the awards of RetroAchievements for the games on the card, the login, sending the ones
//! earned without the network, fetching the lists for playing without it, and the settings.
mod data;
mod net;
use data::Game;
use kit::*;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{channel, Receiver};

enum View {
    Games,
    Awards(List),
    Consoles(List),
    Settings(List),
}
#[derive(Clone, Copy, PartialEq)]
enum Job {
    Login,
    Sync,
    Load,
}
enum Msg {
    Games(Vec<Game>, usize),
    Consoles(Vec<net::Console>),
    End(Result<String, (String, String)>), // a word for the toast, or what is wrong and what to do
}
#[derive(Clone, Copy)]
enum Ask {
    Logout,
    Erase,
}
struct Retro {
    user: Option<String>,
    games: Option<Vec<Game>>,
    waiting: usize,
    at: usize,
    view: View,
    consoles: Option<Vec<net::Console>>,
    job: Option<Job>,
    shown: (String, String, i32, i32),
    rx: Vec<Receiver<Msg>>,
    ask: Option<(Menu, Ask)>,
    wrong: Option<(String, String)>,
    toast: String,
    load: Loader,
}

/// "Done\n3 fetched, 12 already cached, 2 not in RA, 1 failed"
fn loaded(t: &str) -> Result<String, (String, String)> {
    let (head, body) = t.split_once('\n').unwrap_or((t, ""));
    let err = |a: &str, b: &str| Err((a.to_string(), b.to_string()));
    match head {
        "No network connection" => return err("Нет сети", "Подключитесь к Wi-Fi: Настройки, затем «Сеть»."),
        "No roms found" => return err("Игр для наград нет", "Положите игры на карту. Награды есть для большинства консолей до PlayStation 2 и для аркад."),
        "Login check failed" | "Not authenticated" => return err("Вход не подтвердился", "Войдите в учётную запись ещё раз."),
        _ => {}
    }
    let n: Vec<u64> = body.split(", ").map(|w| w.split(' ').next().and_then(|n| n.parse().ok()).unwrap_or(0)).collect();
    let n = |i: usize| n.get(i).copied().unwrap_or(0);
    let mut s = match (n(0), n(1)) {
        (0, 0) => "Наград не нашлось".to_string(),
        (0, _) => "Всё уже скачано".to_string(),
        (a, _) => format!("Скачано: {}", count(a, "игра", "игры", "игр")),
    };
    if n(3) > 0 {
        s += &format!(", не{NB}прочитано: {}", n(3));
    }
    if head == "Cancelled" {
        s = format!("Остановлено. {s}");
    }
    Ok(s)
}
fn synced((code, [sent, left, news]): (i32, [i32; 3])) -> Result<String, (String, String)> {
    match code {
        1 => Err(("Нет сети".into(), "Подключитесь к Wi-Fi: Настройки, затем «Сеть». Награды подождут на карте.".into())),
        2 => Err(("Сервер не ответил".into(), format!("Полученные награды остались на{NB}карте. Попробуйте позже или{NB}войдите заново."))),
        _ if left > 0 => Ok(format!("Отправлено: {sent}, ждут: {left}")),
        _ if sent > 0 => Ok(format!("Отправлено: {}", count(sent as u64, "награда", "награды", "наград"))),
        _ if news > 0 => Ok(format!("Обновлено: {}", count(news as u64, "игра", "игры", "игр"))),
        _ => Ok("Всё на месте".into()),
    }
}

const ORDER: [&str; 11] = [
    "сначала полученные", "как на сайте", "как на сайте, с конца", "сначала частые", "сначала редкие", "сначала дорогие",
    "сначала дешёвые", "по алфавиту", "по алфавиту с конца", "по виду", "по виду с конца",
];
const SETTINGS: [&str; 7] = [
    "Достижения в играх", "Сообщения о наградах", "Сколько видно сообщение", "Сколько виден прогресс", "Порядок в меню игры",
    "Выйти из учётной записи", "Стереть всё скачанное",
];
/// The lowest and the highest value of a setting.
const RANGE: [(i32, i32); 5] = [(0, 1), (0, 1), (1, 5), (0, 5), (0, 10)];

impl Retro {
    fn new(_g: &mut G) -> Retro {
        net::start();
        let mut r = Retro {
            user: net::user(),
            games: None,
            waiting: 0,
            at: usize::MAX,
            view: View::Games,
            consoles: None,
            job: None,
            shown: Default::default(),
            rx: vec![],
            ask: None,
            wrong: None,
            toast: String::new(),
            load: Loader::new(),
        };
        r.read();
        r
    }
    fn spawn(&mut self, f: impl FnOnce() -> Msg + Send + 'static) {
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(f());
        });
        self.rx.push(rx);
    }
    fn read(&mut self) {
        self.spawn(|| Msg::Games(data::games(), data::waiting()));
    }
    fn begin(&mut self, job: Job, f: impl FnOnce() -> Result<String, (String, String)> + Send + 'static) {
        net::STOP.store(false, Relaxed);
        self.job = Some(job);
        self.shown = Default::default();
        *net::NOW.lock().unwrap() = Default::default();
        stay_awake(true);
        self.spawn(move || Msg::End(f()));
    }
    fn login(&mut self) {
        let Some(u) = keyboard("Имя на retroachievements.org", "").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else { return };
        let Some(p) = keyboard("Пароль", "").filter(|s| !s.is_empty()) else { return };
        self.begin(Job::Login, move || match net::login(&u, &p) {
            0 => Ok(format!("Вы вошли, {u}")),
            1 => Err(("Имя или пароль не подошли".into(), "Проверьте большие и маленькие буквы. Нужны те же имя и пароль, что на сайте retroachievements.org.".into())),
            _ => Err(("Сервер не ответил".into(), "Проверьте Wi-Fi и попробуйте ещё раз.".into())),
        });
    }
    fn sync(&mut self) {
        self.begin(Job::Sync, || synced(net::sync()));
    }
    fn download(&mut self, folder: Option<String>) {
        self.begin(Job::Load, move || loaded(&net::download(folder.as_deref())));
    }
    fn list_consoles(&mut self) {
        self.consoles = None;
        self.view = View::Consoles(List::default());
        self.spawn(|| Msg::Consoles(net::consoles()));
    }
    fn change(&mut self, at: usize, by: i32) {
        match at {
            0..=4 => {
                let (lo, hi) = RANGE[at];
                let n = hi - lo + 1;
                net::set(at as i32, lo + (net::get(at as i32) - lo + by).rem_euclid(n));
            }
            5 => self.ask = Some((Menu::new("Выйти из учётной записи?", &["Нет", "Да, выйти"]), Ask::Logout)),
            _ => self.ask = Some((Menu::new("Стереть списки наград и полученное без сети?", &["Нет", "Да, стереть"]), Ask::Erase)),
        }
    }
    fn value(&self, at: usize) -> String {
        let v = net::get(at as i32);
        let on = |v: i32| if v != 0 { "включены" } else { "выключены" };
        match at {
            0 | 1 => on(v).into(),
            3 if v == 0 => "не показывать".into(),
            2 | 3 => count(v.max(0) as u64, "секунда", "секунды", "секунд"),
            _ => ORDER.get(v as usize).unwrap_or(&"").to_string(),
        }
    }
}
/// The firmware's words for what it does now.
fn doing(w: &str) -> &'static str {
    match w {
        "Caching login" => "Проверяю вход",
        "Unpacking" => "Распаковываю",
        "Hashing" => "Узнаю игру",
        "Fetching achievement data" => "Скачиваю награды",
        "Downloading badges" => "Скачиваю значки",
        "send" => "Отправляю награды",
        _ => "Проверяю",
    }
}
/// "Comix Zone - badge 8/70 (3/40)": the name, 3 and 40.
fn detail(d: &str) -> (&str, Option<(i32, i32)>) {
    let (n, of) = match d.rsplit_once(" (") {
        Some((n, of)) => (n, of.trim_end_matches(')').split_once('/').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))),
        None => (d, None),
    };
    (n.rsplit_once(" - badge ").map_or(n, |n| n.0), of)
}

impl App for Retro {
    fn key(&mut self, g: &mut G, k: K) {
        self.toast.clear();
        if self.job.is_some() {
            if matches!(k, K::B | K::Menu) {
                net::STOP.store(true, Relaxed); // the request on its way is finished first
            }
            return;
        }
        if self.wrong.is_some() {
            if matches!(k, K::A | K::B) {
                self.wrong = None;
            }
            return;
        }
        if let Some((m, what)) = &mut self.ask {
            let what = *what;
            if let Some(r) = m.key(k) {
                self.ask = None;
                if r == Some(1) {
                    match what {
                        Ask::Logout => net::logout(),
                        Ask::Erase => net::erase(),
                    }
                    self.user = net::user();
                    self.view = View::Games;
                    self.at = usize::MAX;
                    self.read();
                }
            }
            return;
        }
        if k == K::Menu {
            g.quit = true;
            return;
        }
        let user = self.user.is_some();
        match &mut self.view {
            View::Games => {
                let n = self.games.as_ref().map_or(0, Vec::len);
                match k {
                    K::B => g.quit = true,
                    K::A if !user => self.login(),
                    K::A if n == 0 && self.games.is_some() => self.list_consoles(),
                    K::A if n > 0 => self.view = View::Awards(List::default()),
                    K::Up if n > 0 => self.at = (self.at + n - 1) % n,
                    K::Down if n > 0 => self.at = (self.at + 1) % n,
                    K::L1 | K::Left if n > 0 => self.at = self.at.saturating_sub(5),
                    K::R1 | K::Right if n > 0 => self.at = (self.at + 5).min(n - 1),
                    K::X if user => self.sync(),
                    K::Y if user => self.list_consoles(),
                    K::Start if user => self.view = View::Settings(List::default()),
                    _ => {}
                }
            }
            View::Awards(l) => {
                let Some(x) = self.games.as_ref().and_then(|v| v.get(self.at)) else { return };
                let n = x.awards.len();
                match k {
                    K::B => self.view = View::Games,
                    K::Up => l.go(-1, n),
                    K::Down => l.go(1, n),
                    K::L1 | K::Left => l.go(-6, n),
                    K::R1 | K::Right => l.go(6, n),
                    K::A => {
                        if let Some(r) = x.rom.clone() {
                            roms::start(g, &r);
                        }
                    }
                    _ => {}
                }
            }
            View::Consoles(l) => {
                let n = self.consoles.as_ref().map_or(0, Vec::len);
                match k {
                    K::B => self.view = View::Games,
                    K::Up => l.go(-1, n),
                    K::Down => l.go(1, n),
                    K::L1 | K::Left => l.go(-8, n),
                    K::R1 | K::Right => l.go(8, n),
                    K::A if n > 0 => {
                        let f = self.consoles.as_ref().unwrap()[l.at].folder.clone();
                        self.download(Some(f));
                    }
                    K::X if n > 1 => self.download(None),
                    _ => {}
                }
            }
            View::Settings(l) => {
                let at = l.at;
                match k {
                    K::B => self.view = View::Games,
                    K::Up => l.go(-1, SETTINGS.len()),
                    K::Down => l.go(1, SETTINGS.len()),
                    K::A => self.change(at, 1),
                    K::Right if at < 5 => self.change(at, 1),
                    K::Left if at < 5 => self.change(at, -1),
                    _ => {}
                }
            }
        }
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let mut new = self.load.poll();
        let mut got = vec![];
        self.rx.retain(|r| match r.try_recv() {
            Ok(m) => {
                got.push(m); // one message each
                false
            }
            Err(e) => e == std::sync::mpsc::TryRecvError::Empty,
        });
        for m in got {
            new = true;
            match m {
                Msg::Games(v, w) => {
                    if self.at >= v.len() {
                        // where the last award was
                        self.at = (0..v.len()).max_by_key(|i| v[*i].last().and_then(|a| a.when)).unwrap_or(0);
                    }
                    (self.games, self.waiting) = (Some(v), w);
                }
                Msg::Consoles(v) => self.consoles = Some(v),
                Msg::End(r) => {
                    stay_awake(false);
                    let job = self.job.take();
                    self.user = net::user();
                    match r {
                        Ok(t) => self.toast = t,
                        Err(e) => self.wrong = Some(e),
                    }
                    self.read();
                    if job == Some(Job::Load) && matches!(self.view, View::Consoles(_)) {
                        self.spawn(|| Msg::Consoles(net::consoles()));
                    }
                }
            }
        }
        if self.job.is_some() {
            let now = net::NOW.lock().unwrap().clone();
            if now != self.shown {
                self.shown = now;
                new = true;
            }
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let t = g.t;
        const NAME: &str = "Ретро достижения";
        if let Some(job) = self.job {
            g.head(NAME, "");
            let (what, d, done, all) = &self.shown;
            let (name, of) = detail(d);
            let of = if job == Job::Sync && *all > 0 { Some((*done, *all)) } else { of };
            let big = of.map_or(if job == Job::Login { "Вхожу…".into() } else { "Минуту…".to_string() }, |(a, b)| format!("{a} из{NB}{b}"));
            let y = g.title(&[60], &big, 48., 226., 900., 1, t.tx);
            let stop = net::stopped();
            let line = if stop { "Останавливаю…" } else if what.is_empty() { "" } else { doing(what) };
            let y = g.para(28, 0., line, 48., y + 16., 900., 40., 1, t.mu);
            if job == Job::Load {
                g.fit(28, name, 48., y + 26., 900., t.so, Al::L);
            }
            if let Some((a, b)) = of {
                g.bar(48., 440., 560., a as f32 / b.max(1) as f32);
            }
            return g.foot(&[("b", "Остановить")], &[]);
        }
        if let Some((a, b)) = &self.wrong {
            g.head(NAME, "");
            g.empty(a, b);
            return g.foot(&[], &[("a", "Понятно")]);
        }
        match &mut self.view {
            View::Games if self.user.is_none() => {
                g.head(NAME, "");
                let y = g.title(&[60], &format!("Награды за{NB}старые игры"), 48., 226., 500., 3, t.tx);
                g.para(28, 0., "Нужна бесплатная учётная запись retroachievements.org.", 48., y + 16., 480., 40., 3, t.mu);
                cup(g, 600., 190., t.tx);
                g.foot(&[("b", "Выйти")], &[("a", "Войти")]);
            }
            View::Games => match &self.games {
                None => {
                    g.head(NAME, "");
                    g.empty("Собираю награды…", "");
                }
                Some(v) if v.is_empty() => {
                    g.head(NAME, "");
                    g.empty("Наград пока нет", "Скачайте список для своих игр. Потом его видно и\u{a0}без сети, и\u{a0}награды тоже засчитаются.");
                    g.foot(&[("b", "Выйти")], &[("start", "Настройки"), ("a", "Скачать")]);
                }
                Some(v) => {
                    let (got, all) = v.iter().fold((0, 0), |s, g| (s.0 + g.got(), s.1 + g.awards.len()));
                    g.head("Достижения", &format!("{got} из{NB}{all}"));
                    let x = &v[self.at];
                    let meta = x.last().map_or(String::new(), |a| {
                        let d = when(a.when.unwrap_or(0));
                        format!("{}: «{}»", d.split(',').next().unwrap_or(""), a.title)
                    });
                    g.names(self.at, v.len(), &|i| v[i].title.clone(), &format!("{} из{NB}{}", x.got(), x.awards.len()), &meta, 480.);
                    let cover = x.rom.as_ref().and_then(|r| roms::cover(r));
                    let pic = cover.and_then(|p| self.load.get(&p, 420, 440, Fit::Zoom)).flatten();
                    let mut b = (580, 150, 334, 440);
                    match pic {
                        Some(i) => b = g.poster(&i, 560, 140, 420, 440),
                        None => cup(g, 610., 200., rgb(if g.light { 0xD0D0D6 } else { 0x3A3A3C })),
                    }
                    g.bar(b.0 as f32, (b.1 + b.3) as f32 + 34., b.2 as f32, x.got() as f32 / x.awards.len().max(1) as f32);
                    let send = if self.waiting > 0 { format!("Отправить {}", self.waiting) } else { "Обновить".into() };
                    g.foot(&[("b", "Выйти")], &[("start", "Настройки"), ("y", "Скачать"), ("x", &send), ("a", "Открыть")]);
                }
            },
            View::Awards(l) => {
                let Some(x) = self.games.as_ref().and_then(|v| v.get(self.at)) else { return };
                let pts: u32 = x.awards.iter().filter(|a| a.when.is_some()).map(|a| a.points).sum();
                g.head(&x.title, &format!("{} из{NB}{}, {}", x.got(), x.awards.len(), count(pts as u64, "очко", "очка", "очков")));
                let top = l.window(6, x.awards.len());
                for (i, a) in x.awards.iter().enumerate().skip(top).take(6) {
                    let cy = 96. + 76. * (i - top) as f32 + 38.;
                    let (cur, got) = (i == l.at, a.when.is_some());
                    match self.load.get(&x.badge(a), 56, 56, Fit::Cover).flatten() {
                        Some(p) => g.img_a(&p, 52, cy as i32 - 28, 10., if got || cur { 1. } else { 0.55 }),
                        None => medal(g, 80., cy, got),
                    }
                    g.fit(28, &a.title, 130., cy, 680., if cur { t.tx } else if got { t.mu } else { t.so }, Al::L);
                    g.text(24, &count(a.points as u64, "очко", "очка", "очков"), 976., cy, if cur { t.ac } else { t.so }, Al::R);
                    if cur {
                        g.mark(28., cy, t.ac);
                    }
                }
                let a = &x.awards[l.at];
                let y = g.para(26, 0., &a.text, 48., 574., 928., 34., 2, t.tx);
                let mut s = match (a.when, a.waiting) {
                    (Some(w), true) => format!("{}, ждёт отправки", when(w)),
                    (Some(w), false) => when(w),
                    _ => "Ещё не получена".into(),
                };
                if a.rarity > 0. {
                    s += &format!(". Есть у{NB}{}{NB}% игроков", if a.rarity < 1. { "менее\u{a0}1".into() } else { (a.rarity.round() as i32).to_string() });
                }
                g.text(24, &s, 48., y + 18., t.so, Al::L);
                g.foot(&[("b", "Назад")], if x.rom.is_some() { &[("a", "Играть")] } else { &[] });
            }
            View::Consoles(l) => {
                g.head("Скачать для игры без\u{a0}сети", "");
                match &self.consoles {
                    None => g.empty("Считаю игры…", ""),
                    Some(v) if v.is_empty() => {
                        g.empty("Игр для наград нет", "Положите игры на карту в папку Roms.");
                        g.foot(&[("b", "Назад")], &[]);
                    }
                    Some(v) => {
                        g.rows(28., 100., 968., 72., 8, l, v.len(), true, &mut |i| {
                            let c = &v[i];
                            (c.name.clone(), if c.done >= c.all { "готово".into() } else { format!("{} из{NB}{}", c.done, c.all) })
                        });
                        let mut k = vec![("a", "Скачать")];
                        if v.len() > 1 {
                            k.insert(0, ("x", "Для всех"));
                        }
                        g.foot(&[("b", "Назад")], &k);
                    }
                }
            }
            View::Settings(l) => {
                g.head("Настройки", self.user.as_deref().unwrap_or(""));
                let mut c = l.clone();
                let v: Vec<String> = (0..SETTINGS.len()).map(|i| if i < 5 { self.value(i) } else { String::new() }).collect();
                g.rows(28., 100., 968., 72., 8, &mut c, SETTINGS.len(), true, &mut |i| (SETTINGS[i].into(), v[i].clone()));
                g.foot(&[("b", "Назад")], &[("a", if c.at < 5 { "Изменить" } else { "Выбрать" })]);
            }
        }
        if !self.toast.is_empty() {
            let s = self.toast.clone();
            g.toast(&s);
        }
        if let Some((m, _)) = &self.ask {
            g.menu(m);
        }
    }
}
/// An award without its picture: a gold coin, or a ring.
fn medal(g: &mut G, x: f32, y: f32, got: bool) {
    if got {
        if let Some(p) = rr(x - 24., y - 24., 48., 48., 24.) {
            g.fill(&p, G::radial((x - 7., y - 9.), 38., &[(0., rgb(0xFFE9A0)), (0.55, rgb(0xF2B84B)), (1., rgb(0xA8741A))]));
        }
    } else {
        let c = g.t.ln;
        g.frame(x - 23., y - 23., 46., 46., 23., 3., c);
    }
}
fn cup(g: &mut G, x: f32, y: f32, c: C) {
    let mut p = tiny_skia::PathBuilder::new();
    p.move_to(x + 90., y + 40.);
    p.line_to(x + 230., y + 40.);
    p.line_to(x + 230., y + 130.);
    p.cubic_to(x + 230., y + 223., x + 90., y + 223., x + 90., y + 130.);
    p.close();
    g.path(&p.finish().unwrap(), c);
    g.rect(x + 145., y + 199., 30., 42., c);
    g.path(&poly(&[(x + 100., y + 240.), (x + 220., y + 240.), (x + 230., y + 276.), (x + 90., y + 276.)]), c);
    for s in [-1., 1.] {
        let q = |a: f32, b: f32| (x + 160. + s * a, y + b);
        let mut p = tiny_skia::PathBuilder::new();
        p.move_to(q(70., 62.).0, q(70., 62.).1);
        p.line_to(q(110., 62.).0, q(110., 62.).1);
        p.line_to(q(110., 92.).0, q(110., 92.).1);
        let (a, b, e) = (q(110., 118.), q(89., 140.), q(62., 140.));
        p.cubic_to(a.0, a.1, b.0, b.1, e.0, e.1);
        g.stroke(&p.finish().unwrap(), 16., c);
    }
}
app!(Retro::new);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words_of_the_firmware() {
        assert_eq!(detail("Comix Zone - badge 8/70 (3/40)"), ("Comix Zone", Some((3, 40))));
        assert_eq!(detail("Sonic (USA) (1/2)"), ("Sonic (USA)", Some((1, 2))));
        assert_eq!(loaded("Done\n3 fetched, 12 already cached, 2 not in RA, 1 failed").unwrap(), "Скачано: 3\u{a0}игры, не\u{a0}прочитано: 1");
        assert!(loaded("No network connection\nConnect to WiFi and try again.").is_err());
    }
    #[test]
    fn games_of_the_cache() {
        let d = std::env::temp_dir().join("nx-ra-test");
        let _ = std::fs::remove_dir_all(&d);
        let ra = d.join(".userdata/shared/.ra");
        let put = |p: std::path::PathBuf, s: &str| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        };
        let sets = r#"{"Success":true,"GameId":7,"Title":"FF7","RichPresenceGameId":7,"Sets":[{"Achievements":[
            {"ID":1,"Title":"One [m]","Description":"d","Flags":3,"Points":5,"BadgeName":"b1","Rarity":12.4},
            {"ID":2,"Title":"Two","Description":"d","Flags":3,"Points":10,"BadgeName":"b2"},
            {"ID":3,"Title":"Three","Description":"d","Flags":3,"Points":10,"BadgeName":"b3"},
            {"ID":4,"Title":"Draft","Description":"d","Flags":5,"Points":10,"BadgeName":"b4"},
            {"ID":101000001,"Title":"Warning","Description":"d","Flags":3,"Points":0,"BadgeName":"0"}]}]}"#;
        for (h, rom) in [("aaa", "Roms/P (PS)/FF7 (Disc 1).chd"), ("bbb", "Roms/P (PS)/FF7.m3u")] {
            put(ra.join(format!("cache/games/{h}/sets.json")), sets);
            put(ra.join(format!("cache/games/{h}/rom.txt")), rom);
            put(d.join(rom), "x");
        }
        put(d.join("Roms/P (PS)/map.txt"), "FF7.m3u\tФинальная фантазия 7\n");
        put(ra.join("cache/sessions/7.json"), r#"{"Success":true,"Unlocks":[{"ID":1,"When":100},{"ID":101000001,"When":1}],"HardcoreUnlocks":[]}"#);
        put(ra.join("pending/unlocks.jsonl"), "{\"u\":\"me\",\"a\":2,\"m\":\"aaa\",\"t\":200}\nbroken\n");
        std::env::set_var("NX_CARD", &d);
        let v = data::games();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].title.as_str(), v[0].awards.len(), v[0].got()), ("Финальная фантазия 7", 3, 2));
        assert_eq!(v[0].awards[0].title, "One");
        assert!(v[0].awards[1].waiting && v[0].last().unwrap().title == "Two");
        assert!(v[0].badge(&v[0].awards[2]).ends_with("Roms/P (PS)/.retroachievements/badges/7/b3_lock.png"));
        assert_eq!(data::waiting(), 1);
    }
}
