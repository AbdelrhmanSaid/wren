//! Recognizes real speech, made with the macOS `say` command.
#![cfg(target_os = "macos")]

mod common;

use std::time::Instant;

use common::{helpers, model, plain};
use wren_lib::dictionary::Entry;
use wren_lib::engine::{Recognizer, load};

const RATE: u32 = 16_000;

fn say(name: &str, text: &str) -> Vec<f32> {
    common::say(name, "Samantha", text, RATE).into_iter().map(|s| s as f32 / 32768.0).collect()
}

fn models() -> tinyasr::Models {
    load(&model("en"), &helpers()).unwrap()
}

fn entries(dictionary: &[(Option<&str>, &str)]) -> Vec<Entry> {
    let entry = |(i, (heard, write)): (usize, &(Option<&str>, &str))| Entry {
        id: i as u64,
        heard: heard.map(Into::into),
        write: write.to_string(),
    };
    dictionary.iter().enumerate().map(entry).collect()
}

fn recognize(models: &tinyasr::Models, dictionary: &[(Option<&str>, &str)], audio: &[f32]) -> String {
    let mut recognizer = Recognizer::new(models, "en", &entries(dictionary)).unwrap();
    for block in audio.chunks(RATE as usize / 20) {
        recognizer.push(block);
    }
    recognizer.finish()
}

#[test]
fn text_appears_while_speaking_and_ends_up_right() {
    let said = "The quick brown fox jumps over the lazy dog. Tomorrow morning we are going to the market to buy some bread.";
    let audio = say("live", said);
    let models = models();
    let mut recognizer = Recognizer::new(&models, "en", &[]).unwrap();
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
    // GitHub's machines are slower than any Mac this is for: there, keeping up is enough.
    let limit = if std::env::var_os("CI").is_some() { length } else { length / 2.0 };
    assert!(took < limit, "too slow for live audio");
}

#[test]
fn silence_gives_no_text() {
    let models = models();
    let mut recognizer = Recognizer::new(&models, "en", &[]).unwrap();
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
