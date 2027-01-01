//! What Wren remembers between runs, as plain JSON files in the app's data folder.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::audio::Microphone;
use crate::dictionary::Entry;

/// Older notes are dropped beyond this many.
const NOTES: usize = 500;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub onboarded: bool,
    /// The language to dictate in, or the last one detected: a code from the catalog. Its model may not be here yet.
    pub language: Option<String>,
    /// Detect the language, among those the user speaks.
    pub automatic: bool,
    /// The languages the user speaks. A model may come with others that they do not.
    pub spoken: BTreeSet<String>,
    /// The dialect or script to use, for languages where the user has chosen one.
    pub variants: BTreeMap<String, String>,
    pub shortcut: String,
    /// The microphone to use while it is connected. None for the one chosen in macOS.
    pub microphone: Option<Microphone>,
    pub keep_history: bool,
    pub dictionary: Vec<Entry>,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            onboarded: false,
            language: None,
            automatic: false,
            spoken: BTreeSet::new(),
            variants: BTreeMap::new(),
            shortcut: "Alt+Shift+Space".into(),
            microphone: None,
            keep_history: true,
            dictionary: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    /// When it was said, in milliseconds since 1970.
    pub id: u64,
    pub text: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    pub notes: Vec<Note>, // newest first
    pub words: u64,
    pub seconds: f64,
}

pub struct Store {
    dir: PathBuf,
    settings: Mutex<Settings>,
    history: Mutex<History>,
}

impl Store {
    pub fn open(dir: &Path) -> Store {
        _ = fs::create_dir_all(dir);
        Store {
            settings: Mutex::new(read(&dir.join("settings.json"))),
            history: Mutex::new(read(&dir.join("history.json"))),
            dir: dir.to_owned(),
        }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    pub fn history(&self) -> History {
        self.history.lock().unwrap().clone()
    }

    pub fn change<T>(&self, change: impl FnOnce(&mut Settings) -> T) -> Result<T, String> {
        let mut settings = self.settings.lock().unwrap();
        let result = change(&mut settings);
        write(&self.dir.join("settings.json"), &*settings)?;
        Ok(result)
    }

    pub fn change_history<T>(&self, change: impl FnOnce(&mut History) -> T) -> Result<T, String> {
        let mut history = self.history.lock().unwrap();
        let result = change(&mut history);
        write(&self.dir.join("history.json"), &*history)?;
        Ok(result)
    }

    /// Counts a dictation, and keeps its text unless the user asked not to. Returns whether it is kept.
    pub fn add_note(&self, text: &str, words: u64, seconds: f64) -> Result<bool, String> {
        let keep = self.settings().keep_history;
        self.change_history(|history| {
            history.words += words;
            history.seconds += seconds;
            if keep {
                let newest = history.notes.first().map_or(0, |n| n.id);
                history.notes.insert(0, Note { id: now().max(newest + 1), text: text.into() });
                history.notes.truncate(NOTES);
            }
            keep
        })
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as u64)
}

fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(bytes) = fs::read(path) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|e| {
        // Set aside, not written over.
        eprintln!("{} cannot be read: {e}", path.display());
        _ = fs::rename(path, path.with_extension(format!("{}.damaged", now())));
        T::default()
    })
}

fn write(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let partial = path.with_extension("part");
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    fs::write(&partial, bytes)
        .and_then(|()| fs::rename(&partial, path))
        .map_err(|e| format!("Your changes could not be saved: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wren-store-{}-{name}", std::process::id()));
        _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn changes_are_there_the_next_time() {
        let dir = folder("kept");
        let store = Store::open(&dir);
        store.change(|s| s.language = Some("en".into())).unwrap();
        assert!(store.add_note("Hello there.", 2, 1.5).unwrap());
        store.change(|s| s.keep_history = false).unwrap();
        assert!(!store.add_note("A secret.", 2, 1.0).unwrap());
        let again = Store::open(&dir);
        assert_eq!(again.settings().language.as_deref(), Some("en"));
        let history = again.history();
        assert_eq!((history.notes.len(), history.words, history.seconds), (1, 4, 2.5));
        assert!(!fs::read_to_string(dir.join("history.json")).unwrap().contains("secret"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let dir = folder("damaged");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("settings.json"), "{ not json").unwrap();
        assert!(!Store::open(&dir).settings().onboarded);
        assert!(fs::read_dir(&dir).unwrap().flatten().any(|f| f.path().extension().unwrap() == "damaged"));
        fs::remove_dir_all(dir).unwrap();
    }
}
