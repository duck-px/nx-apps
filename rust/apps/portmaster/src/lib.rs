//! "PortMaster": games of the PC for the console. The catalogue, a page of a game, installing and removing. The work
//! is done by PortMaster's own engine (engine.rs); its usual screen is one menu away.
mod engine;
use engine::*;
use kit::*;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

const GENRES: [(&str, &str); 15] = [
    ("action", "Экшен"),
    ("adventure", "Приключения"),
    ("arcade", "Аркады"),
    ("casino/card", "Карты"),
    ("fps", "Шутеры"),
    ("platformer", "Платформеры"),
    ("puzzle", "Головоломки"),
    ("racing", "Гонки"),
    ("rhythm", "Ритм"),
    ("rpg", "Ролевые"),
    ("simulation", "Симуляторы"),
    ("sports", "Спорт"),
    ("strategy", "Стратегии"),
    ("visual novel", "Новеллы"),
    ("other", "Другое"),
];
#[derive(Clone, PartialEq, Debug)]
enum Show {
    All,
    Ready,
    Mine,
    Genre(usize),
    Find(String),
}
struct Work {
    name: String,
    remove: bool,
    now: Option<(bool, u64, u64)>, // unpacking, done, all
    stop: bool,
}
enum Ask {
    Show(Vec<Show>),
    Remove,
}
struct Ports {
    pak: PathBuf,
    engine: Option<Engine>,
    all: Option<Vec<Port>>,
    show: Show,
    v: Vec<usize>,
    at: usize,
    page: Option<Doc>,
    work: Option<Work>,
    ask: Option<(Menu, Ask)>,
    wrong: Option<(String, String)>,
    offline: bool,
    toast: String,
    load: Loader,
    asked: HashSet<PathBuf>,
    shots: (Sender<PathBuf>, Receiver<PathBuf>),
    rest: u8, // ticks since the cursor stopped
}

fn fits(p: &Port, s: &Show) -> bool {
    match s {
        Show::All => true,
        Show::Ready => p.ready,
        Show::Mine => p.state > 0,
        Show::Genre(i) => p.genres.iter().any(|g| g == GENRES[*i].0),
        Show::Find(q) => fold(&p.title).contains(&fold(q)),
    }
}
fn name_of(s: &Show) -> String {
    match s {
        Show::All => "Все игры".into(),
        Show::Ready => "Запускаются сразу".into(),
        Show::Mine => "Мои игры".into(),
        Show::Genre(i) => GENRES[*i].1.into(),
        Show::Find(q) => format!("«{q}»"),
    }
}
/// "Платформеры, головоломки"
fn genres(p: &Port) -> String {
    let v: Vec<&str> = p.genres.iter().filter_map(|g| GENRES.iter().find(|x| x.0 == g)).map(|x| x.1).take(2).collect();
    v.iter().enumerate().map(|(i, s)| if i == 0 { s.to_string() } else { s.to_lowercase() }).collect::<Vec<_>>().join(", ")
}
fn page(p: &Port) -> Doc {
    // the words of the authors are not marks of ours
    let plain = |s: &str| s.lines().map(|l| l.trim().trim_start_matches(['#', '@', '*']).trim()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
    let mut s = format!("# {}\n{}\n\n", p.title, plain(&p.text));
    if !p.ready {
        s += "# Нужна своя копия игры\n";
        if !p.stores.is_empty() {
            s += &format!("Где взять: {}.\n", p.stores.join(", "));
        }
        s += &format!("Сначала установите игру здесь, потом скопируйте на карту файлы, о которых пишет автор порта. Папка игры: Roms/Ports (PORTS)/.ports/{}\n", p.folder);
        if !p.need.is_empty() {
            s += &format!("\n# Что пишет автор\n{}\n", plain(&p.need));
        }
    }
    Doc::new(&s)
}

impl Ports {
    fn new(_g: &mut G) -> Ports {
        let pak = std::env::var_os("NX_PAK").map(PathBuf::from).or_else(|| std::env::current_dir().ok()).unwrap_or_default();
        let mut p = Ports {
            pak,
            engine: None,
            all: list(),
            show: Show::Ready,
            v: vec![],
            at: 0,
            page: None,
            work: None,
            ask: None,
            wrong: None,
            offline: false,
            toast: String::new(),
            load: Loader::new(),
            asked: HashSet::new(),
            shots: channel(),
            rest: 0,
        };
        p.pick(None);
        if p.v.is_empty() && p.all.is_some() {
            p.show = Show::All;
            p.pick(None);
        }
        p.tell("update");
        p
    }
    /// The engine starts when it is needed.
    fn tell(&mut self, s: &str) -> bool {
        if self.engine.is_none() {
            self.engine = Engine::start(&self.pak);
        }
        self.engine.as_mut().is_some_and(|e| e.tell(s))
    }
    fn port(&self) -> Option<&Port> {
        self.v.get(self.at).and_then(|i| self.all.as_ref()?.get(*i))
    }
    /// Makes the list again; the cursor stays on the game `name`.
    fn pick(&mut self, name: Option<String>) {
        let all = self.all.as_deref().unwrap_or(&[]);
        self.v = (0..all.len()).filter(|i| fits(&all[*i], &self.show)).collect();
        let at = name.and_then(|n| self.v.iter().position(|i| all[*i].name == n));
        self.at = at.unwrap_or(self.at).min(self.v.len().saturating_sub(1));
    }
    fn begin(&mut self, remove: bool) {
        let Some(name) = self.port().map(|p| p.name.clone()) else { return };
        let what = if remove { "remove" } else { "install" };
        if self.tell(&format!("{what} {name}")) {
            stay_awake(true);
            self.work = Some(Work { name, remove, now: None, stop: false });
        } else {
            self.wrong = Some(("PortMaster не отвечает".into(), "Поставьте его заново из Утиной лавки: игры и сохранения останутся.".into()));
        }
    }
    fn play(&mut self, g: &mut G) {
        let Some(p) = self.port() else { return };
        let f = std::fs::read_dir(roms::roms()).into_iter().flatten().flatten().map(|e| e.path()).find(|d| d.to_string_lossy().ends_with("(PORTS)")).map(|d| d.join(&p.script));
        if !f.is_some_and(|f| roms::start(g, &f)) {
            self.toast = "Файл запуска не найден. Установите игру ещё раз".into();
        }
    }
    fn end(&mut self, code: u8, why: &str) {
        let Some(w) = self.work.take() else { return };
        stay_awake(false);
        let title = self.all.iter().flatten().find(|p| p.name == w.name).map_or(w.name.clone(), |p| p.title.clone());
        let ready = self.port().is_none_or(|p| p.ready);
        let why = why.to_lowercase();
        match code {
            0 if w.remove => {
                self.toast = format!("{title}: удалено");
                self.page = None;
            }
            0 if ready => self.toast = format!("{title}: готово, можно играть"),
            0 => {
                self.toast = "Установлено. Осталось скопировать файлы игры".into();
                self.page = self.port().map(page);
            }
            1 => self.wrong = Some(("Не скачался движок игры".into(), "Сама игра уже на карте, но без него не запустится. Установите её ещё раз.".into())),
            3 => self.toast = "Отменено".into(),
            _ if why.contains("no space") => self.wrong = Some(("На карте нет места".into(), format!("Освободите его и{NB}попробуйте ещё раз. Наполовину установленного не{NB}осталось."))),
            _ if w.remove => self.wrong = Some(("Не удалилось".into(), "Проверьте, что карта не защищена от записи.".into())),
            _ => self.wrong = Some(("Не установилось".into(), format!("Проверьте Wi-Fi и{NB}попробуйте ещё раз. Наполовину установленного не{NB}осталось."))),
        }
    }
    fn menu(&mut self) {
        let Some(all) = &self.all else { return };
        let n = |s: &Show| all.iter().filter(|p| fits(p, s)).count();
        let mut v = vec![Show::All, Show::Mine, Show::Ready];
        v.extend((0..GENRES.len()).map(Show::Genre));
        v.retain(|s| *s == Show::All || n(s) > 0);
        let mut words: Vec<String> = v.iter().map(|s| format!("{}, {}", name_of(s), n(s))).collect();
        words.push("Обычный экран PortMaster".into());
        let mut m = Menu::new("Показать", &words.iter().map(String::as_str).collect::<Vec<_>>());
        m.at = v.iter().position(|s| *s == self.show).unwrap_or(0);
        self.ask = Some((m, Ask::Show(v)));
    }
    /// To the next or the previous letter.
    fn letter(&mut self, by: isize) {
        let Some(all) = &self.all else { return };
        let of = |i: usize| fold(&all[self.v[i]].title).chars().next().filter(|c| c.is_alphabetic()).unwrap_or('#');
        let n = self.v.len() as isize;
        let mut i = self.at as isize;
        if n == 0 {
            return;
        }
        let c = of(self.at);
        while (0..n).contains(&(i + by)) && of(i as usize) == c {
            i += by;
        }
        // backwards: the first game of that letter
        while by < 0 && i > 0 && of(i as usize - 1) == of(i as usize) {
            i -= 1;
        }
        self.at = i as usize;
    }
    fn a_word(p: &Port) -> &'static str {
        match (p.state, p.ready) {
            (1.., _) => "Играть",
            (_, true) => "Установить",
            _ => "Что нужно",
        }
    }
}

impl App for Ports {
    fn key(&mut self, g: &mut G, k: K) {
        self.toast.clear();
        if let Some(w) = &mut self.work {
            if matches!(k, K::B | K::Menu) && !w.remove && !w.stop {
                w.stop = true;
                self.tell("cancel");
            }
            return;
        }
        if self.wrong.is_some() {
            if matches!(k, K::A | K::B) {
                self.wrong = None;
            }
            return;
        }
        if let Some((m, _)) = &mut self.ask {
            if let Some(r) = m.key(k) {
                let (_, what) = self.ask.take().unwrap();
                match (r, what) {
                    (Some(i), Ask::Show(v)) if i == v.len() => {
                        // launch.sh opens it: themes, updates of PortMaster itself
                        let _ = std::fs::write("/tmp/nx_pugwash", "");
                        g.quit = true;
                    }
                    (Some(i), Ask::Show(v)) => {
                        self.show = v[i].clone();
                        self.at = 0;
                        self.pick(None);
                    }
                    (Some(1), Ask::Remove) => self.begin(true),
                    _ => {}
                }
            }
            return;
        }
        if k == K::Menu {
            g.quit = true;
            return;
        }
        let (state, ready) = self.port().map_or((0, true), |p| (p.state, p.ready));
        if let Some(d) = &mut self.page {
            match k {
                K::B => self.page = None,
                K::A if state == 1 => self.play(g),
                K::A => self.begin(false),
                K::X if state == 2 => self.play(g),
                K::Start if state > 0 => {
                    let t = self.port().map_or("", |p| &p.title);
                    self.ask = Some((Menu::new(format!("Удалить {t} вместе с сохранениями в папке игры?"), &["Нет", "Да, удалить"]), Ask::Remove));
                }
                k => d.key(k),
            }
            return;
        }
        let n = self.v.len();
        match k {
            K::B if matches!(self.show, Show::Find(_)) => {
                let name = self.port().map(|p| p.name.clone());
                self.show = Show::All;
                self.pick(name);
            }
            K::B => g.quit = true,
            K::A if self.all.is_none() && self.offline => {
                self.offline = false;
                self.tell("update");
            }
            K::Up if n > 0 => self.at = (self.at + n - 1) % n,
            K::Down if n > 0 => self.at = (self.at + 1) % n,
            K::Left if n > 0 => self.at = self.at.saturating_sub(5),
            K::Right if n > 0 => self.at = (self.at + 5).min(n - 1),
            K::L1 => self.letter(-1),
            K::R1 => self.letter(1),
            K::X => self.menu(),
            K::Select if self.all.is_some() => {
                if let Some(q) = keyboard("Найти игру", "").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                    self.show = Show::Find(q);
                    self.at = 0;
                    self.pick(None);
                }
            }
            K::Y if n > 0 => self.page = self.port().map(page),
            K::A if n > 0 && state > 0 => self.play(g),
            K::A if n > 0 && ready => self.begin(false),
            K::A if n > 0 => self.page = self.port().map(page),
            _ => {}
        }
        self.rest = 0;
    }
    fn tick(&mut self, _g: &mut G) -> bool {
        let mut new = self.load.poll();
        while let Ok(p) = self.shots.1.try_recv() {
            self.load.forget(&p);
            new = true;
        }
        // a picture is asked for when the cursor stays, not on the way
        self.rest = self.rest.saturating_add(1);
        if self.rest == 12 {
            if let Some((to, url)) = self.port().filter(|p| !p.url.is_empty() && !p.shot.is_file()).map(|p| (p.shot.clone(), p.url.clone())) {
                if self.asked.insert(to.clone()) {
                    let tx = self.shots.0.clone();
                    std::thread::spawn(move || {
                        if let Some(b) = tune::net::get(&url, 6 << 20) {
                            let _ = to.parent().map(std::fs::create_dir_all);
                            let part = tune::net::part(&to);
                            if std::fs::write(&part, b).and_then(|_| std::fs::rename(&part, &to)).is_ok() {
                                let _ = tx.send(to);
                            }
                        }
                    });
                }
            }
        }
        loop {
            let Some(Ok(m)) = self.engine.as_ref().map(|e| e.rx.try_recv()) else { break };
            new = true;
            match m {
                Say::Progress { unpack, done, all } => {
                    if let Some(w) = &mut self.work {
                        w.now = Some((unpack, done, all));
                    }
                }
                Say::List => {
                    let name = self.port().map(|p| p.name.clone());
                    if let Some(v) = list() {
                        self.all = Some(v);
                        self.pick(name);
                    }
                }
                Say::End { code, what, .. } if what == "update" => self.offline = code != 0,
                Say::End { code, why, .. } => self.end(code, &why),
                Say::Gone => {
                    self.engine = None;
                    self.offline = true;
                    self.end(2, "");
                    break;
                }
            }
        }
        new
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let t = g.t;
        const NAME: &str = "PortMaster";
        let shot = self.port().map(|p| p.shot.clone()).filter(|p| p.is_file());
        if let Some(w) = &self.work {
            g.head(NAME, "");
            let title = self.port().map_or("", |p| &p.title);
            let (part, line) = match w.now {
                _ if w.stop => (0., "Отменяю…".to_string()),
                _ if w.remove => (0., format!("Удаляю {title}")),
                None => (0., format!("Готовлю {title}")),
                Some((true, a, b)) => (a as f32 / b.max(1) as f32, format!("Распаковываю {title}")),
                Some((false, a, b)) => (a as f32 / b.max(1) as f32, format!("Скачиваю {title}, {} из{NB}{}", size(a), size(b))),
            };
            let y = g.title(&[60], &if w.now.is_some() && !w.stop { format!("{}{NB}%", (part * 100.) as u32) } else { "Минуту…".into() }, 48., 232., 390., 1, t.tx);
            g.para(28, 0., &line, 48., y + 16., 380., 40., 3, t.mu);
            if w.now.is_some() && !w.stop {
                g.bar(48., 470., 360., part);
            }
            if let Some(Some(i)) = shot.and_then(|p| self.load.get(&p, 540, 405, Fit::Zoom)) {
                g.poster(&i, 454, 186, 540, 405);
            }
            return g.foot(if w.remove { &[] } else { &[("b", "Отменить")] }, &[]);
        }
        if let Some((a, b)) = &self.wrong {
            g.head(NAME, "");
            g.empty(a, b);
            return g.foot(&[], &[("a", "Понятно")]);
        }
        if self.all.is_none() {
            g.head(NAME, "");
            if self.offline {
                g.empty("Список игр не загрузился", &format!("Проверьте Wi-Fi и{NB}попробуйте ещё раз."));
                return g.foot(&[("b", "Выйти")], &[("a", "Ещё раз")]);
            }
            g.empty("Загружаю список игр…", &format!("В{NB}первый раз это около минуты."));
            return g.foot(&[("b", "Выйти")], &[]);
        }
        let p = self.v.get(self.at).and_then(|i| self.all.as_ref()?.get(*i)).cloned();
        if let (Some(d), Some(p)) = (&mut self.page, &p) {
            g.head(NAME, &if p.state == 2 { "есть новая версия".into() } else if p.state == 1 { "на\u{a0}карте".to_string() } else { size(p.size) });
            d.draw(g);
            let mut r = vec![];
            if d.long() {
                r.push(("dpad_updown", "Листать"));
            }
            if p.state > 0 {
                r.push(("start", "Удалить"));
            }
            if p.state == 2 {
                r.push(("x", "Играть"));
            }
            r.push(("a", ["Установить", "Играть", "Обновить"][p.state.min(2) as usize]));
            g.foot(&[("b", "Назад")], &r);
        } else {
            g.head(NAME, &format!("{}, {}", name_of(&self.show), self.v.len()));
            match &p {
                None => {
                    g.empty("Ничего не нашлось", "");
                    g.foot(&[("b", "Назад")], &[("select", "Найти"), ("x", "Жанры")]);
                }
                Some(p) => {
                    let all = self.all.as_ref().unwrap();
                    let meta = match (p.state, p.ready) {
                        (2, _) => "Есть новая версия".to_string(),
                        (1, true) => "На\u{a0}карте".into(),
                        (1, false) => "На\u{a0}карте, нужны свои файлы".into(),
                        (_, true) => format!("{}, запускается сразу", size(p.size)),
                        _ => format!("{}, нужна своя копия", size(p.size)),
                    };
                    g.names(self.at, self.v.len(), &|i| all[self.v[i]].title.clone(), &genres(p), &meta, 400.);
                    match shot.map(|f| self.load.get(&f, 540, 405, Fit::Zoom)) {
                        Some(Some(Some(i))) => {
                            g.poster(&i, 454, 186, 540, 405);
                        }
                        _ => g.round(454., 186., 540., 405., 14., t.ln.a(0.5)),
                    }
                    g.foot(&[("b", if matches!(self.show, Show::Find(_)) { "Назад" } else { "Выйти" })], &[("select", "Найти"), ("x", "Жанры"), ("y", "Подробнее"), ("a", Ports::a_word(p))]);
                }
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
app!(Ports::new);

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers() {
        assert_eq!(parse("progress\tget\t5\t10"), Some(Say::Progress { unpack: false, done: 5, all: 10 }));
        assert_eq!(parse("end\t2\tinstall\ta.zip\tno space"), Some(Say::End { code: 2, what: "install".into(), why: "no space".into() }));
        assert_eq!(parse("noise"), None);
    }
    #[test]
    fn choice() {
        let p = Port { title: "Apotris".into(), genres: vec!["puzzle".into(), "arcade".into()], ready: true, ..Default::default() };
        assert!(fits(&p, &Show::Genre(6)) && fits(&p, &Show::Ready) && fits(&p, &Show::Find("apo".into())) && !fits(&p, &Show::Mine));
        assert_eq!(genres(&p), "Головоломки, аркады");
    }
}
