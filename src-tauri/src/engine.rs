//! The recognizer, on a thread of its own: it holds the model in use and runs one recording at a time.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use serde::Serialize;
use tinyasr::{Models, Session};

use crate::audio::{Input, Resampler, Source};
use crate::dictionary::{self, Entry};
use crate::language::{Detector, Heard};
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
    /// The language that was detected.
    Language { code: String },
    /// Nothing but digital silence is coming in.
    Silent,
    /// The recording ended by itself. `said` is what was recognized until then.
    Lost { message: String, said: Said },
}

/// The result of a recording.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Said {
    pub text: String,
    /// The code of the language it is in.
    pub language: String,
}

/// A language to recognize.
#[derive(Clone, Debug)]
pub struct Choice {
    pub language: String,
    /// The model's code for the dialect or script to write it in.
    pub variant: String,
    pub model: PathBuf,
}

/// What to recognize with.
#[derive(Clone, Debug)]
pub struct Job {
    /// With more than one, the one that is spoken is detected. The first is taken when nothing can be told.
    pub choices: Vec<Choice>,
    pub dictionary: Vec<Entry>,
    /// The id of the microphone to use, if it is connected. Otherwise the default one is used.
    pub microphone: Option<String>,
}

type Reply<T> = Sender<Result<T, String>>;

enum Command {
    /// Load the model ahead of time.
    Prepare(PathBuf),
    /// Let go of the model, whose file is about to be removed.
    Forget(PathBuf),
    Start(Job, Reply<()>),
    Stop(Reply<Said>),
    Cancel,
}

pub struct Engine {
    commands: Sender<Command>,
}

impl Engine {
    /// `helpers` holds the small models that every language uses.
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
    pub fn stop(&self) -> Result<Said, String> {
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
    let mut loaded = None;
    let mut detector = None;
    while let Ok(command) = inbox.recv() {
        match command {
            // A model that does not load is reported when it is needed.
            Command::Prepare(model) => _ = switch(&mut loaded, &model, helpers),
            Command::Forget(model) => _ = loaded.take_if(|(path, _)| *path == model),
            Command::Start(job, reply) => {
                if job.choices.len() > 1 && detector.is_none() {
                    match Detector::load(helpers) {
                        Ok(d) => detector = Some(d),
                        Err(e) => {
                            _ = reply.send(Err(e));
                            continue;
                        }
                    }
                }
                match Take::open(job.microphone.as_deref(), inbox, notify) {
                    Ok(take) => {
                        _ = reply.send(Ok(()));
                        record(take, &job, detector.as_ref(), &mut loaded, helpers, notify);
                    }
                    Err(e) => _ = reply.send(Err(e)),
                }
            }
            Command::Stop(reply) => _ = reply.send(Err("Nothing is being recorded.".into())),
            Command::Cancel => {}
        }
    }
}

type Loaded = Option<(PathBuf, Models)>;

fn switch<'a>(loaded: &'a mut Loaded, model: &Path, helpers: &Path) -> Result<&'a Models, String> {
    if loaded.as_ref().is_none_or(|(path, _)| path != model) {
        *loaded = None; // first, so that two are never in memory
        *loaded = Some((model.to_owned(), load(model, helpers)?));
    }
    Ok(&loaded.as_ref().expect("it was just loaded").1)
}

fn open(microphone: Option<&str>, sink: Sender<Input>) -> Result<Source, String> {
    let sink = move |input| _ = sink.send(input);
    // Debug builds: WREN_PCM=file (16-bit mono, 48 kHz) stands in for the microphone.
    #[cfg(debug_assertions)]
    if let Ok(path) = std::env::var("WREN_PCM") {
        return Source::raw_file(&path, 48_000, sink);
    }
    Source::microphone(microphone, sink)
}

/// One recording, from the open microphone to the end.
struct Take<'a, N> {
    source: Option<Source>,
    audio: Receiver<Input>,
    inbox: &'a Receiver<Command>,
    notify: &'a N,
    resampler: Resampler,
    rate: f32,
    /// Samples of complete silence so far; None once there was sound, or it was reported.
    silence: Option<usize>,
}

enum Next {
    /// More audio, at 16 kHz.
    Audio(Vec<f32>),
    /// The last of it.
    Ended(Vec<f32>, End),
    Cancelled,
}

enum End {
    Stopped(Reply<Said>),
    Lost(String),
}

impl<'a, N: Fn(Update)> Take<'a, N> {
    fn open(microphone: Option<&str>, inbox: &'a Receiver<Command>, notify: &'a N) -> Result<Take<'a, N>, String> {
        let (sink, audio) = channel();
        let source = open(microphone, sink)?;
        Ok(Take {
            resampler: Resampler::new(source.rate),
            rate: source.rate as f32,
            source: Some(source),
            audio,
            inbox,
            notify,
            silence: Some(0),
        })
    }

    fn next(&mut self) -> Next {
        let mut samples = Vec::new();
        loop {
            match self.inbox.try_recv() {
                Ok(Command::Stop(reply)) => return self.end(samples, End::Stopped(reply)),
                Ok(Command::Cancel) | Err(TryRecvError::Disconnected) => return Next::Cancelled,
                Ok(Command::Start(_, reply)) => _ = reply.send(Err("Already recording.".into())),
                // The next recording loads what it needs.
                Ok(Command::Prepare(_) | Command::Forget(_)) | Err(TryRecvError::Empty) => {}
            }
            // Take all that is waiting, so that a slow moment is caught up with in one go.
            let first = self.audio.recv_timeout(Duration::from_millis(50)).ok();
            for input in first.into_iter().chain(self.audio.try_iter()) {
                match input {
                    Input::Samples(s) => samples.extend(s),
                    Input::Lost(message) => return self.end(samples, End::Lost(message)),
                }
            }
            if samples.len() as f32 >= BLOCK * self.rate {
                break;
            }
        }
        if let Some(n) = self.silence {
            self.silence = samples.iter().all(|&s| s == 0.0).then_some(n + samples.len());
            if n as f32 > SILENT_AFTER * self.rate && self.silence.is_some() {
                (self.notify)(Update::Silent);
                self.silence = None;
            }
        }
        (self.notify)(Update::Level { value: level(&samples) });
        Next::Audio(self.resampler.push(&samples))
    }

    /// Closes the microphone.
    fn end(&mut self, mut samples: Vec<f32>, end: End) -> Next {
        self.source = None;
        samples.extend(self.audio.try_iter().flat_map(|input| match input {
            Input::Samples(s) => s,
            Input::Lost(_) => Vec::new(),
        }));
        let mut audio = self.resampler.push(&samples);
        audio.extend(self.resampler.finish());
        Next::Ended(audio, end)
    }
}

fn record<N: Fn(Update)>(
    mut take: Take<N>,
    job: &Job,
    detector: Option<&Detector>,
    loaded: &mut Loaded,
    helpers: &Path,
    notify: &N,
) {
    let detector = detector.filter(|_| job.choices.len() > 1);
    let languages: Vec<&str> = job.choices.iter().map(|c| c.language.as_str()).collect();
    let mut heard = Heard::default();
    let mut end = None;
    let mut choice = 0;

    if let Some(detector) = detector {
        while end.is_none() && !heard.enough(detector) {
            match take.next() {
                Next::Audio(audio) => heard.add(&audio),
                Next::Ended(audio, how) => {
                    heard.add(&audio);
                    end = Some(how);
                }
                Next::Cancelled => return,
            }
        }
        choice = detector.detect(&heard.audio, &languages).unwrap_or(0);
        notify(Update::Language { code: languages[choice].into() });
    }

    // Until there has been plenty of speech, the first answer may still turn out wrong. Then it all starts over in the
    // other language, from the audio that was kept.
    let mut certain = detector.is_none();
    // What the first language made of it, in case the other one cannot be used.
    let mut before = Said::default();
    loop {
        let Choice { model, language, variant } = &job.choices[choice];
        let mut recognizer = match switch(loaded, model, helpers).and_then(|m| Recognizer::new(m, variant, &job.dictionary))
        {
            Ok(recognizer) => recognizer,
            Err(e) => {
                return match end {
                    Some(End::Stopped(reply)) => _ = reply.send(if before.text.is_empty() { Err(e) } else { Ok(before) }),
                    _ => notify(Update::Lost { message: e, said: before }),
                };
            }
        };
        if recognizer.push(&heard.audio) {
            notify(Update::Text(recognizer.text()));
        }

        let other = loop {
            if let Some(detector) = detector.filter(|_| !certain)
                && (end.is_some() || heard.plenty(detector))
            {
                certain = true;
                let now = detector.detect(&heard.audio, &languages).unwrap_or(choice);
                if now != choice {
                    break Some(now);
                }
            }
            if certain {
                heard = Heard::default();
            }
            if end.is_some() {
                break None;
            }
            let audio = match take.next() {
                Next::Audio(audio) => audio,
                Next::Ended(audio, how) => {
                    end = Some(how);
                    audio
                }
                Next::Cancelled => return,
            };
            if !certain {
                heard.add(&audio);
            }
            if recognizer.push(&audio) {
                notify(Update::Text(recognizer.text()));
            }
        };

        if let Some(other) = other {
            before = Said { text: recognizer.finish(), language: language.clone() };
            choice = other;
            notify(Update::Language { code: languages[choice].into() });
            continue;
        }
        let said = Said { text: recognizer.finish(), language: language.clone() };
        return match end {
            Some(End::Stopped(reply)) => _ = reply.send(Ok(said)),
            Some(End::Lost(message)) => notify(Update::Lost { message, said }),
            None => {}
        };
    }
}

/// Speech is some 10 to 50 dB below full scale: that range, as 0 to 1.
fn level(samples: &[f32]) -> f32 {
    let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32;
    ((10.0 * power.max(1e-10).log10() + 50.0) / 40.0).clamp(0.0, 1.0)
}

/// Audio at 16 kHz in, text out.
pub struct Recognizer<'m> {
    session: Session<'m>,
    transcript: Transcript,
    dictionary: Vec<Entry>,
    language: String,
}

impl<'m> Recognizer<'m> {
    pub fn new(models: &'m Models, language: &str, dictionary: &[Entry]) -> Result<Recognizer<'m>, String> {
        let mut session = Session::new(models, language, Default::default())?;
        // The library takes the first few dozen; the newest entries matter most.
        let phrases: Vec<&str> = dictionary.iter().rev().map(Entry::spoken).collect();
        session.set_context_phrases(&phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
        Ok(Recognizer {
            session,
            transcript: Transcript::default(),
            dictionary: dictionary.to_vec(),
            language: language.into(),
        })
    }

    /// Whether the text changed.
    pub fn push(&mut self, audio: &[f32]) -> bool {
        let events = self.session.push(audio);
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
        let events = self.session.finish();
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
