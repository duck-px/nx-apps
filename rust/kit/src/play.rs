//! Videos and streams: played by the firmware's ffplay over the whole screen; a frame or the length of one by its
//! ffmpeg, in a thread with a low priority.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Default, Clone, Debug)]
pub struct Play {
    pub path: String,
    pub title: String,
    pub subs: Vec<PathBuf>,
    /// The subtitles are inside the file.
    pub inner_subs: bool,
    pub start: u32,
    pub stream: bool,
    /// ClearKey of a DASH stream.
    pub key: String,
}
#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Played {
    pub failed: bool,
    /// Where it was left, and the length, seconds; streams have neither.
    pub at: u32,
    pub len: u32,
}
/// Returns when the video is closed.
pub fn play(p: &Play) -> Played {
    crate::sys::play(p)
}

fn ffmpeg() -> Command {
    let own = "/usr/bin/ffmpeg"; // the stock one of the console
    let mut c = Command::new("nice");
    c.args(["-n", "15", if Path::new(own).exists() { own } else { "ffmpeg" }, "-nostdin", "-hide_banner"]);
    c.stdin(Stdio::null()).stdout(Stdio::null());
    c
}
#[derive(Default, Clone, Debug, PartialEq)]
pub struct Probe {
    pub sec: u32,
    pub video: String, // the codec
    pub subs: bool,
}
pub fn probe(f: &Path) -> Probe {
    let o = ffmpeg().arg("-i").arg(f).stderr(Stdio::piped()).output();
    o.map(|o| parse(&String::from_utf8_lossy(&o.stderr))).unwrap_or_default()
}
fn parse(t: &str) -> Probe {
    let mut p = Probe::default();
    for l in t.lines().map(str::trim) {
        if let Some(d) = l.strip_prefix("Duration: ") {
            let d = d.split([',', '.']).next().unwrap_or("");
            p.sec = d.split(':').try_fold(0u32, |a, x| x.parse::<u32>().ok().map(|x| a * 60 + x)).unwrap_or(0);
        }
        if l.starts_with("Stream #") {
            if let (Some(v), true) = (l.split("Video: ").nth(1), p.video.is_empty()) {
                p.video = v.split([' ', ',']).next().unwrap_or("").into();
            }
            p.subs |= l.contains("Subtitle: ");
        }
    }
    p
}
/// One frame as a JPEG no wider than `w`, in `limit` seconds or until `stop`. False: there is none.
pub fn frame(from: &str, at: u32, w: u32, limit: u64, to: &Path, stop: &dyn Fn() -> bool) -> bool {
    let tmp = to.with_extension("new");
    let mut c = ffmpeg();
    c.args(["-loglevel", "error"]);
    if from.starts_with("http") {
        c.args(["-user_agent", "Mozilla/5.0", "-analyzeduration", "2000000", "-probesize", "1500000"]);
    }
    if at > 0 {
        c.args(["-ss", &at.to_string()]);
    }
    c.args(["-i", from, "-an", "-sn", "-frames:v", "1", "-vf", &format!("scale='min({w},iw)':-2")]);
    c.args(["-c:v", "mjpeg", "-q:v", "4", "-f", "image2", "-update", "1", "-y"]).arg(&tmp).stderr(Stdio::null());
    let Ok(mut ch) = c.spawn() else { return false };
    let end = std::time::Instant::now() + std::time::Duration::from_secs(limit);
    let ok = loop {
        match ch.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if std::time::Instant::now() < end && !stop() => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => {
                let _ = ch.kill();
                let _ = ch.wait();
                break false;
            }
        }
    };
    let ok = ok && std::fs::metadata(&tmp).is_ok_and(|m| m.len() > 200) && std::fs::rename(&tmp, to).is_ok();
    if !ok {
        let _ = std::fs::remove_file(&tmp);
    }
    ok
}
/// A name for a file made of `s`: 16 hex digits.
pub fn hash(s: &str) -> String {
    format!("{:016x}", s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probe_words() {
        let t = "Input #0, matroska\n  Duration: 01:02:03.45, start: 0\n  Stream #0:0(rus): Video: hevc (Main), yuv420p\n  Stream #0:1: Audio: aac\n  Stream #0:2(rus): Subtitle: subrip (default)\n";
        assert_eq!(parse(t), Probe { sec: 3723, video: "hevc".into(), subs: true });
        assert_eq!(parse("Duration: N/A, bitrate"), Probe::default());
    }
}
