//! The network, through the system's curl: it knows the certificates of the firmware.
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver};

fn curl() -> Command {
    let mut c = Command::new("curl");
    c.args(["-fsSL", "--proto", "=http,https", "--proto-redir", "=http,https", "--connect-timeout", "10", "-A", "NXRedux"]);
    // the firmware's own list of certificates; curl reads the variables itself
    let ca = kit::card().join(".system/shared/ssl/ca-certificates.crt");
    if ["CURL_CA_BUNDLE", "SSL_CERT_FILE"].iter().all(|v| std::env::var_os(v).is_none()) && ca.is_file() {
        c.arg("--cacert").arg(ca);
    }
    c.stdin(Stdio::null()).stderr(Stdio::null());
    c
}
fn web(u: &str) -> bool {
    (u.starts_with("https://") || u.starts_with("http://")) && !u.contains(['\n', '\r', ' '])
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Miss {
    Gone, // the server answers, but has no such thing
    Net,
}
/// The body, `max` bytes at most.
pub fn get(url: &str, max: usize) -> Option<Vec<u8>> {
    fetch(url, max).ok()
}
pub fn fetch(url: &str, max: usize) -> Result<Vec<u8>, Miss> {
    if !web(url) {
        return Err(Miss::Gone);
    }
    let o = curl().args(["--max-time", "40", "--max-filesize", &max.to_string(), "--compressed", "--"]).arg(url).output().map_err(|_| Miss::Net)?;
    match o.status.code() {
        Some(0) if o.stdout.len() <= max => Ok(o.stdout),
        Some(0 | 22 | 63) => Err(Miss::Gone),
        _ => Err(Miss::Net),
    }
}
pub fn get_later(url: String, max: usize) -> Receiver<Option<Vec<u8>>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || tx.send(get(&url, max)));
    rx
}
/// Where a page sends to, without going there.
pub fn redirect(url: &str) -> Option<String> {
    if !web(url) {
        return None;
    }
    let mut c = curl();
    c.args(["--no-location", "--max-time", "20", "-I", "-o", "/dev/null", "-w", "%{redirect_url}", "--"]).arg(url);
    let o = c.output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|u| web(u))
}
/// Into a file; the child is there to be watched and stopped. It is whole only when curl ends well.
pub fn download(url: &str, to: &Path) -> Option<std::process::Child> {
    if !web(url) {
        return None;
    }
    curl().args(["--speed-limit", "500", "--speed-time", "40", "-C", "-", "-o"]).arg(to).arg("--").arg(url).stdout(Stdio::null()).spawn().ok()
}
pub fn part(p: &Path) -> PathBuf {
    let mut n = p.as_os_str().to_owned();
    n.push(".part");
    n.into()
}
/// For a query of a URL.
pub fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
#[cfg(test)]
mod tests {
    #[test]
    fn urls() {
        assert_eq!(super::escape("Эхо 1"), "%D0%AD%D1%85%D0%BE%201");
        assert!(!super::web("file:///etc/passwd") && !super::web("-o x") && super::web("https://a.b/c"));
    }
}
