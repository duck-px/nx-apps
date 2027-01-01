//! The keys of the Brick Pro on 14 photos (pak/guide/NN.jpg, dark where the texts are). A key the page is about
//! lights up on the photo while it is held.
use kit::*;

/// Bits of BTN_ID_* of the firmware.
const UP: u32 = 1 << 0;
const DOWN: u32 = 1 << 1;
const LEFT: u32 = 1 << 2;
const RIGHT: u32 = 1 << 3;
const X: u32 = 1 << 6;
const Y: u32 = 1 << 7;
const START: u32 = 1 << 8;
const SELECT: u32 = 1 << 9;
const L1: u32 = 1 << 10;
const R1: u32 = 1 << 11;
const L2: u32 = 1 << 12;
const R2: u32 = 1 << 13;
const MENU: u32 = 1 << 18;
const PLUS: u32 = 1 << 19;
const MINUS: u32 = 1 << 20;

pub fn bit(k: K) -> u32 {
    match k {
        K::Up => UP,
        K::Down => DOWN,
        K::Left => LEFT,
        K::Right => RIGHT,
        K::X => X,
        K::Y => Y,
        K::Start => START,
        K::Select => SELECT,
        K::L1 => L1,
        K::R1 => R1,
        K::L2 => L2,
        K::R2 => R2,
        K::Menu => MENU,
        _ => 0,
    }
}
struct Row {
    keys: &'static str,
    text: &'static str,
    small: &'static str,
}
const fn r(keys: &'static str, text: &'static str, small: &'static str) -> Row {
    Row { keys, text, small }
}
/// Where a key is on the photo: centre, size, tilt clockwise, radius of the corners (0: round ends).
struct Spot(u32, f32, f32, f32, f32, f32, f32);
struct Page {
    title: &'static str,
    lead: &'static str,
    rows: &'static [Row],
    spots: &'static [Spot],
}
pub const COUNT: usize = 14;
const FACE: usize = 2;
const COMBO: usize = 12;
const MAP: usize = 13;
const PAGES: [Page; COUNT] = [
    Page { title: "Ваша приставка", lead: "Все кнопки за\u{a0}минуту: где они и\u{a0}что делают.", rows: &[], spots: &[] },
    Page {
        title: "Крестовина",
        lead: "Ведёт по\u{a0}меню и\u{a0}спискам. В\u{a0}играх управляет героем.",
        rows: &[r("dpad_updown", "По списку", ""), r("dpad_leftright", "Между вкладками и\u{a0}плитками", "")],
        spots: &[
            Spot(UP, 730., 246., 144., 142., 13., 30.),
            Spot(DOWN, 660., 500., 144., 142., 13., 30.),
            Spot(LEFT, 580., 356., 146., 140., 13., 30.),
            Spot(RIGHT, 816., 408., 146., 140., 13., 30.),
        ],
    },
    Page {
        title: "",
        lead: "",
        rows: &[
            r("a", "Выбрать, открыть", ""),
            r("b", "Назад, отмена", ""),
            r("x", "Ещё одно действие", "Какое, написано внизу экрана"),
            r("y", "Игра по\u{a0}сети", "Если игра её поддерживает"),
        ],
        spots: &[],
    },
    Page {
        title: "Три кнопки внизу",
        lead: "",
        rows: &[
            r("menu", "Меню игры", "В\u{a0}игре: пауза и\u{a0}сохранения"),
            r("select", "Недавние игры", "В\u{a0}игре: Select"),
            r("start", "Поиск игр", "В\u{a0}игре: Start"),
        ],
        spots: &[Spot(MENU, 544., 338., 118., 138., 0., 0.), Spot(SELECT, 732., 338., 120., 140., 0., 0.), Spot(START, 937., 336., 126., 144., 0., 0.)],
    },
    Page {
        title: "Стики ещё и\u{a0}нажимаются",
        lead: "Наклон работает в\u{a0}играх, которые знают про\u{a0}стики.",
        rows: &[r("lstick", "Нажать левый: L3", ""), r("rstick", "Нажать правый: R3", "")],
        spots: &[],
    },
    Page {
        title: "Две кнопки под\u{a0}ваши программы",
        lead: "Настройки, затем «Клавиши F1\u{a0}/\u{a0}F2».",
        rows: &[r("f1", "Например, Читалка", ""), r("f2", "Например, Плеер", "")],
        spots: &[],
    },
    Page {
        title: "Сзади ещё четыре",
        lead: "Лежат под указательными пальцами.",
        rows: &[r("l1,r1", "Соседняя вкладка", "В\u{a0}списке игр: по\u{a0}буквам"), r("l2,r2", "По\u{a0}страницам", "Держать L2 в\u{a0}игре: перемотка назад")],
        spots: &[
            Spot(R1, 508., 347., 116., 88., 8., 30.),
            Spot(R2, 589., 374., 84., 104., 8., 26.),
            Spot(L2, 795., 438., 82., 104., 10., 26.),
            Spot(L1, 884., 460., 142., 100., 12., 34.),
        ],
    },
    Page { title: "Сверху USB-C для\u{a0}аксессуаров", lead: "Например, для\u{a0}наушников с\u{a0}таким разъёмом.", rows: &[r("usbc", "Заряжайте через нижний", "Он на\u{a0}другом торце")], spots: &[] },
    Page {
        title: "Слева звук и\u{a0}HOME",
        lead: "",
        rows: &[r("vol_down,vol_up", "Тише и\u{a0}громче", ""), r("home", "Быстрая панель", "Wi-Fi, яркость, выключение")],
        spots: &[Spot(PLUS, 602., 158., 66., 96., -13., 0.), Spot(MINUS, 627., 252., 66., 96., -13., 0.)],
    },
    Page {
        title: "Справа питание и\u{a0}FN",
        lead: "",
        rows: &[r("power", "Одно нажатие: сон", "Два: перезагрузка. Три: выключение"), r("fn", "Ночной режим", "Что он меняет, выбирают в\u{a0}Настройках")],
        spots: &[],
    },
    Page {
        title: "Снизу карта и\u{a0}кнопка R",
        lead: "",
        rows: &[r("sd", "Карта microSD", "Сначала выключите, потом вынимайте"), r("reset", "Если всё зависло", "Полностью отключает питание")],
        spots: &[],
    },
    Page {
        title: "Снизу зарядка и\u{a0}наушники",
        lead: "",
        rows: &[
            r("usbc", "Зарядка и\u{a0}компьютер", "Кабель USB-C, 5\u{a0}В и\u{a0}2\u{a0}А"),
            r("jack", "Наушники", "Обычный штекер 3,5\u{a0}мм"),
            r("hole", "Микрофон", "Ничего в\u{a0}него не\u{a0}вставляйте"),
        ],
        spots: &[],
    },
    Page {
        title: "Три сочетания, которые пригодятся",
        lead: "При выходе игра сохраняется сама. В\u{a0}следующий раз начнёте с\u{a0}того\u{a0}же места.",
        rows: &[r("select,+,vol_down,vol_up", "Яркость экрана", ""), r("start,+,vol_down,vol_up", "Теплота цвета", ""), r("menu,+,select", "Выйти из\u{a0}игры", "")],
        spots: &[],
    },
    Page { title: "", lead: "", rows: &[], spots: &[] },
];

fn file(page: usize) -> std::path::PathBuf {
    let pak = std::env::var_os("NX_PAK").map_or_else(|| ".".into(), std::path::PathBuf::from);
    pak.join(format!("guide/{:02}.jpg", page + 1))
}
/// The photos are there and this is the console they show.
pub fn available() -> bool {
    std::env::var("DEVICE").map_or(cfg!(not(target_arch = "aarch64")), |d| d == "brickpro") && file(0).is_file()
}
pub fn photo(page: usize) -> Option<Img> {
    Img::open(&file(page)).map(|i| if (i.w, i.h) == (W, H) { i } else { i.cover(W, H) })
}
/// Icons one after another; "+" is a sign. Returns the width.
fn icons(g: &mut G, keys: &str, x: f32, cy: f32, h: usize, gap: f32, draw: bool) -> f32 {
    let mut w = 0.;
    for (i, k) in keys.split(',').enumerate() {
        if i > 0 {
            w += gap;
        }
        if k == "+" {
            if draw {
                let c = g.t.so;
                g.text(34, "+", x + w + 8., cy, c, Al::L);
            }
            w += g.width(34, "+") + 16.;
        } else if let Some(p) = g.key_img(k, h) {
            if draw {
                g.img_a(&p, (x + w) as i32, cy as i32 - p.h as i32 / 2, 0., 1.);
            }
            w += p.w as f32;
        }
    }
    w
}
/// A line around a tilted key, with a glow.
fn ring(g: &mut G, s: &Spot) {
    let (cx, cy, w, h) = (s.1, s.2, s.3, s.4);
    let r = if s.6 > 0. { s.6 } else { w.min(h) / 2. };
    let Some(p) = rr(cx - w / 2., cy - h / 2., w, h, r) else { return };
    let Some(p) = p.transform(turn(s.5, cx, cy)) else { return };
    let c = g.t.ac;
    for (width, a) in [(40., 0.05), (28., 0.07), (18., 0.1), (10., 0.16)] {
        g.stroke(&p, width, c.a(a));
    }
    g.stroke(&p, 5., c);
}
/// Dark behind the line on top: the clock is read over a light photo too.
pub fn top(g: &mut G) {
    if let Some(p) = rr(0., 0., 1024., 110., 0.) {
        g.fill(&p, G::linear((0., 0.), (0., 110.), &[(0., C(0, 0.9)), (0.5, C(0, 0.72)), (1., C(0, 0.))]));
    }
}
/// `lit`: the keys held now.
pub fn draw(g: &mut G, page: usize, photo: Option<&Img>, lit: u32, last: &str) {
    let xbox = g.xbox;
    g.clear(0);
    g.dark(|g| {
        if let Some(p) = photo {
            g.img(p, 0, 0);
            top(g);
        }
        let t = g.t;
        let p = &PAGES[page];
        if page == MAP {
            map(g);
        } else {
            for s in p.spots.iter().filter(|s| s.0 & lit != 0) {
                ring(g, s);
            }
            let cap = |s: &'static str| match (xbox, s) {
                (true, "A") => "B",
                (true, "B") => "A",
                (true, "X") => "Y",
                (true, "Y") => "X",
                (_, s) => s,
            };
            if page == FACE {
                // the photo shows the letters printed on the caps
                for (b, n) in [(X, "X"), (Y, "Y")] {
                    if lit & b != 0 {
                        let (x, y) = match cap(n) {
                            "Y" => (604., 341.),
                            "A" => (882., 393.),
                            "B" => (707., 521.),
                            _ => (774., 214.),
                        };
                        ring(g, &Spot(b, x, y, 164., 170., 0., 0.));
                    }
                }
            }
            let title = if page == FACE { format!("{}: да\n{}: назад", cap("A"), cap("B")) } else { p.title.to_string() };
            if page == COMBO {
                let mut y = g.title(&[48], &title, 48., 104., 900., 1, t.tx) + 34.;
                for r in p.rows {
                    icons(g, r.keys, 48., y + 50., 60, 12., true);
                    g.text(34, r.text, 448., y + 50., t.tx, Al::L);
                    y += 116.;
                }
                g.para(26, 0., p.lead, 48., y + 28., 780., 38., 2, t.mu);
            } else {
                // the height first: the column is in the middle
                let th = 52. * g.ty.wrap(&title, 48, -0.96, 420., 4).len() as f32;
                let lh = if p.lead.is_empty() { 0. } else { 20. + 36. * g.ty.wrap(p.lead, 26, 0., 400., 9).len() as f32 };
                let rows: Vec<(Vec<String>, Vec<String>, f32)> = p
                    .rows
                    .iter()
                    .map(|r| {
                        let a = g.ty.wrap(r.text, 26, 0., 300., 3);
                        let b = if r.small.is_empty() { vec![] } else { g.ty.wrap(r.small, 22, 0., 300., 3) };
                        let h = (a.len() as f32 * 33. + b.len() as f32 * 28. + 26.).max(74.);
                        (a, b, h)
                    })
                    .collect();
                let all = th + lh + rows.iter().map(|r| r.2).sum::<f32>() + if rows.is_empty() { 0. } else { 28. };
                let mut y = 90. + ((560. - all) / 2.).max(0.);
                g.title(&[48], &title, 48., y, 420., 4, t.tx);
                y += th;
                if lh > 0. {
                    g.para(26, 0., p.lead, 48., y + 20., 400., 36., 9, t.mu);
                }
                y += lh + 28.;
                for (r, (a, b, h)) in p.rows.iter().zip(&rows) {
                    let iw = icons(g, r.keys, 48., y + h / 2., 46, 6., true);
                    let x = 48. + iw.max(64.) + 18.;
                    let mut ty = y + (h - a.len() as f32 * 33. - b.len() as f32 * 28.) / 2.;
                    for l in a {
                        g.text(26, l, x, ty + 16., t.tx, Al::L);
                        ty += 33.;
                    }
                    for l in b {
                        g.text(22, l, x, ty + 14., t.mu, Al::L);
                        ty += 28.;
                    }
                    y += h;
                }
            }
        }
        g.head("Кнопки", &format!("{} из{NB}{COUNT}", page + 1));
        let next = if page + 1 == COUNT { last } else { "Дальше" };
        g.foot(&[("b", "Назад")], &[("dpad_leftright", "Листать"), ("a", next)]);
    });
}
/// The whole console with every key named; the lines to the keys are on the photo.
fn map(g: &mut G) {
    let t = g.t;
    let left = [("l1,l2", 98, "Вкладки, страницы"), ("vol_down,vol_up", 190, "Громкость"), ("home", 288, "Быстрая панель"), ("dpad", 386, "Перемещение"), ("lstick", 484, "Стик, нажать: L3"), ("menu", 582, "Меню, пауза")];
    let right = [("r2,r1", 98, "Страницы, вкладки"), ("fn", 180, "Ночной режим"), ("power", 262, "Сон, питание"), ("x,y", 344, "Действия"), ("a,b", 426, "Выбор, назад"), ("rstick", 508, "Стик, нажать: R3"), ("start", 590, "Поиск")];
    for (k, y, s) in left {
        let w = icons(g, k, 0., 0., 38, 6., false);
        icons(g, k, 254. - w, y as f32 - 15., 38, 6., true);
        g.text(20, s, 254., y as f32 + 19., t.mu, Al::R);
    }
    for (k, y, s) in right {
        icons(g, k, 770., y as f32 - 15., 38, 6., true);
        g.text(20, s, 770., y as f32 + 19., t.mu, Al::L);
    }
    g.text(40, "Готово", 512., 141., t.tx, Al::C);
    g.text(22, "Повторить можно здесь же", 512., 188., t.mu, Al::C);
    let w = icons(g, "f1,f2", 0., 0., 42, 10., false);
    icons(g, "f1,f2", 512. - w / 2., 267., 42, 10., true);
    let s = "Недавние игры";
    let (iw, sw) = (icons(g, "select", 0., 0., 34, 0., false), g.width(20, s));
    let x = 512. - (iw + 8. + sw) / 2.;
    icons(g, "select", x, 661., 34, 0., true);
    g.text(20, s, x + iw + 8., 661., t.mu, Al::L);
}
