//! Does a channel work? (`iptvcheck` of the firmware as a module.) It does when its server answers 2xx within the
//! time limit and sends real content; a playlist is followed to its first stream, which must answer too. HTTPS comes
//! from the system's curl, run directly; only the first kilobytes are read, then curl is stopped.
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread;
use std::time::{Duration, Instant};

const UA: &str = "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0 Safari/537.36";
const READ_LIMIT: usize = 16 * 1024;
const MAX_HOPS: usize = 2; // master playlist -> media playlist -> (enough)

#[derive(Debug)]
struct Reply {
    status: u16,
    location: Option<String>, // the last redirect target, for relative links
    body: Vec<u8>,
}

fn valid_url(u: &str) -> bool {
    (u.starts_with("http://") || u.starts_with("https://"))
        && u.len() < 4096
        && !u.chars().any(|c| c.is_control() || c == ' ')
}

/// One request through curl: headers and the start of the body, at most READ_LIMIT bytes.
fn fetch(url: &str, timeout: u64) -> Result<Reply, String> {
    if !valid_url(url) {
        return Err("bad address".into());
    }
    let mut child = Command::new("curl")
        .args(["-s", "-k", "-L", "--max-redirs", "8", "-m", &timeout.to_string(), "-A", UA])
        .args(["-r", "0-8191", "-D", "-", "-o", "-", "--", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "no curl".to_string())?;
    let mut out = child.stdout.take().ok_or("no output")?;
    let mut data = Vec::with_capacity(READ_LIMIT);
    let mut buf = [0u8; 4096];
    let deadline = Instant::now() + Duration::from_secs(timeout + 1);
    loop {
        match out.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                data.extend_from_slice(&buf[..n]);
                if data.len() >= READ_LIMIT || Instant::now() > deadline {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let _ = child.kill(); // a live stream would go on forever
    let _ = child.wait();
    parse_reply(&data).ok_or_else(|| "no answer".to_string())
}

/// Splits curl's "-D - -o -" output: every hop's headers, then the body.
fn parse_reply(data: &[u8]) -> Option<Reply> {
    let mut pos = 0;
    let mut status = 0u16;
    let mut location = None;
    loop {
        let rest = &data[pos..];
        if !rest.starts_with(b"HTTP/") {
            break;
        }
        let end = find(rest, b"\r\n\r\n").map(|e| (e, 4)).or_else(|| find(rest, b"\n\n").map(|e| (e, 2)));
        let (end, sep) = end?;
        let head = String::from_utf8_lossy(&rest[..end]);
        let mut lines = head.lines();
        if let Some(first) = lines.next() {
            status = first.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
        }
        for l in lines {
            if let Some((k, v)) = l.split_once(':') {
                if k.trim().eq_ignore_ascii_case("location") {
                    location = Some(v.trim().to_string());
                }
            }
        }
        pos += end + sep;
    }
    if status == 0 {
        return None;
    }
    Some(Reply { status, location, body: data[pos..].to_vec() })
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// A link from a playlist, made absolute against the playlist's own address.
fn join(base: &str, rel: &str) -> String {
    let rel = rel.trim();
    if rel.contains("://") {
        return rel.to_string();
    }
    let scheme_end = base.find("://").map(|i| i + 3).unwrap_or(0);
    let scheme = &base[..scheme_end.saturating_sub(3)];
    if let Some(r) = rel.strip_prefix("//") {
        return format!("{}://{}", scheme, r);
    }
    let after = &base[scheme_end..];
    let host_end = after.find('/').map(|i| scheme_end + i).unwrap_or(base.len());
    let origin = &base[..host_end];
    if rel.starts_with('/') {
        return format!("{}{}", origin, rel);
    }
    let path = base.split(['?', '#']).next().unwrap_or(base);
    let dir = match path.rfind('/') {
        Some(i) if i >= host_end => &path[..=i],
        _ => return format!("{}/{}", origin, rel),
    };
    format!("{}{}", dir, rel)
}

fn is_hls(url: &str, body: &str) -> bool {
    url.to_ascii_lowercase().contains(".m3u8") || body.trim_start_matches('\u{feff}').trim_start().starts_with("#EXTM3U")
}

/// The first stream of a master playlist (the line after #EXT-X-STREAM-INF), if it is one.
fn first_variant(body: &str) -> Option<String> {
    let mut want = false;
    for l in body.lines() {
        let l = l.trim();
        if l.starts_with("#EXT-X-STREAM-INF") {
            want = true;
        } else if want && !l.is_empty() && !l.starts_with('#') {
            return Some(l.to_string());
        }
    }
    None
}

fn check(url: &str, timeout: u64) -> Result<(), String> {
    let mut url = url.to_string();
    for hop in 0..=MAX_HOPS {
        let r = fetch(&url, timeout)?;
        if !(200..300).contains(&r.status) && r.status != 206 {
            return Err(format!("http {}", r.status));
        }
        let body = String::from_utf8_lossy(&r.body);
        if !is_hls(&url, &body) {
            return if r.body.is_empty() { Err("empty".into()) } else { Ok(()) };
        }
        if !body.contains("#EXTM3U") {
            return Err("not a playlist".into());
        }
        let base = r.location.as_deref().map(|l| join(&url, l)).unwrap_or_else(|| url.clone());
        match first_variant(&body) {
            Some(v) if hop < MAX_HOPS => url = join(&base, &v),
            Some(_) => return Ok(()),
            None => {
                return if body.contains("#EXTINF") || body.contains("#EXT-X-TARGETDURATION") {
                    Ok(())
                } else {
                    Err("empty playlist".into())
                }
            }
        }
    }
    Ok(())
}

/// Checks all of `urls`, twelve at once. `pause`: wait (a channel is being watched). Dropping the receiver stops it.
pub fn all(urls: Vec<String>, pause: Arc<AtomicBool>) -> mpsc::Receiver<(String, bool)> {
    let (tx, rx) = mpsc::channel();
    let (urls, next) = (Arc::new(urls), Arc::new(AtomicUsize::new(0)));
    for _ in 0..12.min(urls.len()) {
        let (urls, next, tx, pause) = (urls.clone(), next.clone(), tx.clone(), pause.clone());
        thread::spawn(move || loop {
            while pause.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(200));
            }
            let Some(u) = urls.get(next.fetch_add(1, Ordering::Relaxed)) else { return };
            if tx.send((u.clone(), check(u, 6).is_ok())).is_err() {
                return;
            }
        });
    }
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_links() {
        assert_eq!(join("http://a.b/live/x/index.m3u8?t=1", "chunks.m3u8"), "http://a.b/live/x/chunks.m3u8");
        assert_eq!(join("http://a.b/live/x/index.m3u8", "/hls/1.m3u8"), "http://a.b/hls/1.m3u8");
        assert_eq!(join("https://a.b/x/i.m3u8", "//c.d/1.m3u8"), "https://c.d/1.m3u8");
        assert_eq!(join("https://a.b/x/i.m3u8", "https://e.f/2.m3u8"), "https://e.f/2.m3u8");
        assert_eq!(join("http://a.b", "s.m3u8"), "http://a.b/s.m3u8");
    }

    #[test]
    fn reads_curl_output() {
        let d = b"HTTP/1.1 302 Found\r\nLocation: http://x/y/a.m3u8\r\n\r\nHTTP/2 200\r\ncontent-type: x\r\n\r\n#EXTM3U\n#EXTINF:5,\na.ts\n";
        let r = parse_reply(d).unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.location.as_deref(), Some("http://x/y/a.m3u8"));
        assert!(String::from_utf8_lossy(&r.body).starts_with("#EXTM3U"));
        assert!(parse_reply(b"").is_none());
    }

    #[test]
    fn finds_variants() {
        let m = "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nlow/index.m3u8\n#EXT-X-STREAM-INF:BANDWIDTH=2\nhi.m3u8\n";
        assert_eq!(first_variant(m).as_deref(), Some("low/index.m3u8"));
        assert!(first_variant("#EXTM3U\n#EXTINF:4,\nseg.ts\n").is_none());
        assert!(is_hls("http://a/b.M3U8", ""));
        assert!(is_hls("http://a/b", "\u{feff}#EXTM3U\n"));
        assert!(!valid_url("ftp://x"));
        assert!(!valid_url("http://a b"));
    }
}
