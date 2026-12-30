//! One dictation from start to end: the shortcut or button that starts it, the pill, and where the text goes.
//!
//! All of it happens on one thread, in the order things came in, so that a quick press and release cannot overtake
//! each other while the microphone is still opening.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::catalog;
use crate::downloads;
use crate::engine::{Engine, Job};
use crate::store::Store;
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
    /// The microphone went away. The text is what was recognized until then.
    Lost { message: String, text: String },
}

pub struct Dictation(Sender<Signal>);

impl Dictation {
    pub fn spawn(app: AppHandle) -> Dictation {
        let (signals, inbox) = channel();
        std::thread::Builder::new()
            .name("dictation".into())
            .spawn(move || Control { app, active: None, shown: Default::default() }.run(&inbox))
            .expect("the system can start a thread");
        Dictation(signals)
    }

    pub fn send(&self, signal: Signal) {
        _ = self.0.send(signal);
    }
}

struct Active {
    origin: Origin,
    /// When the shortcut went down, while it may still be held.
    pressed: Option<Instant>,
    began: Instant,
    language: String,
}

struct Control {
    app: AppHandle,
    active: Option<Active>,
    /// Counts what the pill has shown, so that a late "hide" does not hide something newer.
    shown: Arc<AtomicU64>,
}

impl Control {
    fn run(mut self, inbox: &Receiver<Signal>) {
        while let Ok(signal) = inbox.recv() {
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
                (Signal::Lost { message, text }, Some(_)) => {
                    let Some(active) = self.end() else { continue };
                    // The user may be looking elsewhere by now: keep the text, but do not type it.
                    self.remember(&active, &text);
                    self.tell(&message, active.origin);
                }
                (Signal::Released(_) | Signal::Cancel | Signal::Lost { .. }, None) => {}
            }
        }
    }

    fn begin(&mut self, origin: Origin, pressed: Option<Instant>) {
        let settings = self.app.state::<Store>().settings();
        let models = &self.app.state::<Folders>().models;
        let ready = settings.language.as_deref().and_then(|language| {
            let model = downloads::path(models, catalog::pack_with(language)?);
            let variant = settings.variants.get(language).map_or(language, String::as_str);
            model.exists().then(|| Job { model, language: variant.into(), dictionary: settings.dictionary.clone() })
        });
        let Some(job) = ready else {
            // Nothing to listen with yet: show where to get it.
            crate::show_main(&self.app);
            _ = self.app.emit_to("main", "needs-language", ());
            return;
        };

        self.show(Phase::Listening { origin });
        let language = job.language.clone();
        if let Err(e) = self.app.state::<Engine>().start(job) {
            return self.tell(&e, origin);
        }
        shortcut::listen_for_escape(&self.app, true);
        self.active = Some(Active { origin, pressed, began: Instant::now(), language });
    }

    /// Stops recording, without a word to the user.
    fn end(&mut self) -> Option<Active> {
        shortcut::listen_for_escape(&self.app, false);
        self.active.take()
    }

    fn finish(&mut self) {
        let Some(active) = self.end() else { return };
        self.show(Phase::Finishing { origin: active.origin });
        let text = match self.app.state::<Engine>().stop() {
            Ok(text) => text,
            Err(e) => return self.tell(&e, active.origin),
        };
        self.remember(&active, &text);
        if text.is_empty() {
            return self.tell("Didn't catch that", active.origin);
        }
        if active.origin == Origin::Window {
            return self.rest();
        }

        // Room for the next words, which may be dictated right after.
        let text = if catalog::is_spaceless(&active.language) { text } else { text + " " };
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

    fn remember(&self, active: &Active, text: &str) {
        if text.is_empty() {
            return;
        }
        let words = if catalog::is_spaceless(&active.language) {
            text.chars().filter(|c| c.is_alphanumeric()).count().div_ceil(2) // about two characters to a word
        } else {
            text.split_whitespace().count()
        };
        let seconds = active.began.elapsed().as_secs_f64();
        if let Err(e) = self.app.state::<Store>().add_note(text, words as u64, seconds) {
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
