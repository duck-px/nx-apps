pub mod case;
pub mod media;
pub mod net;
pub mod service;
pub mod spectrum;
pub use case::*;
pub use service::{Cmd, Service, Snap, Source};
pub use spectrum::Spectrum;

use std::path::{Path, PathBuf};

/// Where the music apps keep their things; the old "Музыка" kept them there too.
pub fn state() -> PathBuf {
    let d = kit::shared().join("music-player");
    let _ = std::fs::create_dir_all(&d);
    d
}
/// The old file stays until the new one is whole.
pub fn save(p: &Path, text: &str) -> bool {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let t = p.with_extension("new");
    std::fs::write(&t, text).is_ok() && std::fs::rename(&t, p).is_ok()
}
/// "03 - Дождь.mp3" is "Дождь".
pub fn title(p: &Path) -> String {
    let s = p.file_stem().unwrap_or_default().to_string_lossy().replace('_', " ");
    let t = s.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches([' ', '.', '-', ')', '–']);
    if t.is_empty() || s.len() - t.len() > 6 { s.trim().into() } else { t.trim().into() }
}
#[cfg(test)]
mod tests {
    #[test]
    fn titles() {
        let t = |s: &str| super::title(std::path::Path::new(s));
        assert_eq!(t("a/03 - Дождь.mp3"), "Дождь");
        assert_eq!(t("1999.mp3"), "1999");
        assert_eq!(t("Кино_-_Группа крови.mp3"), "Кино - Группа крови");
    }
}
