//! The part with the network and the fingerprints of games: the firmware's own code (host/ra.c). On a computer it is
//! played: $NX_RA is the name of who is logged in.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Mutex;

/// What it does now: the English word of the firmware, the detail, how much of how much.
pub static NOW: Mutex<(String, String, i32, i32)> = Mutex::new((String::new(), String::new(), 0, 0));
pub static STOP: AtomicBool = AtomicBool::new(false);

fn say(what: &str, detail: &str, done: i32, all: i32) {
    if let Ok(mut n) = NOW.lock() {
        *n = (what.into(), detail.into(), done, all);
    }
}
pub fn stopped() -> bool {
    STOP.load(Relaxed)
}
#[derive(Clone, Debug, Default)]
pub struct Console {
    pub folder: String,
    pub name: String,
    pub done: i32,
    pub all: i32,
}

#[cfg(target_arch = "aarch64")]
mod sys {
    use super::*;
    use std::ffi::{c_char, CStr, CString};
    extern "C" {
        fn ra_start();
        fn ra_user(name: *mut c_char, size: i32) -> i32;
        fn ra_login(user: *const c_char, password: *const c_char) -> i32;
        fn ra_logout();
        fn ra_erase();
        fn ra_sync(out: *mut i32) -> i32;
        fn ra_download(folder: *const c_char, text: *mut c_char, size: i32);
        fn ra_consoles();
        fn ra_get(what: i32) -> i32;
        fn ra_set(what: i32, v: i32);
    }
    static FOUND: Mutex<Vec<Console>> = Mutex::new(Vec::new());
    fn s(p: *const c_char) -> String {
        if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() }
    }
    #[no_mangle]
    extern "C" fn ra_progress(what: *const c_char, detail: *const c_char, done: i32, all: i32) {
        say(&s(what), &s(detail), done, all);
    }
    #[no_mangle]
    extern "C" fn ra_stopped() -> i32 {
        stopped() as i32
    }
    #[no_mangle]
    extern "C" fn ra_console(folder: *const c_char, name: *const c_char, done: i32, all: i32) {
        FOUND.lock().unwrap().push(Console { folder: s(folder), name: s(name), done, all });
    }
    pub fn start() {
        unsafe { ra_start() }
    }
    pub fn user() -> Option<String> {
        let mut b = [0u8; 128];
        let on = unsafe { ra_user(b.as_mut_ptr().cast(), b.len() as i32) } != 0;
        on.then(|| s(b.as_ptr().cast()))
    }
    pub fn login(u: &str, p: &str) -> i32 {
        let (Ok(u), Ok(p)) = (CString::new(u), CString::new(p)) else { return 1 };
        unsafe { ra_login(u.as_ptr(), p.as_ptr()) }
    }
    pub fn logout() {
        unsafe { ra_logout() }
    }
    pub fn erase() {
        unsafe { ra_erase() }
    }
    pub fn sync() -> (i32, [i32; 3]) {
        let mut o = [0; 3];
        (unsafe { ra_sync(o.as_mut_ptr()) }, o)
    }
    pub fn download(folder: Option<&str>) -> String {
        let f = folder.and_then(|f| CString::new(f).ok());
        let mut b = vec![0u8; 600];
        unsafe { ra_download(f.as_ref().map_or(std::ptr::null(), |f| f.as_ptr()), b.as_mut_ptr().cast(), b.len() as i32) };
        s(b.as_ptr().cast())
    }
    pub fn consoles() -> Vec<Console> {
        FOUND.lock().unwrap().clear();
        unsafe { ra_consoles() };
        std::mem::take(&mut *FOUND.lock().unwrap())
    }
    pub fn get(w: i32) -> i32 {
        unsafe { ra_get(w) }
    }
    pub fn set(w: i32, v: i32) {
        unsafe { ra_set(w, v) }
    }
}
#[cfg(not(target_arch = "aarch64"))]
mod sys {
    use super::*;
    static USER: Mutex<Option<String>> = Mutex::new(None);
    static SET: Mutex<[i32; 5]> = Mutex::new([1, 1, 3, 1, 0]);
    fn wait(ms: u64) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    pub fn start() {
        *USER.lock().unwrap() = std::env::var("NX_RA").ok();
    }
    pub fn user() -> Option<String> {
        USER.lock().unwrap().clone()
    }
    pub fn login(u: &str, p: &str) -> i32 {
        wait(100);
        match p {
            "wrong" => 1,
            "nonet" => 2,
            _ => {
                *USER.lock().unwrap() = Some(u.into());
                0
            }
        }
    }
    pub fn logout() {
        *USER.lock().unwrap() = None;
    }
    pub fn erase() {}
    pub fn sync() -> (i32, [i32; 3]) {
        say("send", "", 1, 2);
        wait(100);
        (0, [2, 0, 1])
    }
    pub fn download(folder: Option<&str>) -> String {
        for i in 1..5 {
            if stopped() {
                return "Cancelled\n1 fetched, 0 already cached, 0 not in RA, 0 failed".into();
            }
            say("Downloading badges", &format!("{} - badge 8/70 ({i}/4)", folder.unwrap_or("Comix Zone")), i * 25, 100);
            wait(60);
        }
        "Done\n3 fetched, 12 already cached, 2 not in RA, 1 failed".into()
    }
    pub fn consoles() -> Vec<Console> {
        let mut v: Vec<Console> = vec![];
        for g in roms::all() {
            match v.iter_mut().find(|c| c.name == g.console) {
                Some(c) => c.all += 1,
                None => v.push(Console { folder: format!("{} ({})", g.console, g.tag), name: g.console, done: 1, all: 1 }),
            }
        }
        v
    }
    pub fn get(w: i32) -> i32 {
        SET.lock().unwrap()[w as usize]
    }
    pub fn set(w: i32, v: i32) {
        SET.lock().unwrap()[w as usize] = v;
    }
}
pub use sys::*;
