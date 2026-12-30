//! One recording's text, built up from the recognizer's events.

use serde::Serialize;
use tinyasr::{Event, Word};

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Transcript {
    /// Text that will not change until the recording ends.
    pub settled: String,
    /// The newest words, which may still be corrected. Replaced as a whole.
    pub live: String,
}

impl Transcript {
    pub fn apply(&mut self, events: Vec<Event>) {
        for event in events {
            match event {
                Event::Commit(words) => append(&mut self.settled, &words),
                Event::Replace(words) => {
                    self.settled.clear();
                    append(&mut self.settled, &words);
                }
                Event::Partial { open, tail } => {
                    self.live.clear();
                    append(&mut self.live, &open);
                    append(&mut self.live, &tail);
                }
                Event::Eou { .. } => {}
            }
        }
    }
}

fn append(text: &mut String, words: &[Word]) {
    for word in words {
        if !word.join && !text.is_empty() && !text.ends_with('\n') {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<Word> {
        list.iter().map(|w| Word { text: w.to_string(), start: 0.0, end: 0.0, join: w.starts_with('\n') }).collect()
    }

    #[test]
    fn live_words_are_replaced_and_settled_words_stay() {
        let mut t = Transcript::default();
        t.apply(vec![Event::Partial { open: vec![], tail: words(&["Hello", "word"]) }]);
        assert_eq!((t.settled.as_str(), t.live.as_str()), ("", "Hello word"));
        t.apply(vec![Event::Partial { open: words(&["Hello", "world."]), tail: words(&["How"]) }]);
        assert_eq!(t.live, "Hello world. How");
        t.apply(vec![Event::Commit(words(&["Hello", "world."])), Event::Partial { open: vec![], tail: words(&["How"]) }]);
        assert_eq!((t.settled.as_str(), t.live.as_str()), ("Hello world.", "How"));
    }

    #[test]
    fn paragraphs_start_without_a_space() {
        let mut t = Transcript::default();
        t.apply(vec![Event::Commit(words(&["One.", "Two."])), Event::Replace(words(&["One.", "\n\n", "Two."]))]);
        assert_eq!(t.settled, "One.\n\nTwo.");
    }
}
