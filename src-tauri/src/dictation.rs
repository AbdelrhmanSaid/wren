//! One dictation from start to end: the shortcut or button that starts it, the pill, and where the text goes.
//!
//! All of it happens on one thread, in the order things came in, so that a quick press and release cannot overtake
//! each other while the microphone is still opening.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::catalog;
use crate::downloads;
use crate::engine::{Choice, Engine, Job, Said};
use crate::store::{Settings, Store};
use crate::{Folders, pill, shortcut, system};

/// A shorter press starts a dictation that runs until the next press; a longer one lasts as long as it is held.
const TAP: Duration = Duration::from_millis(400);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    /// Text goes to wherever the cursor is.
    Shortcut,
    /// Text stays in Wren's own window.
    Window,
}

/// What the windows show.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "phase", rename_all = "camelCase")]
pub enum Phase {
    Idle,
    Listening { origin: Origin },
    /// Working out the last words.
    Finishing { origin: Origin },
    /// Something to tell, for a moment.
    Message { text: String, origin: Origin },
}

#[derive(Debug)]
pub enum Signal {
    Pressed(Instant),
    Released(Instant),
    /// The button in the window, or the menu.
    Toggle(Origin),
    Cancel,
    /// The microphone went away. `said` is what was recognized until then.
    Lost { message: String, said: Said },
}

pub struct Dictation {
    signals: Sender<Signal>,
    /// From the first word until the text is where it belongs.
    busy: Arc<AtomicBool>,
}

impl Dictation {
    pub fn spawn(app: AppHandle) -> Dictation {
        let (signals, inbox) = channel();
        let busy = Arc::new(AtomicBool::new(false));
        let control = Control { app, active: None, busy: busy.clone(), shown: Default::default() };
        std::thread::Builder::new()
            .name("dictation".into())
            .spawn(move || control.run(&inbox))
            .expect("the system can start a thread");
        Dictation { signals, busy }
    }

    pub fn send(&self, signal: Signal) {
        _ = self.signals.send(signal);
    }

    /// Returns once nothing is being dictated.
    pub fn wait(&self) {
        while self.busy.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

struct Active {
    origin: Origin,
    /// When the shortcut went down, while it may still be held.
    pressed: Option<Instant>,
    began: Instant,
}

struct Control {
    app: AppHandle,
    active: Option<Active>,
    busy: Arc<AtomicBool>,
    /// Counts what the pill has shown, so that a late "hide" does not hide something newer.
    shown: Arc<AtomicU64>,
}

impl Control {
    fn run(mut self, inbox: &Receiver<Signal>) {
        loop {
            self.busy.store(self.active.is_some(), Ordering::Relaxed);
            let Ok(signal) = inbox.recv() else { return };
            self.busy.store(true, Ordering::Relaxed);
            match (signal, &mut self.active) {
                (Signal::Pressed(at), None) => self.begin(Origin::Shortcut, Some(at)),
                (Signal::Pressed(_), Some(_)) => self.finish(),
                (Signal::Released(at), Some(active)) => {
                    if active.pressed.take().is_some_and(|down| at.duration_since(down) >= TAP) {
                        self.finish();
                    }
                }
                (Signal::Toggle(origin), None) => self.begin(origin, None),
                (Signal::Toggle(_), Some(_)) => self.finish(),
                (Signal::Cancel, Some(_)) => {
                    self.app.state::<Engine>().cancel();
                    self.end();
                    self.rest();
                }
                (Signal::Lost { message, said }, Some(_)) => {
                    let Some(active) = self.end() else { continue };
                    // The user may be looking elsewhere by now: keep the text, but do not type it.
                    self.remember(&active, &said);
                    self.tell(&message, active.origin);
                }
                (Signal::Released(_) | Signal::Cancel | Signal::Lost { .. }, None) => {}
            }
        }
    }

    fn begin(&mut self, origin: Origin, pressed: Option<Instant>) {
        let settings = self.app.state::<Store>().settings();
        let choices = choices(&settings, &self.app.state::<Folders>().models);
        if choices.is_empty() {
            // Nothing to listen with yet: show where to get it.
            crate::show_main(&self.app);
            _ = self.app.emit_to("main", "needs-language", ());
            return;
        }

        self.show(Phase::Listening { origin });
        if let Err(e) = self.app.state::<Engine>().start(Job { choices, dictionary: settings.dictionary }) {
            return self.tell(&e, origin);
        }
        shortcut::listen_for_escape(&self.app, true);
        self.active = Some(Active { origin, pressed, began: Instant::now() });
    }

    /// Stops recording, without a word to the user.
    fn end(&mut self) -> Option<Active> {
        shortcut::listen_for_escape(&self.app, false);
        self.active.take()
    }

    fn finish(&mut self) {
        let Some(active) = self.end() else { return };
        self.show(Phase::Finishing { origin: active.origin });
        let said = match self.app.state::<Engine>().stop() {
            Ok(said) => said,
            Err(e) => return self.tell(&e, active.origin),
        };
        self.remember(&active, &said);
        let Said { text, language } = said;
        if text.is_empty() {
            return self.tell("Didn't catch that", active.origin);
        }
        if active.origin == Origin::Window {
            return self.rest();
        }

        // Room for the next words, which may be dictated right after.
        let text = if catalog::is_spaceless(&language) { text } else { text + " " };
        let ours = self.app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
        if ours {
            _ = self.app.emit_to("main", "insert", &text);
            self.rest();
        } else if system::may_type() {
            self.rest();
            if let Err(e) = system::type_text(&self.app, &text) {
                self.tell(&e, active.origin);
            }
        } else {
            system::copy(&self.app, &text);
            self.tell("Copied. Press ⌘V to paste", active.origin);
        }
    }

    fn remember(&self, active: &Active, Said { text, language }: &Said) {
        if text.is_empty() {
            return;
        }
        let words = if catalog::is_spaceless(language) {
            text.chars().filter(|c| c.is_alphanumeric()).count().div_ceil(2) // about two characters to a word
        } else {
            text.split_whitespace().count()
        };
        let seconds = active.began.elapsed().as_secs_f64();
        let store = self.app.state::<Store>();
        let kept = store.add_note(text, words as u64, seconds).and_then(|()| {
            // The likeliest one the next time, too.
            if store.settings().language.as_ref() == Some(language) {
                return Ok(());
            }
            store.change(|s| s.language = Some(language.clone()))
        });
        if let Err(e) = kept {
            eprintln!("{e}");
        }
        crate::changed(&self.app);
    }

    fn show(&self, phase: Phase) {
        self.shown.fetch_add(1, Ordering::Relaxed);
        if let Phase::Listening { origin: Origin::Shortcut } | Phase::Message { origin: Origin::Shortcut, .. } = phase {
            pill::show(&self.app);
        }
        _ = self.app.emit("dictation", phase);
    }

    fn rest(&self) {
        self.show(Phase::Idle);
        self.later(Duration::from_millis(300), |app| pill::hide(app)); // once it has faded
    }

    fn tell(&self, text: &str, origin: Origin) {
        self.show(Phase::Message { text: text.into(), origin });
        let time = Duration::from_millis(1200 + 45 * text.chars().count() as u64);
        let shown = self.shown.clone();
        let now = shown.load(Ordering::Relaxed);
        self.later(time, move |app| {
            _ = app.emit("dictation", Phase::Idle);
            std::thread::sleep(Duration::from_millis(300));
            if shown.load(Ordering::Relaxed) == now {
                pill::hide(app);
            }
        });
    }

    /// Runs `then` after `time`, unless something else has been shown by then.
    fn later(&self, time: Duration, then: impl FnOnce(&AppHandle) + Send + 'static) {
        let (app, shown, now) = (self.app.clone(), self.shown.clone(), self.shown.load(Ordering::Relaxed));
        std::thread::spawn(move || {
            std::thread::sleep(time);
            if shown.load(Ordering::Relaxed) == now {
                then(&app);
            }
        });
    }
}

/// The languages to listen for: the chosen one or, when it is to be detected, all that the user speaks. Only those whose
/// model is in `models`, the likeliest first.
fn choices(settings: &Settings, models: &Path) -> Vec<Choice> {
    let choice = |language: &String| {
        let model = downloads::path(models, catalog::pack_with(language)?);
        let variant = settings.variants.get(language).unwrap_or(language).clone();
        model.exists().then(|| Choice { language: language.clone(), variant, model })
    };
    let last = settings.language.iter();
    if !settings.automatic {
        return last.filter_map(choice).collect();
    }
    let spoken = settings.spoken.iter();
    let known = last.filter(|l| settings.spoken.contains(*l));
    known.chain(spoken.filter(|l| Some(*l) != settings.language.as_ref())).filter_map(choice).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detection_is_among_the_spoken_languages_that_are_here() {
        let dir = std::env::temp_dir().join(format!("wren-choices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for pack in ["en-ru-uk", "ar"] {
            std::fs::write(dir.join(format!("{pack}.tzf")), "").unwrap();
        }
        let mut settings = Settings {
            language: Some("en".into()),
            spoken: ["ar", "en", "fr"].map(String::from).into(),
            ..Default::default()
        };
        settings.variants.insert("ar".into(), "ar-EG".into());
        let listed = |s: &Settings| choices(s, &dir).into_iter().map(|c| c.variant).collect::<Vec<_>>();
        assert_eq!(listed(&settings), ["en"]);
        settings.automatic = true;
        assert_eq!(listed(&settings), ["en", "ar-EG"]);
        settings.language = Some("ar".into());
        assert_eq!(listed(&settings), ["ar-EG", "en"]);
        settings.language = Some("ru".into()); // here, but not spoken
        assert_eq!(listed(&settings), ["ar-EG", "en"]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
