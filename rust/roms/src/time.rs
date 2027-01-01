//! The time played: the launcher's own database (game_logs.sqlite, libgametimedb).
use std::ffi::{c_char, c_int, c_void, CStr, CString};

#[cfg(not(target_arch = "aarch64"))]
extern crate libsqlite3_sys as _;
extern "C" {
    fn sqlite3_open_v2(name: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, n: c_int, st: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_step(st: *mut c_void) -> c_int;
    fn sqlite3_finalize(st: *mut c_void) -> c_int;
    fn sqlite3_column_int64(st: *mut c_void, i: c_int) -> i64;
    fn sqlite3_column_text(st: *mut c_void, i: c_int) -> *const c_char;
    fn sqlite3_bind_int64(st: *mut c_void, i: c_int, v: i64) -> c_int;
}
const ROW: c_int = 100;
const DONE: c_int = 101;

struct Db(*mut c_void);
impl Drop for Db {
    fn drop(&mut self) {
        unsafe { sqlite3_close(self.0) };
    }
}
impl Db {
    fn open(write: bool) -> Option<Db> {
        let f = CString::new(kit::shared().join("game_logs.sqlite").to_str()?).ok()?;
        let mut p = std::ptr::null_mut();
        // never makes a new file
        let r = unsafe { sqlite3_open_v2(f.as_ptr(), &mut p, if write { 2 } else { 1 }, std::ptr::null()) };
        let db = Db(p);
        if r != 0 {
            return None;
        }
        unsafe { sqlite3_busy_timeout(db.0, 1500) };
        Some(db)
    }
    /// True when it ran to the end.
    fn each(&self, sql: &str, args: &[i64], mut row: impl FnMut(&Row)) -> bool {
        let Ok(q) = CString::new(sql) else { return false };
        let mut st = std::ptr::null_mut();
        unsafe {
            if sqlite3_prepare_v2(self.0, q.as_ptr(), -1, &mut st, std::ptr::null_mut()) != 0 {
                return false;
            }
            for (i, a) in args.iter().enumerate() {
                sqlite3_bind_int64(st, i as c_int + 1, *a);
            }
            let end = loop {
                match sqlite3_step(st) {
                    ROW => row(&Row(st)),
                    r => break r,
                }
            };
            sqlite3_finalize(st);
            end == DONE
        }
    }
}
struct Row(*mut c_void);
impl Row {
    fn int(&self, i: c_int) -> i64 {
        unsafe { sqlite3_column_int64(self.0, i) }
    }
    fn text(&self, i: c_int) -> String {
        unsafe {
            let p = sqlite3_column_text(self.0, i);
            if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Played {
    pub id: i64,
    pub name: String,
    pub file: String, // under Roms
    pub times: u64,
    pub sec: u64,
    pub first: i64,
    pub last: i64,
}
// PortMaster's own launcher is not a game
const REAL: &str = "lower(rom.file_path) NOT LIKE '%portmaster.sh' AND lower(rom.file_path) NOT LIKE '%portmaster.pak%'";

/// The most played first. None: there is no database to read.
pub fn played() -> Option<Vec<Played>> {
    let db = Db::open(false)?;
    let mut v = Vec::new();
    let q = format!(
        "SELECT rom.id, rom.name, rom.file_path, COUNT(p.ROWID), SUM(p.play_time), MIN(p.created_at), MAX(p.created_at) \
         FROM rom JOIN play_activity p ON rom.id = p.rom_id WHERE {REAL} GROUP BY rom.id HAVING SUM(p.play_time) > 0 ORDER BY 5 DESC, 7 DESC"
    );
    db.each(&q, &[], |r| {
        v.push(Played { id: r.int(0), name: r.text(1), file: r.text(2), times: r.int(3) as u64, sec: r.int(4) as u64, first: r.int(5), last: r.int(6) })
    })
    .then_some(v)
}
/// Seconds of each stretch of play since then: (began, how long).
pub fn since(t: i64) -> Vec<(i64, u64)> {
    let mut v = Vec::new();
    if let Some(db) = Db::open(false) {
        db.each(
            &format!("SELECT p.created_at, p.play_time FROM play_activity p JOIN rom ON rom.id = p.rom_id WHERE p.play_time > 0 AND p.created_at >= ? AND {REAL}"),
            &[t],
            |r| v.push((r.int(0), r.int(1) as u64)),
        );
    }
    v
}
/// The record of a game goes; the game stays.
pub fn forget(id: i64) -> bool {
    let Some(db) = Db::open(true) else { return false };
    db.each("DELETE FROM play_activity WHERE rom_id = ?", &[id], |_| {}) && db.each("DELETE FROM rom WHERE id = ?", &[id], |_| {})
}
