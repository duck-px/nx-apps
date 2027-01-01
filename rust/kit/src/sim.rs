//! A computer: the app is driven by $NX_KEYS, "down down a wait:200 shot:/tmp/x.png light type:text".
use crate::{App, G, K};
use std::cell::RefCell;
use std::time::Duration;

thread_local!(static TYPED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) });

pub fn first(g: &mut G) {
    let light = std::env::var_os("NX_LIGHT").is_some();
    g.set_theme(light, if light { 0x0A66BA } else { 0x3DB2FF });
    (g.battery, g.wifi) = (74, true);
}

pub fn run(g: &mut G, app: &mut dyn App) {
    let script = std::env::var("NX_KEYS").unwrap_or_default();
    let settle = |g: &mut G, app: &mut dyn App, ms: u64| {
        for _ in 0..ms / 10 + 1 {
            if app.tick(g) || g.dirty {
                g.dirty = false;
                app.draw(g);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        g.dirty |= app.tick(g);
    };
    g.dirty = true;
    settle(g, app, 0);
    for w in script.split_whitespace() {
        if g.quit {
            println!("quit before {w}");
            break;
        }
        let k = match w {
            "up" => K::Up,
            "down" => K::Down,
            "left" => K::Left,
            "right" => K::Right,
            "a" => K::A,
            "b" => K::B,
            "x" => K::X,
            "y" => K::Y,
            "start" => K::Start,
            "select" => K::Select,
            "l1" => K::L1,
            "r1" => K::R1,
            "l2" => K::L2,
            "r2" => K::R2,
            "menu" => K::Menu,
            _ => {
                if let Some(ms) = w.strip_prefix("wait:") {
                    settle(g, app, ms.parse().expect("wait:<ms>"));
                } else if let Some(t) = w.strip_prefix("type:") {
                    TYPED.with(|c| c.borrow_mut().insert(0, t.replace('_', " ")));
                } else if let Some(p) = w.strip_prefix("shot:") {
                    settle(g, app, 0);
                    let t = std::time::Instant::now();
                    app.draw(g);
                    println!("{p}: {:.1} ms", t.elapsed().as_secs_f32() * 1000.);
                    g.save(p);
                } else {
                    panic!("unknown word in NX_KEYS: {w}");
                }
                continue;
            }
        };
        app.key(g, k);
        g.dirty = true;
        app.tick(g);
    }
}
pub fn keyboard(_t: &str, _i: &str) -> Option<String> {
    TYPED.with(|c| c.borrow_mut().pop())
}
pub fn stay_awake(_on: bool) {}
pub fn play(p: &crate::Play) -> crate::Played {
    println!("play {p:?}");
    crate::Played { failed: std::env::var_os("NX_DEAD").is_some(), at: p.start + 40, len: if p.stream { 0 } else { 600 } }
}
