//! The user's own words: names spelled their way, and short forms written out.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: u64,
    /// What is said, when it differs from what to write.
    #[serde(default)]
    pub heard: Option<String>,
    pub write: String,
}

impl Entry {
    /// What to listen for.
    pub fn spoken(&self) -> &str {
        self.heard.as_deref().unwrap_or(&self.write)
    }
}

/// Writes every entry found in `text` the way the user wants it. Whole words only, in any case.
pub fn apply(entries: &[Entry], text: &str) -> String {
    let mut entries: Vec<(Vec<char>, &Entry)> =
        entries.iter().map(|e| (e.spoken().chars().collect::<Vec<_>>(), e)).filter(|(s, _)| !s.is_empty()).collect();
    entries.sort_by_key(|(spoken, _)| std::cmp::Reverse(spoken.len()));

    let text: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut at = 0;
    'next: while at < text.len() {
        for (spoken, entry) in &entries {
            let end = at + spoken.len();
            if end <= text.len()
                && spoken.iter().zip(&text[at..end]).all(|(&a, &b)| same(a, b))
                && (at == 0 || !one_word(text[at - 1], text[at]))
                && (end == text.len() || !one_word(text[end - 1], text[end]))
            {
                out.push_str(&written(entry, text[at]));
                at = end;
                continue 'next;
            }
        }
        out.push(text[at]);
        at += 1;
    }
    out
}

fn same(a: char, b: char) -> bool {
    a == b || a.to_lowercase().eq(b.to_lowercase()) || (a.is_whitespace() && b.is_whitespace())
}

/// Whether two neighbouring characters belong to the same word.
fn one_word(a: char, b: char) -> bool {
    let spaceless = |c: char| {
        matches!(c, '\u{0E00}'..='\u{0EFF}' | '\u{1000}'..='\u{109F}' | '\u{1780}'..='\u{17FF}'
            | '\u{3040}'..='\u{30FF}' | '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}')
    };
    a.is_alphanumeric() && b.is_alphanumeric() && !spaceless(a) && !spaceless(b)
}

/// A written-out short form gets a capital where the short form had one, as at the start of a sentence.
fn written(entry: &Entry, first: char) -> String {
    let heard_lower = entry.heard.as_ref().and_then(|h| h.chars().next()).is_some_and(char::is_lowercase);
    let mut chars = entry.write.chars();
    match chars.next() {
        Some(c) if heard_lower && first.is_uppercase() => c.to_uppercase().chain(chars).collect(),
        _ => entry.write.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(entries: &[(&str, &str)], text: &str, want: &str) {
        let entries: Vec<Entry> = entries
            .iter()
            .map(|(heard, write)| Entry {
                id: 0,
                heard: (!heard.is_empty()).then(|| heard.to_string()),
                write: write.to_string(),
            })
            .collect();
        assert_eq!(apply(&entries, text), want);
    }

    #[test]
    fn names_get_their_spelling() {
        check(&[("", "GitHub")], "Push it to github, then Github's page.", "Push it to GitHub, then GitHub's page.");
        check(&[("", "iPhone")], "Iphone users", "iPhone users");
    }

    #[test]
    fn only_whole_words_change() {
        check(&[("cat", "dog")], "Cat, concatenate, cats, cat", "Dog, concatenate, cats, dog");
    }

    #[test]
    fn short_forms_are_written_out() {
        check(&[("btw", "by the way")], "Btw, it works. I said btw.", "By the way, it works. I said by the way.");
        check(&[("my email", "sam@example.com")], "Write to my email.", "Write to sam@example.com.");
    }

    #[test]
    fn the_longest_entry_wins_and_results_are_left_alone() {
        check(&[("new", "old"), ("new york", "NYC")], "new york is new", "NYC is old");
        check(&[("a", "b"), ("b", "a")], "a b", "b a");
    }

    #[test]
    fn languages_without_spaces_and_other_scripts() {
        check(&[("微信", "WeChat")], "我用微信聊天", "我用WeChat聊天");
        check(&[("ПРИВЕТ", "Здравствуйте")], "привет, мир", "Здравствуйте, мир");
        check(&[("عبد الرحمن", "Abdelrhman")], "اسمي عبد الرحمن.", "اسمي Abdelrhman.");
    }
}
