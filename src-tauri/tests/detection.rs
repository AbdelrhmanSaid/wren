//! Detects the spoken language through the whole recording path, with voices made by the macOS `say` command.
#![cfg(all(target_os = "macos", debug_assertions))]

mod common;

use std::sync::mpsc::channel;
use std::time::Duration;

use common::{helpers, model, plain, say};
use wren_lib::engine::{Choice, Engine, Job, Said, Update};

const RATE: u32 = 48_000;

/// Plays `audio` in real time in place of the microphone. Returns the result and the languages reported on the way.
fn dictate(audio: &[i16], languages: &[&str]) -> (Said, Vec<String>) {
    let file = std::env::temp_dir().join(format!("wren-{}.pcm", std::process::id()));
    std::fs::write(&file, audio.iter().flat_map(|s| s.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
    // SAFETY: the only test in this program, and no other thread reads the environment meanwhile.
    unsafe { std::env::set_var("WREN_PCM", &file) };

    let (sender, updates) = channel();
    let engine = Engine::spawn(&helpers(), move |update| _ = sender.send(update));
    let choice = |l: &&str| Choice { language: l.to_string(), variant: l.to_string(), model: model(l) };
    engine.start(Job { choices: languages.iter().map(choice).collect(), dictionary: vec![], microphone: None }).unwrap();
    std::thread::sleep(Duration::from_secs_f32(audio.len() as f32 / RATE as f32 * 1.12 + 0.3));
    let said = engine.stop().unwrap();
    std::fs::remove_file(file).unwrap();
    let detected = updates.try_iter().filter_map(|u| match u {
        Update::Language { code } => Some(code),
        _ => None,
    });
    (said, detected.collect())
}

/// Whether nearly all words are there. The voices differ a little between versions of macOS, and so does what is heard.
fn alike(said: &str, text: &str) -> bool {
    let (said, text) = (plain(said), plain(text));
    let words = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();
    let (said, text) = (words(&said), words(&text));
    let missing = |from: &[String], of: &[String]| of.iter().filter(|w| !from.contains(w)).count();
    missing(&said, &text).max(missing(&text, &said)) <= text.len() / 4
}

#[test]
fn the_spoken_language_is_found_and_written() {
    let all = ["en", "ar", "ru"];
    let cases = [
        ("Samantha", "en", "Can you send me the report before the meeting?"),
        ("Majed", "ar", "أعتقد أننا يجب أن نؤجل الإطلاق إلى الأسبوع القادم."),
        ("Milena", "ru", "Думаю, нам стоит перенести запуск на следующую неделю."),
        ("Majed", "ar", "نعم، شكرا."), // over before there is enough to decide early
    ];
    for (voice, language, text) in cases {
        let (said, detected) = dictate(&say(language, voice, text, RATE), &all);
        println!("{detected:?} {}", said.text);
        assert_eq!(said.language, language);
        assert!(alike(&said.text, text), "{} is not {text}", said.text);
    }

    // It sounds English at first and is not: the text starts over in the right language.
    let mut audio = say("start", "Samantha", "Okay then, listen to this one.", RATE);
    audio.extend(say("rest", "Majed", "أعتقد أننا يجب أن نؤجل الإطلاق إلى الأسبوع القادم. هل يمكنك إرسال التقرير قبل اجتماع صباح الغد من فضلك؟", RATE));
    let (said, detected) = dictate(&audio, &all);
    println!("{detected:?} {}", said.text);
    assert_eq!(detected, ["en", "ar"]);
    assert_eq!(said.language, "ar");
    assert!(said.text.contains("أسبوع القادم"));

    let (said, _) = dictate(&vec![0; RATE as usize], &all);
    assert_eq!((said.text.as_str(), said.language.as_str()), ("", "en"));
}
