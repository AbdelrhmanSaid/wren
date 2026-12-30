//! Recognizes real speech, made with the macOS `say` command.
#![cfg(target_os = "macos")]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use wren_lib::dictionary::Entry;
use wren_lib::engine::{Job, Recognizer, load};
use wren_lib::{catalog, downloads};

const RATE: u32 = 48_000;

fn say(name: &str, text: &str) -> Vec<f32> {
    let path: PathBuf = std::env::temp_dir().join(format!("tinyasr-{}-{name}.wav", std::process::id()));
    let format = format!("--data-format=LEI16@{RATE}");
    let status = Command::new("say").args(["-v", "Samantha", &format, "-o"]).arg(&path).arg(text).status().unwrap();
    assert!(status.success());
    let samples = hound::WavReader::open(&path).unwrap().samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect();
    std::fs::remove_file(&path).unwrap();
    samples
}

/// The English model, downloaded on the first run and kept in the build folder.
fn english() -> PathBuf {
    static MODEL: OnceLock<PathBuf> = OnceLock::new();
    MODEL
        .get_or_init(|| {
            let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("models");
            let pack = catalog::pack_with("en").unwrap();
            let model = downloads::path(&dir, pack);
            if !model.exists() {
                downloads::fetch(catalog::SOURCE, pack, &dir, &AtomicBool::new(false), &|_| {}).unwrap();
            }
            model
        })
        .clone()
}

fn models() -> tinyasr::Models {
    load(&english(), &Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/models")).unwrap()
}

fn job(dictionary: &[(Option<&str>, &str)]) -> Job {
    let entry = |(i, (heard, write)): (usize, &(Option<&str>, &str))| Entry {
        id: i as u64,
        heard: heard.map(Into::into),
        write: write.to_string(),
    };
    Job {
        model: english(),
        language: "en".into(),
        dictionary: dictionary.iter().enumerate().map(entry).collect(),
    }
}

fn recognize(models: &tinyasr::Models, dictionary: &[(Option<&str>, &str)], audio: &[f32]) -> String {
    let mut recognizer = Recognizer::new(models, &job(dictionary), RATE).unwrap();
    for block in audio.chunks(RATE as usize / 20) {
        recognizer.push(block);
    }
    recognizer.finish()
}

fn plain(text: &str) -> String {
    let kept: String = text.chars().filter(|c| c.is_alphanumeric() || c.is_whitespace()).collect();
    kept.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn text_appears_while_speaking_and_ends_up_right() {
    let said = "The quick brown fox jumps over the lazy dog. Tomorrow morning we are going to the market to buy some bread.";
    let audio = say("live", said);
    let models = models();
    let mut recognizer = Recognizer::new(&models, &job(&[]), RATE).unwrap();
    let (mut first_text, started) = (None, Instant::now());
    for (i, block) in audio.chunks(RATE as usize / 20).enumerate() {
        if recognizer.push(block) && first_text.is_none() {
            first_text = Some(i as f32 * 0.05);
        }
    }
    let text = recognizer.finish();
    let (length, took) = (audio.len() as f32 / RATE as f32, started.elapsed().as_secs_f32());
    println!("{length:.1} s of audio in {took:.2} s, first text at {first_text:?} s: {text}");
    assert_eq!(plain(&text), plain(said));
    assert!(first_text.unwrap() < 2.0);
    assert!(took < length / 2.0, "too slow for live audio");
}

#[test]
fn silence_gives_no_text() {
    let models = models();
    let mut recognizer = Recognizer::new(&models, &job(&[]), RATE).unwrap();
    recognizer.push(&vec![0.0; RATE as usize * 3]);
    assert_eq!(recognizer.finish(), "");
}

#[test]
fn the_dictionary_changes_what_is_written() {
    let audio = say("dictionary", "Please ask Aoife Kovalik to deploy it on Cooper Netties, and send it to my email.");
    let models = models();
    let without = recognize(&models, &[], &audio);
    let with = recognize(
        &models,
        &[(None, "Aoife Kowalik"), (Some("cooper netties"), "Kubernetes"), (Some("my email"), "sam@example.com")],
        &audio,
    );
    println!("without: {without}\nwith:    {with}");
    assert!(with.contains("sam@example.com"), "{with}");
    assert!(with.contains("Kubernetes"), "{with}");
}
