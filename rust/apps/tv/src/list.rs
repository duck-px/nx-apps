//! The list of channels: iptv-org's playlist of a country, its names made readable, one row for one channel.
use kit::fold;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Channel {
    pub name: String,
    pub group: String,
    pub logo: String,
    pub key: String,
    /// The same channel from several servers; the easiest for the console first.
    pub urls: Vec<String>,
}

pub fn dir() -> PathBuf {
    let d = kit::shared().join("media-player/tv");
    let _ = std::fs::create_dir_all(d.join("cache/frames"));
    d
}

/// iptv-org writes Russian channels in Latin letters.
const NAMES: [(&str, &str); 92] = [
    ("Channel One", "Первый канал"), ("Perviy Kanal", "Первый канал"), ("Russia 1", "Россия 1"), ("Russia-1", "Россия 1"),
    ("Russia 24", "Россия 24"), ("Russia-24", "Россия 24"), ("Russia K", "Россия К"), ("Russia-K", "Россия К"),
    ("Russia Kultura", "Россия К"), ("RTR Planeta", "РТР-Планета"), ("RTR-Planeta", "РТР-Планета"), ("Match TV", "Матч ТВ"),
    ("Match! TV", "Матч ТВ"), ("Match! Planeta", "Матч! Планета"), ("Match Planeta", "Матч! Планета"), ("Match! Strana", "Матч! Страна"),
    ("Match! Boets", "Матч! Боец"), ("Match! Igra", "Матч! Игра"), ("Match! Arena", "Матч! Арена"), ("Match! Premier", "Матч! Премьер"),
    ("NTV", "НТВ"), ("NTV Mir", "НТВ Мир"), ("NTV Pravo", "НТВ Право"), ("NTV Serial", "НТВ Сериал"), ("NTV Stil", "НТВ Стиль"),
    ("NTV Style", "НТВ Стиль"), ("NTV Hit", "НТВ Хит"), ("Channel 5", "Пятый канал"), ("5 Kanal", "Пятый канал"),
    ("Pyatiy Kanal", "Пятый канал"), ("REN TV", "РЕН ТВ"), ("Ren TV", "РЕН ТВ"), ("STS", "СТС"), ("STS Kids", "СТС Kids"),
    ("STS Love", "СТС Love"), ("TNT", "ТНТ"), ("TNT4", "ТНТ4"), ("TNT Music", "ТНТ Music"), ("TV Centre", "ТВ Центр"),
    ("TV Center", "ТВ Центр"), ("TV Tsentr", "ТВ Центр"), ("TVC", "ТВ Центр"), ("TV-3", "ТВ-3"), ("TV3", "ТВ-3"),
    ("Zvezda", "Звезда"), ("Domashniy", "Домашний"), ("Domashny", "Домашний"), ("Pyatnica", "Пятница!"), ("Pyatnitsa", "Пятница!"),
    ("Friday!", "Пятница!"), ("Che", "Че"), ("Mir", "Мир"), ("Mir 24", "Мир 24"), ("Mir Premium", "Мир Premium"), ("OTR", "ОТР"),
    ("ORT", "ОТР"), ("Spas", "Спас"), ("Karusel", "Карусель"), ("Carousel", "Карусель"), ("Mult", "Мульт"),
    ("Multimania", "Мультимания"), ("Multilandia", "Мультиландия"), ("Moskva 24", "Москва 24"), ("Moscow 24", "Москва 24"),
    ("Moskva Doverie", "Москва Доверие"), ("Muz-TV", "Муз-ТВ"), ("Muz TV", "Муз-ТВ"), ("MUZ-TV", "Муз-ТВ"), ("Ru TV", "RU.TV"),
    ("RU.TV", "RU.TV"), ("Lya-Minor", "Ля-минор"), ("Lya Minor", "Ля-минор"), ("La Minor", "Ля-минор"), ("RBK", "РБК"),
    ("RBC", "РБК"), ("RBK-TV", "РБК"), ("Izvestia", "Известия"), ("Izvestiya", "Известия"), ("Detskiy Mir", "Детский мир"),
    ("Dom Kino", "Дом кино"), ("Dom Kino Premium", "Дом кино Премиум"), ("Kinopokaz", "Кинопоказ"), ("Moya Planeta", "Моя планета"),
    ("Nauka", "Наука"), ("Istoriya", "История"), ("Zhivaya Planeta", "Живая планета"), ("Russkiy Roman", "Русский роман"),
    ("Russkiy Detektiv", "Русский детектив"), ("Russkiy Bestseller", "Русский бестселлер"), ("Sankt-Peterburg", "Санкт-Петербург"),
    ("360", "360°"), ("360°", "360°"),
];
/// The groups of iptv-org with a name here; the first four that have channels get tabs.
pub const GROUPS: [(&str, &str); 22] = [
    ("News", "Новости"), ("Movies", "Кино"), ("Sports", "Спорт"), ("Kids", "Детские"), ("Music", "Музыка"),
    ("Entertainment", "Развлечения"), ("Series", "Сериалы"), ("Documentary", "Документальные"), ("Education", "Познавательные"),
    ("Science", "Познавательные"), ("Culture", "Культура"), ("Animation", "Детские"), ("Family", "Семейные"), ("Comedy", "Юмор"),
    ("Religious", "Религия"), ("Travel", "Путешествия"), ("Business", "Бизнес"), ("Lifestyle", "Стиль жизни"), ("Shop", "Магазины"),
    ("Cooking", "Кулинария"), ("Outdoor", "Природа"), ("General", "Обо всём"),
];

fn attr(l: &str, k: &str) -> String {
    let k = format!("{k}=\"");
    l.find(&k).and_then(|i| l[i + k.len()..].split('"').next()).unwrap_or("").trim().into()
}
/// "Match TV (1080p) [Geo-blocked]": the name and the lines of the picture.
fn plain(n: &str) -> (String, u32) {
    let (mut o, mut deep, mut q, mut word) = (String::new(), 0, 0, String::new());
    for c in n.chars() {
        match c {
            '[' | '(' => {
                deep += 1;
                word.clear();
            }
            ']' | ')' if deep > 0 => {
                deep -= 1;
                match word.strip_suffix(['p', 'i']).and_then(|w| w.parse().ok()) {
                    Some(v) => q = v,
                    // "(Москва)" is a part of the name, "[Not 24/7]" is not
                    None if c == ')' => o += &format!("({word})"),
                    None => {}
                }
            }
            c if deep > 0 => word.push(c),
            c => o.push(c),
        }
    }
    (o.split_whitespace().collect::<Vec<_>>().join(" "), q)
}
fn russian(n: &str) -> String {
    // "Channel One HD", "Russia 1 +2"
    for tail in ["", " HD", " +2", " +4", " +6", " +7", " International"] {
        if let Some(b) = n.strip_suffix(tail) {
            if let Some((_, r)) = NAMES.iter().find(|(e, _)| e.eq_ignore_ascii_case(b)) {
                return format!("{r}{tail}");
            }
        }
    }
    n.into()
}
pub fn group(g: &str) -> &str {
    let first = g.split(';').next().unwrap_or("").trim();
    GROUPS.iter().find(|x| x.0 == first).map_or("", |x| x.1)
}
/// Russian names, then Latin ones, then numbers.
pub fn order(n: &str) -> (u8, String) {
    let f = fold(n.trim_start_matches(|c: char| !c.is_alphanumeric()));
    let class = match f.chars().next() {
        Some(c) if ('а'..='я').contains(&c) => 0,
        Some(c) if c.is_alphabetic() => 1,
        _ => 2,
    };
    (class, f)
}
pub fn parse(t: &str, country: &str) -> Vec<Channel> {
    let mut v: Vec<(Channel, Vec<(u32, String)>)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut cur: Option<(Channel, u32)> = None;
    for l in t.lines().map(str::trim) {
        if l.starts_with("#EXTINF") {
            // the name is after the last quote's comma
            let tail = l.rfind('"').map_or(l, |i| &l[i..]);
            let (name, q) = plain(tail.split_once(',').map_or("", |x| x.1));
            let name = if country == "RU" || country == "BY" { russian(&name) } else { name };
            cur = Some((Channel { name, group: attr(l, "group-title"), logo: attr(l, "tvg-logo"), ..Channel::default() }, q));
        } else if !l.is_empty() && !l.starts_with('#') {
            let Some((c, q)) = cur.take() else { continue };
            if c.name.is_empty() || !l.starts_with("http") || l.len() >= 2000 || c.group.contains("XXX") {
                continue;
            }
            // 1080 lines are too much for the processor, and the screen has 768
            let worth = match q {
                0 => 2,
                400..=800 => 0,
                200..=399 => 1,
                _ => 3,
            };
            let i = *at.entry(fold(&c.name)).or_insert_with(|| {
                v.push((c, Vec::new()));
                v.len() - 1
            });
            if !v[i].1.iter().any(|u| u.1 == l) {
                v[i].1.push((worth, l.into()));
            }
        }
    }
    let mut v: Vec<Channel> = v
        .into_iter()
        .map(|(mut c, mut u)| {
            u.sort_by_key(|u| u.0);
            c.urls = u.into_iter().map(|u| u.1).collect();
            c
        })
        .collect();
    v.sort_by_cached_key(|c| order(&c.name));
    v
}

/// The favourites, in the file of the old program.
pub fn favourites() -> Vec<Channel> {
    let v: Value = std::fs::read(dir().join("channels.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut l: Vec<Channel> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter(|v| v["url"].as_str().is_some_and(|u| u.contains("://")))
        .map(|v| Channel { name: russian(&s(v, "name")), group: s(v, "group"), logo: s(v, "logo"), key: s(v, "decryption_key"), urls: vec![s(v, "url")] })
        .collect();
    l.sort_by_cached_key(|c| order(&c.name));
    l
}
pub fn save_favourites(v: &[Channel]) -> bool {
    let a: Vec<Value> = v
        .iter()
        .map(|c| {
            let mut o = json!({"name": c.name, "url": c.urls.first(), "group": c.group, "logo": c.logo});
            if !c.key.is_empty() {
                o["decryption_key"] = json!(c.key);
            }
            o
        })
        .collect();
    tune::save(&dir().join("channels.json"), &serde_json::to_string_pretty(&a).unwrap_or_default())
}

pub const COUNTRIES: [(&str, &str); 50] = [
    ("RU", "Россия"), ("AU", "Австралия"), ("AT", "Австрия"), ("AZ", "Азербайджан"), ("AR", "Аргентина"), ("AM", "Армения"),
    ("BY", "Беларусь"), ("BE", "Бельгия"), ("BG", "Болгария"), ("BR", "Бразилия"), ("UK", "Великобритания"), ("HU", "Венгрия"),
    ("VN", "Вьетнам"), ("DE", "Германия"), ("GR", "Греция"), ("GE", "Грузия"), ("DK", "Дания"), ("EG", "Египет"), ("IL", "Израиль"),
    ("IN", "Индия"), ("ES", "Испания"), ("IT", "Италия"), ("KZ", "Казахстан"), ("CA", "Канада"), ("CY", "Кипр"), ("KG", "Киргизия"),
    ("CN", "Китай"), ("LV", "Латвия"), ("LT", "Литва"), ("MX", "Мексика"), ("MD", "Молдова"), ("NL", "Нидерланды"), ("NO", "Норвегия"),
    ("AE", "ОАЭ"), ("PL", "Польша"), ("PT", "Португалия"), ("RO", "Румыния"), ("RS", "Сербия"), ("US", "США"), ("TJ", "Таджикистан"),
    ("TH", "Таиланд"), ("TR", "Турция"), ("UZ", "Узбекистан"), ("UA", "Украина"), ("FI", "Финляндия"), ("FR", "Франция"),
    ("CZ", "Чехия"), ("SE", "Швеция"), ("EE", "Эстония"), ("JP", "Япония"),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playlist() {
        let t = "#EXTM3U\n#EXTINF:-1 tvg-id=\"a\" tvg-logo=\"https://x/a.png\" group-title=\"Sports\",Match TV (1080p) [Geo-blocked]\n#EXTVLCOPT:http-user-agent=x\nhttps://x/1080.m3u8\n\
#EXTINF:-1 group-title=\"Sports\",Match TV (576p)\nhttps://x/576.m3u8\n#EXTINF:-1 group-title=\"General;News\",Vesti, Novosti (Omsk) (720p)\nhttp://y/1\nhttp://orphan\n#EXTINF:-1,2x2 (720p)\nhttp://z\n";
        let v = parse(t, "RU");
        assert_eq!(v.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Матч ТВ", "Vesti, Novosti (Omsk)", "2x2"]);
        assert_eq!(v[0].urls, ["https://x/576.m3u8", "https://x/1080.m3u8"]);
        assert_eq!((group(&v[0].group), group(&v[1].group), group("Undefined")), ("Спорт", "Обо всём", ""));
        assert_eq!(russian("Russia 1 +4"), "Россия 1 +4");
    }
}
