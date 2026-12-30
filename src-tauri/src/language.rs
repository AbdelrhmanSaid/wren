//! Which of the user's languages is being spoken.

use std::path::Path;

use tinyasr::lid::Model;

/// Speech to hear before deciding (s). Shorter is often right too, but this much hardly ever goes wrong.
const FIRST: f32 = 2.0;
/// Speech after which a second look is final (s).
const FINAL: f32 = 8.0;
/// The second look comes after this much audio at the latest, speech or not (s).
const LATEST: f32 = 25.0;
/// How often to look (s).
const EVERY: f32 = 0.25;

const RATE: f32 = tinyasr::SAMPLE_RATE as f32;

pub struct Detector(Model);

impl Detector {
    pub fn load(helpers: &Path) -> Result<Detector, String> {
        let fail = |e: String| format!("Languages cannot be detected ({e}). Choose one instead.");
        let mut model = Model::from_file(helpers.join("tinylid.bin")).map_err(|e| fail(e.into()))?;
        let vad = std::fs::read(helpers.join("silero_vad.onnx")).map_err(|e| fail(e.to_string()))?;
        model.set_vad(&vad).map_err(|e| fail(e.into()))?;
        Ok(Detector(model))
    }

    /// The likeliest of `languages`, as its place among them. None when there is no speech.
    pub fn detect(&self, audio: &[f32], languages: &[&str]) -> Option<usize> {
        let (language, _) = self.0.detect(audio, languages)?;
        languages.iter().position(|l| *l == language)
    }

    /// Seconds of speech in `audio`.
    fn speech(&self, audio: &[f32]) -> f32 {
        self.0.speech_ranges(audio).unwrap_or_default().iter().map(|(from, to)| to - from).sum::<usize>() as f32 / RATE
    }
}

/// The audio from the start of a dictation, kept until its language is certain.
#[derive(Default)]
pub struct Heard {
    pub audio: Vec<f32>,
    looked: usize,
}

impl Heard {
    pub fn add(&mut self, audio: &[f32]) {
        self.audio.extend_from_slice(audio);
    }

    /// Whether there is enough to decide on a language.
    pub fn enough(&mut self, detector: &Detector) -> bool {
        if !self.due() {
            return false;
        }
        let speech = detector.speech(&self.audio);
        if speech == 0.0 && self.seconds() > 5.0 {
            // Nobody has said anything yet. The last moment stays, as a word may just be starting.
            self.audio.drain(..self.audio.len() - RATE as usize);
            self.looked = self.audio.len();
        }
        speech >= FIRST
    }

    /// Whether there is enough to be certain.
    pub fn plenty(&mut self, detector: &Detector) -> bool {
        self.due() && (self.seconds() >= LATEST || detector.speech(&self.audio) >= FINAL)
    }

    fn due(&mut self) -> bool {
        let due = self.audio.len() - self.looked >= (EVERY * RATE) as usize;
        if due {
            self.looked = self.audio.len();
        }
        due
    }

    fn seconds(&self) -> f32 {
        self.audio.len() as f32 / RATE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::PACKS;

    fn detector() -> Detector {
        Detector::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/models")).unwrap()
    }

    #[test]
    fn every_language_in_the_catalog_can_be_detected() {
        let known = detector();
        let base = |code: &str| code.split(['-', '_']).next().unwrap().to_lowercase();
        let known: Vec<String> = known.0.languages().iter().map(|l| base(l)).collect();
        let unknown: Vec<&str> =
            PACKS.iter().flat_map(|p| p.languages).map(|l| l.code).filter(|c| !known.contains(&base(c))).collect();
        assert_eq!(unknown, Vec::<&str>::new());
    }

    #[test]
    fn silence_is_not_kept_and_decides_nothing() {
        let detector = detector();
        let mut heard = Heard::default();
        for _ in 0..200 {
            heard.add(&[0.0; 1600]);
            assert!(!heard.enough(&detector));
        }
        assert!(heard.seconds() < 6.0);
        assert_eq!(detector.detect(&heard.audio, &["en", "ar"]), None);
    }
}
