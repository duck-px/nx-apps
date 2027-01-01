//! The device: everything goes through host/host.c.
use crate::{App, G, K};
use std::ffi::{c_char, CStr, CString};

#[repr(C)]
#[derive(Default)]
struct Frame {
    pressed: u32,
    repeated: u32,
    held: u32,
    released: u32,
    accent: u32,
    light: i32,
    battery: i32,
    charging: i32,
    wifi: i32,
    xbox: i32,
    indicator: i32,
    level: i32,
    redraw: i32,
    quit: i32,
}
#[repr(C)]
struct PlayC {
    path: *const c_char,
    title: *const c_char,
    key: *const c_char,
    subs: [*const c_char; 8],
    sub_count: i32,
    inner_subs: i32,
    start: i32,
    stream: i32,
}
extern "C" {
    fn nx_frame(f: *mut Frame);
    fn nx_present(rgba: *const u8);
    fn nx_idle();
    fn nx_keyboard(title: *const c_char, initial: *const c_char, out: *mut c_char, size: i32) -> i32;
    fn nx_stay_awake(on: i32);
    fn nx_play(p: *const PlayC, at: *mut i32, len: *mut i32) -> i32;
}

// BTN_ID_* of the firmware's defines.h
const KEYS: [(u32, K, bool); 15] = [
    (0, K::Up, true),
    (1, K::Down, true),
    (2, K::Left, true),
    (3, K::Right, true),
    (4, K::A, false),
    (5, K::B, false),
    (6, K::X, false),
    (7, K::Y, false),
    (8, K::Start, false),
    (9, K::Select, false),
    (10, K::L1, true),
    (11, K::R1, true),
    (12, K::L2, false),
    (13, K::R2, false),
    (18, K::Menu, false),
];

fn status(g: &mut G, f: &Frame) {
    let light = f.light != 0;
    if g.light != light || g.accent != f.accent {
        g.set_theme(light, f.accent);
    }
    let s = (f.battery, f.charging != 0, f.wifi != 0, f.indicator, f.level);
    if (g.battery, g.charging, g.wifi, g.indicator, g.level) != s {
        (g.battery, g.charging, g.wifi, g.indicator, g.level) = s;
        g.dirty = true;
    }
    g.xbox = f.xbox != 0;
}

pub fn first(g: &mut G) {
    let mut f = Frame::default();
    unsafe { nx_frame(&mut f) };
    status(g, &f);
}

pub fn run(g: &mut G, app: &mut dyn App) {
    let mut f = Frame::default();
    g.dirty = true;
    while !g.quit {
        unsafe { nx_frame(&mut f) };
        if f.quit != 0 {
            break;
        }
        status(g, &f);
        g.held = f.held;
        for (id, k, rep) in KEYS {
            if (f.pressed >> id & 1) != 0 || (rep && (f.repeated >> id & 1) != 0) {
                app.key(g, k);
                g.dirty = true;
            }
        }
        if app.tick(g) || f.redraw != 0 || g.minute_changed() {
            g.dirty = true;
        }
        if g.quit {
            break;
        }
        unsafe {
            if g.dirty {
                g.dirty = false;
                app.draw(g);
                nx_present(g.pixels().as_ptr());
            } else {
                nx_idle();
            }
        }
    }
}

pub fn keyboard(title: &str, initial: &str) -> Option<String> {
    let (t, i) = (CString::new(title).ok()?, CString::new(initial).ok()?);
    let mut out = [0u8; 1024];
    unsafe {
        if nx_keyboard(t.as_ptr(), i.as_ptr(), out.as_mut_ptr().cast(), out.len() as i32) == 0 {
            return None;
        }
        Some(CStr::from_ptr(out.as_ptr().cast()).to_string_lossy().into_owned())
    }
}
pub fn stay_awake(on: bool) {
    unsafe { nx_stay_awake(on as i32) }
}
pub fn play(p: &crate::Play) -> crate::Played {
    let c = |s: &str| CString::new(s).unwrap_or_default();
    let (path, title, key) = (c(&p.path), c(&p.title), c(&p.key));
    let subs: Vec<CString> = p.subs.iter().take(8).map(|s| c(&s.to_string_lossy())).collect();
    let mut a = PlayC {
        path: path.as_ptr(),
        title: title.as_ptr(),
        key: key.as_ptr(),
        subs: [std::ptr::null(); 8],
        sub_count: subs.len() as i32,
        inner_subs: p.inner_subs as i32,
        start: p.start as i32,
        stream: p.stream as i32,
    };
    subs.iter().zip(&mut a.subs).for_each(|(s, a)| *a = s.as_ptr());
    let (mut at, mut len) = (0, 0);
    let ok = unsafe { nx_play(&a, &mut at, &mut len) };
    crate::Played { failed: ok == 0, at: at.max(0) as u32, len: len.max(0) as u32 }
}
