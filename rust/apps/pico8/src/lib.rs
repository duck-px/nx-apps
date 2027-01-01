//! "PICO-8": what to put on the card, while pico8_64 and pico8.dat are not there. The archive from the site is
//! enough: they are taken out of it here. With both in place it closes, and launch.sh starts Splore.
use kit::*;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const FILES: [&str; 2] = ["pico8_64", "pico8.dat"];

fn bios() -> PathBuf {
    card().join("Bios/P8")
}
/// The folders and their order: pico8_runtime.sh of the firmware.
fn ready() -> bool {
    ["Bios/P8", "Bios/PICO"].iter().any(|d| FILES.iter().all(|f| card().join(d).join(f).is_file()))
}
/// "pico-8_0.2.6b_raspi.zip", in its place or at the top of the card.
fn archive() -> Option<PathBuf> {
    let zips = |d: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.retain(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            n.starts_with("pico-8") && n.ends_with(".zip")
        });
        // the one for Raspberry Pi first, then the newest
        v.sort_by_key(|p| (p.to_string_lossy().contains("raspi"), p.clone()));
        v
    };
    [bios(), card()].iter().find_map(|d| zips(d).pop())
}

struct Pico {
    unzip: Option<Child>,
    note: String,
}
impl Pico {
    fn new(g: &mut G) -> Pico {
        let _ = std::fs::create_dir_all(bios());
        let mut p = Pico { unzip: None, note: String::new() };
        p.check(g, false);
        p
    }
    fn check(&mut self, g: &mut G, asked: bool) {
        if ready() {
            g.quit = true;
            return;
        }
        if let Some(z) = archive() {
            let tool = std::env::var_os("NX_7Z").map(PathBuf::from).unwrap_or_else(|| card().join(".system/shared/bin/7zzs.aarch64"));
            let mut c = Command::new(tool);
            c.args(["e", "-y", "-r"]).arg(format!("-o{}", bios().display())).arg("--").arg(&z).args(FILES);
            self.unzip = c.stdin(Stdio::null()).stdout(Stdio::null()).spawn().ok();
            if self.unzip.is_some() {
                self.note = "Распаковываю архив…".into();
                return;
            }
        }
        let have: Vec<bool> = FILES.iter().map(|f| bios().join(f).is_file()).collect();
        self.note = match (have[0], have[1]) {
            (true, false) => format!("Есть {}, не{NB}хватает {}", FILES[0], FILES[1]),
            (false, true) => format!("Есть {}, не{NB}хватает {}", FILES[1], FILES[0]),
            _ if asked => "В\u{a0}папке Bios/P8 пока ничего нет".into(),
            _ => String::new(),
        };
    }
}
impl App for Pico {
    fn key(&mut self, g: &mut G, k: K) {
        match k {
            K::B | K::Menu => g.quit = true,
            K::A if self.unzip.is_none() => self.check(g, true),
            _ => {}
        }
    }
    fn tick(&mut self, g: &mut G) -> bool {
        match self.unzip.as_mut().map(Child::try_wait) {
            None | Some(Ok(None)) => false,
            Some(_) => {
                self.unzip = None;
                if ready() {
                    g.quit = true;
                } else {
                    self.note = "В\u{a0}архиве нет pico8_64: нужна версия для Raspberry\u{a0}Pi".into();
                }
                true
            }
        }
    }
    fn draw(&mut self, g: &mut G) {
        g.glow();
        let t = g.t;
        g.head("PICO-8", "");
        g.title(&[60], &format!("Нужна{NB}купленная PICO-8"), 48., 150., 640., 2, t.tx);
        let steps = [
            format!("Купите её на{NB}lexaloffle.com и{NB}скачайте версию для{NB}Raspberry{NB}Pi"),
            format!("Положите скачанный архив на{NB}карту, в{NB}папку Bios/P8"),
            format!("Откройте эту программу снова. Архив распакуется сам, и{NB}откроется каталог игр"),
        ];
        let mut y = 330.;
        for (i, s) in steps.iter().enumerate() {
            g.text(40, &(i + 1).to_string(), 48., y + 18., t.ac, Al::L);
            y = g.para(28, 0., s, 104., y, 780., 40., 2, t.mu) + 22.;
        }
        g.foot(&[("b", "Выйти")], &[("a", "Проверить ещё раз")]);
        if !self.note.is_empty() {
            let s = self.note.clone();
            g.toast(&s);
        }
    }
}
app!(Pico::new);
