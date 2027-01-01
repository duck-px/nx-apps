//! Russian words for numbers.
use crate::NB;

pub fn plural<'a>(n: u64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    match (n % 100, n % 10) {
        (11..=14, _) => many,
        (_, 1) => one,
        (_, 2..=4) => few,
        _ => many,
    }
}
/// "5 игр"
pub fn count(n: u64, one: &str, few: &str, many: &str) -> String {
    format!("{n}{NB}{}", plural(n, one, few, many))
}
/// "1,4 МБ"
pub fn size(b: u64) -> String {
    let f = b as f64;
    let (v, u) = match b {
        0..=1023 => return format!("{b}{NB}Б"),
        1024..=1048575 => (f / 1024., "КБ"),
        1048576..=1073741823 => (f / 1048576., "МБ"),
        _ => (f / 1073741824., "ГБ"),
    };
    let s = if v < 10. { format!("{v:.1}").replace('.', ",") } else { format!("{v:.0}") };
    format!("{}{NB}{u}", s.strip_suffix(",0").unwrap_or(&s))
}
/// "3 ч 30 мин"
pub fn hours(sec: u64) -> String {
    let m = if sec > 0 { (sec + 30) / 60 } else { 0 }.max((sec > 0) as u64);
    match (m / 60, m % 60) {
        (0, m) => format!("{m}{NB}мин"),
        (h, 0) => format!("{h}{NB}ч"),
        (h, m) => format!("{h}{NB}ч {m}{NB}мин"),
    }
}
/// "5:21", "1:02:03"
pub fn clock(sec: u64) -> String {
    if sec >= 3600 {
        format!("{}:{:02}:{:02}", sec / 3600, sec / 60 % 60, sec % 60)
    } else {
        format!("{}:{:02}", sec / 60, sec % 60)
    }
}
/// Order for people: case and digits ("Глава 2" before "Глава 10"), "ё" as "е".
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b): (Vec<char>, Vec<char>) = (fold(a).chars().collect(), fold(b).chars().collect());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let num = |s: &[char], k: &mut usize| {
                let mut n = 0u64;
                while *k < s.len() && s[*k].is_ascii_digit() {
                    n = n.saturating_mul(10).saturating_add(s[*k] as u64 - 48);
                    *k += 1;
                }
                n
            };
            let o = num(&a, &mut i).cmp(&num(&b, &mut j));
            if o.is_ne() {
                return o;
            }
        } else {
            if a[i] != b[j] {
                return a[i].cmp(&b[j]);
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}
pub fn fold(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn numbers() {
        assert_eq!(count(21, "игра", "игры", "игр"), "21\u{a0}игра");
        assert_eq!(count(112, "игра", "игры", "игр"), "112\u{a0}игр");
        assert_eq!(size(1468006), "1,4\u{a0}МБ");
        assert_eq!(size(5 << 20), "5\u{a0}МБ");
        assert_eq!(hours(12600), "3\u{a0}ч 30\u{a0}мин");
        assert_eq!(hours(5), "1\u{a0}мин");
        assert_eq!(hours(0), "0\u{a0}мин");
        assert_eq!(clock(3723), "1:02:03");
    }
    #[test]
    fn order() {
        let mut v = vec!["Глава 10", "глава 2", "Енот", "Ёж", "Глава"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["Глава", "глава 2", "Глава 10", "Ёж", "Енот"]);
    }
}

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct Tm {
    pub sec: i32,
    pub min: i32,
    pub hour: i32,
    pub mday: i32,
    pub mon: i32,
    pub year: i32,
    pub wday: i32,
    pub yday: i32,
    dst: i32,
    off: i64,
    zone: usize,
}
/// Local time of a moment in seconds.
pub fn local(t: i64) -> Tm {
    extern "C" {
        fn localtime_r(t: *const i64, tm: *mut Tm) -> *mut Tm;
    }
    let mut tm = Tm::default();
    unsafe { localtime_r(&t, &mut tm) };
    tm
}
pub fn unix(t: std::time::SystemTime) -> i64 {
    t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
pub const MONTHS: [&str; 12] =
    ["января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря"];
/// "Сегодня, 14:41", "Вчера, 9:05", "29 ноября", "3 марта 2025"
pub fn when(t: i64) -> String {
    let now = local(unix(std::time::SystemTime::now()));
    let d = local(t);
    let day = local(unix(std::time::SystemTime::now()) - 86400);
    if (d.year, d.yday) == (now.year, now.yday) {
        format!("Сегодня, {}:{:02}", d.hour, d.min)
    } else if (d.year, d.yday) == (day.year, day.yday) {
        format!("Вчера, {}:{:02}", d.hour, d.min)
    } else {
        let y = if d.year == now.year { String::new() } else { format!(" {}", d.year + 1900) };
        format!("{}{NB}{}{y}", d.mday, MONTHS[d.mon.clamp(0, 11) as usize])
    }
}
