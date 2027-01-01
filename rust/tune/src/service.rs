//! The firmware's music service (musicplayerd): it plays, and goes on when the app is closed. Here is its protocol
//! (music_service_protocol.h, version 10) over a Unix socket, in a thread of its own: opening a file or a station
//! takes the service up to a few seconds, and the screen must not wait.
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const MAGIC: u32 = 0x4e58_4d50;
const VERSION: u16 = 10;
const VIS: usize = 1024;
const REPLY: usize = 4 + 128 + 5084;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    #[default]
    None,
    Local,
    Radio,
    Podcast,
}
#[derive(Clone, Debug, Default)]
pub struct Snap {
    pub connected: bool,
    pub playing: bool,
    pub source: Source,
    /// Radio: 0 stopped, 1 connecting, 2 filling, 3 playing, 4 failed.
    pub radio: i32,
    pub pos: i64, // ms
    pub len: i64,
    pub speed: f32,
    pub shuffle: bool,
    pub repeat: bool,
    pub index: usize,
    pub count: usize,
    pub vinyl: i32,
    pub file: PathBuf,
    pub queue: PathBuf,
    pub art: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub feed: String,
    pub guid: String,
    pub wave: Vec<i16>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// A list of files (.m3u) from this one.
    Queue(PathBuf, usize),
    Radio(String),
    Select(usize),
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    Seek(i64),
    Shuffle(bool),
    Repeat(bool),
    Speed(f32),
    Vinyl(i32),
}

fn text(s: &str, n: usize) -> Option<Vec<u8>> {
    // cut names would open something else
    if s.len() >= n || s.contains('\0') {
        return None;
    }
    let mut b = s.as_bytes().to_vec();
    b.resize(n, 0);
    Some(b)
}
fn frame(c: &Cmd) -> Option<(u16, Vec<u8>)> {
    let int = |v: i64| (v.clamp(0, i32::MAX as i64) as i32).to_ne_bytes().to_vec();
    Some(match c {
        Cmd::Queue(p, i) => {
            let mut b = text(p.to_str()?, 512)?;
            b.extend((*i as i32).to_ne_bytes());
            (16, b)
        }
        Cmd::Radio(u) => (14, text(u, 512)?),
        Cmd::Select(i) => (3, int(*i as i64)),
        Cmd::Play => (4, vec![]),
        Cmd::Pause => (5, vec![]),
        Cmd::Stop => (6, vec![]),
        Cmd::Toggle => (7, vec![]),
        Cmd::Next => (8, vec![]),
        Cmd::Previous => (9, vec![]),
        Cmd::Seek(ms) => (10, int(*ms)),
        Cmd::Repeat(on) => (11, int(*on as i64)),
        Cmd::Shuffle(on) => (17, int(*on as i64)),
        Cmd::Speed(v) => (20, v.to_ne_bytes().to_vec()),
        Cmd::Vinyl(v) => (25, int(*v as i64)),
    })
}

fn parse(b: &[u8]) -> Snap {
    let b = &b[132..];
    let i = |o: usize| i32::from_ne_bytes(b[o..o + 4].try_into().unwrap());
    let s = |o: usize, n: usize| {
        let v = &b[o..o + n];
        String::from_utf8_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(n)]).trim().to_string()
    };
    let path = |o: usize| {
        let v = &b[o..o + 512];
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(&v[..v.iter().position(|c| *c == 0).unwrap_or(512)]))
    };
    Snap {
        connected: true,
        playing: i(0) == 1,
        pos: i(8) as i64,
        len: i(12) as i64,
        repeat: i(20) != 0,
        shuffle: i(24) != 0,
        speed: f32::from_ne_bytes(b[28..32].try_into().unwrap()),
        source: match i(48) {
            1 => Source::Local,
            2 => Source::Radio,
            3 => Source::Podcast,
            _ => Source::None,
        },
        radio: i(56),
        count: i(72).max(0) as usize,
        index: i(76).max(0) as usize,
        wave: b[88..88 + VIS * 2].chunks_exact(2).map(|c| i16::from_ne_bytes([c[0], c[1]])).collect(),
        art: path(2136),
        file: path(2648),
        queue: path(3160),
        title: s(3672, 256),
        artist: s(3928, 256),
        album: s(4184, 256),
        feed: s(4440, 512),
        guid: s(4952, 128),
        vinyl: i(5080),
    }
}

fn ask(s: &mut UnixStream, cmd: u16, body: &[u8], ms: u64) -> std::io::Result<(i32, Snap)> {
    s.set_read_timeout(Some(Duration::from_millis(ms)))?;
    s.set_write_timeout(Some(Duration::from_millis(ms)))?;
    let head = |len: usize| {
        let mut h = MAGIC.to_ne_bytes().to_vec();
        h.extend(VERSION.to_ne_bytes());
        h.extend(cmd.to_ne_bytes());
        h.extend(1u32.to_ne_bytes());
        h.extend((len as u32).to_ne_bytes());
        h
    };
    let mut f = head(body.len());
    f.extend(body);
    s.write_all(&f)?;
    let mut h = [0; 16];
    s.read_exact(&mut h)?;
    if h != head(REPLY)[..] {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut r = vec![0; REPLY];
    s.read_exact(&mut r)?;
    Ok((i32::from_ne_bytes(r[..4].try_into().unwrap()), parse(&r)))
}

struct Shared {
    snap: Snap,
    failed: bool,
    waiting: usize,
}
pub struct Service {
    tx: Sender<Cmd>,
    sh: Arc<Mutex<Shared>>,
}

fn start(daemon: &Path) {
    use std::process::{Command, Stdio};
    // through a shell in the background: the service must not be a child of the app
    let _ = Command::new("setsid")
        .args(["sh", "-c", "exec 3>&- 4>&- 5>&-; \"$0\" >/dev/null 2>&1 &"])
        .arg(daemon)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

impl Default for Service {
    fn default() -> Self {
        Self::new()
    }
}
impl Service {
    pub fn new() -> Service {
        let (tx, rx) = channel::<Cmd>();
        let sh = Arc::new(Mutex::new(Shared { snap: Snap::default(), failed: false, waiting: 0 }));
        let out = sh.clone();
        let sock = std::env::var("NX_MUSIC_SOCKET").unwrap_or_else(|_| "/tmp/trimui_music/control.sock".into());
        let daemon = kit::card().join(".system/bin/musicplayerd.elf");
        std::thread::spawn(move || {
            let mut con: Option<UnixStream> = None;
            let (mut next_start, mut pause) = (Instant::now(), 1);
            loop {
                let cmd = match rx.recv_timeout(Duration::from_millis(40)) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                // a command waits for the service to start; a cold one needs about a second
                let until = Instant::now() + Duration::from_secs(if cmd.is_some() { 6 } else { 0 });
                while con.is_none() {
                    con = UnixStream::connect(&sock).ok();
                    if con.is_none() {
                        if Instant::now() >= next_start && daemon.exists() {
                            start(&daemon);
                            next_start = Instant::now() + Duration::from_secs(pause);
                            pause = (pause * 2).min(30);
                        }
                        std::thread::sleep(Duration::from_millis(150));
                        if Instant::now() >= until {
                            break;
                        }
                    }
                }
                let r = match (&mut con, &cmd) {
                    (None, _) => None,
                    (Some(s), None) => ask(s, 1, &[], 1000).ok(),
                    (Some(s), Some(c)) => match frame(c) {
                        Some((n, b)) => ask(s, n, &b, 8000).ok(),
                        None => ask(s, 1, &[], 1000).ok().map(|r| (-1, r.1)),
                    },
                };
                let mut o = out.lock().unwrap();
                if cmd.is_some() {
                    o.waiting -= 1;
                    o.failed = r.as_ref().is_none_or(|r| r.0 != 0);
                }
                match r {
                    Some((_, s)) => {
                        o.snap = s;
                        pause = 1;
                    }
                    None => {
                        o.snap = Snap::default();
                        con = None;
                    }
                }
            }
        });
        Service { tx, sh }
    }
    pub fn send(&self, c: Cmd) {
        self.sh.lock().unwrap().waiting += 1;
        let _ = self.tx.send(c);
    }
    pub fn snap(&self) -> Snap {
        self.sh.lock().unwrap().snap.clone()
    }
    /// Commands are still on their way.
    pub fn busy(&self) -> bool {
        self.sh.lock().unwrap().waiting > 0
    }
    /// The last command did not work out. True once.
    pub fn failed(&self) -> bool {
        std::mem::take(&mut self.sh.lock().unwrap().failed)
    }
}

/// How many tracks the service takes.
pub const QUEUE: usize = 500;
/// Plays `files` from `at`: writes the list next to the service's own things.
pub fn play_files(s: &Service, name: &str, files: &[PathBuf], at: usize) -> bool {
    let from = if files.len() <= QUEUE { 0 } else { at.saturating_sub(100).min(files.len() - QUEUE) };
    let mut t = String::from("#EXTM3U\n");
    for f in &files[from..files.len().min(from + QUEUE)] {
        t += &f.to_string_lossy();
        t.push('\n');
    }
    let p = crate::state().join(name);
    if !crate::save(&p, &t) {
        return false;
    }
    s.send(Cmd::Queue(p, at - from));
    s.send(Cmd::Play);
    true
}
/// Before a video: the music waits. True when it was playing.
pub fn hush() -> bool {
    let sock = std::env::var("NX_MUSIC_SOCKET").unwrap_or_else(|_| "/tmp/trimui_music/control.sock".into());
    let Ok(mut s) = UnixStream::connect(sock) else { return false };
    match ask(&mut s, 1, &[], 1000) {
        Ok((_, n)) if n.playing => ask(&mut s, 5, &[], 3000).is_ok(),
        _ => false,
    }
}
