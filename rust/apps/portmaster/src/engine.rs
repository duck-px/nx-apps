//! PortMaster's engine: pak/ports.py in PortMaster's Python. $NX_PM_DIR is its folder; its libraries are only for
//! it, so the paths come in variables of their own.
use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

#[derive(Deserialize, Clone, Default, Debug)]
pub struct Port {
    pub name: String, // "apotris.zip"
    pub title: String,
    pub text: String,
    pub need: String,
    pub genres: Vec<String>,
    pub ready: bool, // nothing of one's own is needed
    pub stores: Vec<String>,
    pub size: u64,
    pub state: u8, // 0 no, 1 on the card, 2 there is a newer one
    pub script: String,
    pub folder: String,
    pub shot: PathBuf,
    pub url: String,
}
#[derive(Debug, PartialEq)]
pub enum Say {
    Progress { unpack: bool, done: u64, all: u64 },
    List,
    End { code: u8, what: String, why: String },
    Gone,
}
pub struct Engine {
    child: Child,
    to: Option<ChildStdin>,
    pub rx: Receiver<Say>,
}
pub fn dir() -> PathBuf {
    std::env::var_os("NX_PM_DIR").map(Into::into).unwrap_or_else(|| kit::card().join("Emus/shared/PortMaster"))
}
pub fn list_file() -> PathBuf {
    dir().join("config/nx_catalog.json")
}
pub fn list() -> Option<Vec<Port>> {
    let mut v: Vec<Port> = serde_json::from_slice(&std::fs::read(list_file()).ok()?).ok()?;
    v.sort_by(|a, b| kit::natural(&a.title, &b.title));
    Some(v)
}
pub fn parse(l: &str) -> Option<Say> {
    let mut w = l.split('\t');
    Some(match w.next()? {
        "progress" => Say::Progress { unpack: w.next()? == "unpack", done: w.next()?.parse().ok()?, all: w.next()?.parse().ok()? },
        "list" => Say::List,
        "end" => {
            let (code, what) = (w.next()?.parse().ok()?, w.next()?.to_string());
            Say::End { code, what, why: w.nth(1).unwrap_or("").into() }
        }
        _ => return None,
    })
}
impl Engine {
    pub fn start(pak: &Path) -> Option<Engine> {
        let d = dir();
        let py = std::env::var_os("NX_PY").map(PathBuf::from).unwrap_or_else(|| d.join("bin/python3"));
        let mut c = Command::new(py);
        c.arg("-u").arg(pak.join("ports.py")).arg(list_file()).current_dir(&d).env("NX_PM_DIR", &d);
        for (from, to) in [("NX_PM_LD", "LD_LIBRARY_PATH"), ("NX_PM_PATH", "PATH")] {
            if let Some(v) = std::env::var_os(from) {
                c.env(to, v);
            }
        }
        let mut child = c.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
        let (to, out) = (child.stdin.take(), child.stdout.take()?);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(s) = parse(&l) {
                    if tx.send(s).is_err() {
                        return;
                    }
                }
            }
            let _ = tx.send(Say::Gone);
        });
        Some(Engine { child, to, rx })
    }
    pub fn tell(&mut self, s: &str) -> bool {
        self.to.as_mut().is_some_and(|t| writeln!(t, "{s}").and_then(|_| t.flush()).is_ok())
    }
}
impl Drop for Engine {
    /// It ends by itself when nobody talks to it; one that waits for the network is stopped.
    fn drop(&mut self) {
        self.tell("cancel");
        self.to = None;
        for _ in 0..20 {
            if !matches!(self.child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
