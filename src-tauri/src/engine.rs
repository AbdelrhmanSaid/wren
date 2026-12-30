//! The recognizer, on a thread of its own: it holds the model in use and runs one recording at a time.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use serde::Serialize;
use tinyasr::{Models, Session};

use crate::audio::{Input, Resampler, Source};
use crate::dictionary::{self, Entry};
use crate::transcript::Transcript;

/// Audio handed to the recognizer at a time, at least (s).
const BLOCK: f32 = 0.05;
/// A microphone the app may not use, or one that is muted, gives exact zeros. Say so after this long (s).
const SILENT_AFTER: f32 = 2.0;

/// What there is to show while recording.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Update {
    Text(Transcript),
    /// Loudness of the last block, 0 to 1.
    Level { value: f32 },
    /// Nothing but digital silence is coming in.
    Silent,
    /// The recording ended by itself. `text` is what was recognized until then.
    Lost { message: String, text: String },
}

/// What to recognize with.
#[derive(Clone, Debug)]
pub struct Job {
    pub model: PathBuf,
    pub language: String,
    pub dictionary: Vec<Entry>,
}

type Reply<T> = Sender<Result<T, String>>;

enum Command {
    /// Load the model ahead of time.
    Prepare(PathBuf),
    /// Let go of the model, whose file is about to be removed.
    Forget(PathBuf),
    Start(Job, Reply<()>),
    Stop(Reply<String>),
    Cancel,
}

pub struct Engine {
    commands: Sender<Command>,
}

impl Engine {
    /// `helpers` holds the voice detection and paragraph models, which every language uses.
    pub fn spawn(helpers: &Path, notify: impl Fn(Update) + Send + 'static) -> Engine {
        let (commands, inbox) = channel();
        let helpers = helpers.to_owned();
        std::thread::Builder::new()
            .name("recognizer".into())
            .spawn(move || run(&helpers, &inbox, &notify))
            .expect("the system can start a thread");
        Engine { commands }
    }

    pub fn prepare(&self, model: PathBuf) {
        _ = self.commands.send(Command::Prepare(model));
    }

    pub fn forget(&self, model: PathBuf) {
        _ = self.commands.send(Command::Forget(model));
    }

    /// Returns once the microphone is open.
    pub fn start(&self, job: Job) -> Result<(), String> {
        self.ask(|reply| Command::Start(job, reply))
    }

    /// Closes the microphone and returns the final text.
    pub fn stop(&self) -> Result<String, String> {
        self.ask(Command::Stop)
    }

    /// Closes the microphone and drops what was said.
    pub fn cancel(&self) {
        _ = self.commands.send(Command::Cancel);
    }

    fn ask<T>(&self, command: impl FnOnce(Reply<T>) -> Command) -> Result<T, String> {
        let gone = "Speech recognition stopped working. Quit Wren and open it again.";
        let (reply, answer) = channel();
        self.commands.send(command(reply)).map_err(|_| gone)?;
        answer.recv().map_err(|_| gone)?
    }
}

pub fn load(model: &Path, helpers: &Path) -> Result<Models, String> {
    let fail = |e| format!("The speech model could not be loaded ({e}). Remove it and download it again.");
    let mut models = Models::load_file(model, helpers.join("silero_vad.onnx")).map_err(fail)?;
    models.set_para_file(Some(&helpers.join("tinypar.tpar"))).map_err(fail)?;
    // More threads than fast cores slow it down; half of all cores is a safe guess at those.
    models.set_threads(std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 4)));
    Ok(models)
}

fn run(helpers: &Path, inbox: &Receiver<Command>, notify: &impl Fn(Update)) {
    let mut loaded: Option<(PathBuf, Models)> = None;
    while let Ok(command) = inbox.recv() {
        match command {
            // A model that does not load is reported when it is needed.
            Command::Prepare(model) => _ = switch(&mut loaded, &model, helpers),
            Command::Forget(model) => _ = loaded.take_if(|(path, _)| *path == model),
            Command::Start(job, reply) => match switch(&mut loaded, &job.model, helpers) {
                Ok(models) => record(models, &job, inbox, reply, notify),
                Err(e) => _ = reply.send(Err(e)),
            },
            Command::Stop(reply) => _ = reply.send(Err("Nothing is being recorded.".into())),
            Command::Cancel => {}
        }
    }
}

fn switch<'a>(loaded: &'a mut Option<(PathBuf, Models)>, model: &Path, helpers: &Path) -> Result<&'a Models, String> {
    if loaded.as_ref().is_none_or(|(path, _)| path != model) {
        *loaded = None; // first, so that two are never in memory
        *loaded = Some((model.to_owned(), load(model, helpers)?));
    }
    Ok(&loaded.as_ref().expect("it was just loaded").1)
}

fn open(sink: Sender<Input>) -> Result<Source, String> {
    let sink = move |input| _ = sink.send(input);
    // Debug builds: WREN_PCM=file (16-bit mono, 48 kHz) stands in for the microphone.
    #[cfg(debug_assertions)]
    if let Ok(path) = std::env::var("WREN_PCM") {
        return Source::raw_file(&path, 48_000, sink);
    }
    Source::microphone(sink)
}

fn record(models: &Models, job: &Job, inbox: &Receiver<Command>, started: Reply<()>, notify: &impl Fn(Update)) {
    let (sink, audio) = channel();
    let opened = open(sink).and_then(|source| Ok((Recognizer::new(models, job, source.rate)?, source)));
    let (mut recognizer, source) = match opened {
        Ok(opened) => opened,
        Err(e) => {
            _ = started.send(Err(e));
            return;
        }
    };
    _ = started.send(Ok(()));

    let block = (source.rate as f32 * BLOCK) as usize;
    let mut silence = Some(0usize); // samples of it so far; None once there was sound, or it was reported
    let mut samples = Vec::new();
    let mut lost = None;
    let stop = loop {
        match inbox.try_recv() {
            Ok(Command::Stop(reply)) => break Some(reply),
            Ok(Command::Cancel) => return,
            Ok(Command::Start(_, reply)) => _ = reply.send(Err("Already recording.".into())),
            // The next recording loads what it needs.
            Ok(Command::Prepare(_) | Command::Forget(_)) => {}
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return,
        }
        // Take all that is waiting, so that a slow moment is caught up with in one go.
        let first = audio.recv_timeout(Duration::from_millis(50)).ok();
        for input in first.into_iter().chain(audio.try_iter()) {
            match input {
                Input::Samples(s) => samples.extend(s),
                Input::Lost(message) => lost = Some(message),
            }
        }
        if lost.is_some() {
            break None;
        }
        if samples.len() < block {
            continue;
        }
        if let Some(n) = silence {
            silence = samples.iter().all(|&s| s == 0.0).then_some(n + samples.len());
            if n as f32 > SILENT_AFTER * source.rate as f32 && silence.is_some() {
                notify(Update::Silent);
                silence = None;
            }
        }
        notify(Update::Level { value: level(&samples) });
        if recognizer.push(&samples) {
            notify(Update::Text(recognizer.text()));
        }
        samples.clear();
    };

    drop(source);
    samples.extend(audio.try_iter().flat_map(|input| match input {
        Input::Samples(s) => s,
        Input::Lost(_) => Vec::new(),
    }));
    recognizer.push(&samples);
    let text = recognizer.finish();
    match stop {
        Some(reply) => _ = reply.send(Ok(text)),
        None => notify(Update::Lost { message: lost.unwrap_or_default(), text }),
    }
}

/// Speech is some 10 to 50 dB below full scale: that range, as 0 to 1.
fn level(samples: &[f32]) -> f32 {
    let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32;
    ((10.0 * power.max(1e-10).log10() + 50.0) / 40.0).clamp(0.0, 1.0)
}

/// Audio at any rate in, text out.
pub struct Recognizer<'m> {
    resampler: Resampler,
    session: Session<'m>,
    transcript: Transcript,
    dictionary: Vec<Entry>,
    language: String,
}

impl<'m> Recognizer<'m> {
    pub fn new(models: &'m Models, job: &Job, rate: u32) -> Result<Recognizer<'m>, String> {
        let mut session = Session::new(models, &job.language, Default::default())?;
        // The library takes the first few dozen; the newest entries matter most.
        let phrases: Vec<&str> = job.dictionary.iter().rev().map(Entry::spoken).collect();
        session.set_context_phrases(&phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
        Ok(Recognizer {
            resampler: Resampler::new(rate),
            session,
            transcript: Transcript::default(),
            dictionary: job.dictionary.clone(),
            language: job.language.clone(),
        })
    }

    /// Whether the text changed.
    pub fn push(&mut self, samples: &[f32]) -> bool {
        let events = self.session.push(&self.resampler.push(samples));
        let before = self.transcript.clone();
        self.transcript.apply(events);
        self.transcript != before
    }

    /// The text so far, with the dictionary applied.
    pub fn text(&self) -> Transcript {
        Transcript {
            settled: dictionary::apply(&self.dictionary, &self.transcript.settled),
            live: dictionary::apply(&self.dictionary, &self.transcript.live),
        }
    }

    pub fn finish(mut self) -> String {
        let mut events = self.session.push(&self.resampler.finish());
        events.extend(self.session.finish());
        self.transcript.apply(events);
        end_sentence(self.text().settled, &self.language)
    }
}

/// The library ends with "..." when it thinks the speaker was going to go on. Someone who has ended the dictation was
/// not.
fn end_sentence(text: String, language: &str) -> String {
    let Some(kept) = text.strip_suffix("...").or_else(|| text.strip_suffix('…')) else { return text };
    let stop = match language.split('-').next() {
        Some("zh" | "yue" | "ja") => "。",
        Some("th" | "lo" | "km" | "my") => "",
        _ => ".",
    };
    format!("{kept}{stop}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finished_dictation_does_not_trail_off() {
        let end = |text: &str, language| end_sentence(text.into(), language);
        assert_eq!(end("Not typed...", "en"), "Not typed.");
        assert_eq!(end("Really?", "en"), "Really?");
        assert_eq!(end("你好...", "zh-Hans"), "你好。");
        assert_eq!(end("สวัสดี...", "th"), "สวัสดี");
        assert_eq!(end("", "en"), "");
    }
}
