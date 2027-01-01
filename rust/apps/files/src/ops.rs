//! Copying, moving and deleting in the background, with progress and a way to stop.
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Job {
    Copy,
    Move,
    Delete,
}

#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub stop: AtomicBool,
    pub name: Mutex<String>,
    /// Set at the very end: Ok or what went wrong.
    pub end: Mutex<Option<Result<(), String>>>,
}

pub fn start(job: Job, what: Vec<PathBuf>, to: PathBuf) -> Arc<Progress> {
    let p = Arc::new(Progress::default());
    let q = p.clone();
    std::thread::spawn(move || {
        let r = run(job, &what, &to, &q);
        // the card is often pulled right after: everything must be on it
        unsafe { sync() };
        *q.end.lock().unwrap() = Some(r);
    });
    p
}
extern "C" {
    fn sync();
}

fn why(e: &io::Error, p: &Path) -> String {
    let n = name(p);
    match e.raw_os_error() {
        Some(28) => "На карте не хватает места".into(),
        Some(30) => "Карта открыта только для чтения".into(),
        Some(13 | 1) => format!("Нет доступа: {n}"),
        Some(2) => format!("Файл не найден: {n}"),
        _ if e.kind() == io::ErrorKind::Interrupted => "Остановлено".into(),
        _ => format!("Не получилось: {n}"),
    }
}
pub fn name(p: &Path) -> String {
    p.file_name().unwrap_or(p.as_os_str()).to_string_lossy().into_owned()
}

/// Bytes in a file or a folder; links are not followed.
pub fn size_of(p: &Path, stop: &AtomicBool) -> u64 {
    let Ok(m) = fs::symlink_metadata(p) else { return 0 };
    if !m.is_dir() || stop.load(Relaxed) {
        return if m.is_file() { m.len() } else { 0 };
    }
    fs::read_dir(p).map_or(0, |d| d.flatten().map(|e| size_of(&e.path(), stop)).sum())
}

fn run(job: Job, what: &[PathBuf], to: &Path, p: &Progress) -> Result<(), String> {
    for w in what {
        *p.name.lock().unwrap() = name(w);
        let dst = to.join(name(w));
        if job != Job::Delete {
            if to.starts_with(w) {
                return Err(format!("Папку нельзя положить в саму себя: {}", name(w)));
            }
            if dst == *w {
                if job == Job::Move {
                    continue;
                }
                return Err(format!("Уже лежит здесь: {}", name(w)));
            }
        }
        // the same card: only the name changes
        if job == Job::Move && fs::symlink_metadata(&dst).is_err() && fs::rename(w, &dst).is_ok() {
            continue;
        }
        if job != Job::Delete {
            p.total.fetch_add(size_of(w, &p.stop), Relaxed);
            copy(w, &dst, p).map_err(|e| why(&e, w))?;
        }
        if job != Job::Copy {
            remove(w, p).map_err(|e| why(&e, w))?;
        }
    }
    Ok(())
}

fn stopped(p: &Progress) -> io::Result<()> {
    if p.stop.load(Relaxed) { Err(io::ErrorKind::Interrupted.into()) } else { Ok(()) }
}

fn copy(a: &Path, b: &Path, p: &Progress) -> io::Result<()> {
    stopped(p)?;
    let m = fs::symlink_metadata(a)?;
    if m.is_dir() {
        if !b.is_dir() {
            fs::create_dir(b)?;
        }
        for e in fs::read_dir(a)? {
            let e = e?;
            copy(&e.path(), &b.join(e.file_name()), p)?;
        }
        return Ok(());
    }
    if m.file_type().is_symlink() {
        let _ = fs::remove_file(b);
        return symlink(fs::read_link(a)?, b);
    }
    if let Ok(n) = fs::metadata(b) {
        if (n.dev(), n.ino()) == (m.dev(), m.ino()) {
            return Ok(());
        }
    }
    // the old file goes only when the new one is whole
    let part = b.with_file_name(format!(".{}.part", name(b)));
    let r = (|| {
        let (mut i, mut o) = (fs::File::open(a)?, fs::File::create(&part)?);
        let mut buf = vec![0; 1 << 18];
        loop {
            stopped(p)?;
            let n = i.read(&mut buf)?;
            if n == 0 {
                break;
            }
            o.write_all(&buf[..n])?;
            p.done.fetch_add(n as u64, Relaxed);
        }
        let _ = fs::set_permissions(&part, fs::Permissions::from_mode(m.permissions().mode()));
        if let Ok(t) = m.modified() {
            let _ = o.set_modified(t);
        }
        o.sync_all()?;
        fs::rename(&part, b)
    })();
    if r.is_err() {
        let _ = fs::remove_file(&part);
    }
    r
}

fn remove(a: &Path, p: &Progress) -> io::Result<()> {
    stopped(p)?;
    if fs::symlink_metadata(a)?.is_dir() {
        for e in fs::read_dir(a)? {
            remove(&e?.path(), p)?;
        }
        fs::remove_dir(a)
    } else {
        fs::remove_file(a)
    }
}

/// Free and all bytes where the path is.
pub fn space(p: &Path) -> Option<(u64, u64)> {
    let o = std::process::Command::new("df").arg("-Pk").arg(p).output().ok()?;
    let t = String::from_utf8_lossy(&o.stdout).into_owned();
    let f: Vec<&str> = t.lines().nth(1)?.split_whitespace().collect();
    let n = f.len();
    Some((f.get(n.checked_sub(3)?)?.parse::<u64>().ok()? * 1024, f.get(n.checked_sub(5)?)?.parse::<u64>().ok()? * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nxfiles-{n}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a/sub")).unwrap();
        fs::create_dir_all(d.join("b")).unwrap();
        fs::write(d.join("a/one.txt"), "one").unwrap();
        fs::write(d.join("a/sub/two.txt"), "two!").unwrap();
        d
    }
    fn go(j: Job, w: &[PathBuf], to: &Path) -> Result<(), String> {
        run(j, w, to, &Progress::default())
    }
    #[test]
    fn copies_and_moves() {
        let d = dir("cp");
        go(Job::Copy, &[d.join("a")], &d.join("b")).unwrap();
        assert_eq!(fs::read_to_string(d.join("b/a/sub/two.txt")).unwrap(), "two!");
        // over an existing one: replaced
        fs::write(d.join("a/one.txt"), "new").unwrap();
        go(Job::Copy, &[d.join("a/one.txt")], &d.join("b/a")).unwrap();
        assert_eq!(fs::read_to_string(d.join("b/a/one.txt")).unwrap(), "new");
        go(Job::Move, &[d.join("a/one.txt")], &d.join("b")).unwrap();
        assert!(!d.join("a/one.txt").exists() && d.join("b/one.txt").exists());
        // a folder into a folder of the same name: joined, the source gone
        go(Job::Move, &[d.join("a")], &d.join("b")).unwrap();
        assert!(!d.join("a").exists() && d.join("b/a/one.txt").exists());
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn refuses() {
        let d = dir("no");
        assert!(go(Job::Copy, &[d.join("a")], &d.join("a/sub")).is_err());
        assert!(go(Job::Move, &[d.join("a")], &d.join("a")).is_err());
        assert!(go(Job::Copy, &[d.join("a/one.txt")], &d.join("a")).is_err());
        go(Job::Move, &[d.join("a/one.txt")], &d.join("a")).unwrap(); // to where it is: nothing to do
        assert!(d.join("a/one.txt").exists());
        assert!(go(Job::Delete, &[d.join("none")], Path::new("")).is_err());
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn deletes_links_not_targets() {
        let d = dir("rm");
        symlink(d.join("a"), d.join("b/link")).unwrap();
        go(Job::Delete, &[d.join("b")], Path::new("")).unwrap();
        assert!(!d.join("b").exists() && d.join("a/sub/two.txt").exists());
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn stops_without_rubbish() {
        let d = dir("st");
        let p = Progress::default();
        p.stop.store(true, Relaxed);
        assert_eq!(run(Job::Copy, &[d.join("a/one.txt")], &d.join("b"), &p), Err("Остановлено".into()));
        assert_eq!(fs::read_dir(d.join("b")).unwrap().count(), 0);
        fs::remove_dir_all(d).unwrap();
    }
}
