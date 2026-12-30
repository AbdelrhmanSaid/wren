use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use wren_lib::{catalog, downloads};

pub fn helpers() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/models")
}

/// The model with this language, downloaded on the first run and kept in the build folder.
pub fn model(language: &str) -> PathBuf {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _guard = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("models");
    let pack = catalog::pack_with(language).unwrap();
    let model = downloads::path(&dir, pack);
    if !model.exists() {
        downloads::fetch(catalog::SOURCE, pack, &dir, &AtomicBool::new(false), &|_| {}).unwrap();
    }
    model
}

/// Mono samples of a macOS voice reading `text`.
pub fn say(name: &str, voice: &str, text: &str, rate: u32) -> Vec<i16> {
    let path = std::env::temp_dir().join(format!("wren-{}-{name}.wav", std::process::id()));
    let format = format!("--data-format=LEI16@{rate}");
    let status = Command::new("say").args(["-v", voice, &format, "-o"]).arg(&path).arg(text).status().unwrap();
    assert!(status.success());
    let samples = hound::WavReader::open(&path).unwrap().samples::<i16>().map(|s| s.unwrap()).collect();
    std::fs::remove_file(&path).unwrap();
    samples
}

pub fn plain(text: &str) -> String {
    let kept: String = text.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect();
    kept.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}
