use std::cmp::Reverse;

use nucleo_matcher::{
    Config, Matcher, Utf32String,
    pattern::{CaseMatching, Normalization, Pattern},
};

use crate::types::Item;

/// Single-threaded fuzzy matcher backed by `nucleo-matcher`.
///
/// Reuses the matcher's internal scratch slab (~135 KB) and result buffers
/// across queries and resets, avoiding the per-core worker threadpools and
/// `tick()` polling loop of full `nucleo`. Works identically on desktop and
/// WASM.
pub struct SearchEngine {
    matcher: Matcher,
    pattern: Pattern,
    haystacks: Vec<Utf32String>,
    scored: Vec<(usize, u32)>,
    matches: Vec<usize>,
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchEngine {
    pub fn new() -> Self {
        Self {
            matcher: Matcher::new(Config::DEFAULT),
            pattern: Pattern::default(),
            haystacks: Vec::new(),
            scored: Vec::new(),
            matches: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.haystacks.clear();
        self.scored.clear();
        self.matches.clear();
    }

    pub fn add(&mut self, items: &[Item]) {
        self.haystacks.reserve(items.len());
        for item in items {
            self.haystacks.push(Utf32String::from(item.name.as_str()));
        }
    }

    pub fn search(&mut self, query: &str) {
        self.pattern
            .reparse(query, CaseMatching::Ignore, Normalization::Smart);
        self.matches.clear();

        if self.pattern.atoms.is_empty() {
            self.matches.extend(0..self.haystacks.len());
            return;
        }

        self.scored.clear();
        for (idx, haystack) in self.haystacks.iter().enumerate() {
            if let Some(score) = self.pattern.score(haystack.slice(..), &mut self.matcher) {
                self.scored.push((idx, score));
            }
        }

        self.scored
            .sort_unstable_by_key(|&(idx, score)| (Reverse(score), self.haystacks[idx].len(), idx));
        self.matches.extend(self.scored.iter().map(|&(idx, _)| idx));
    }

    pub fn results(&self) -> Vec<usize> {
        self.matches.clone()
    }

    pub fn results_slice(&self) -> &[usize] {
        &self.matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<Item> {
        vec![
            Item::app("1", "Google Chrome"),
            Item::app("2", "Zen Browser"),
            Item::app("3", "Obsidian"),
            Item::app("4", "Visual Studio Code"),
        ]
    }

    #[test]
    fn empty_query_matches_everything() {
        let mut engine = SearchEngine::new();
        engine.add(&items());
        engine.search("");
        assert_eq!(engine.results(), vec![0, 1, 2, 3]);
    }

    #[test]
    fn matches_subsequence_case_insensitively() {
        let mut engine = SearchEngine::new();
        engine.add(&items());
        engine.search("zen");
        assert!(engine.results().contains(&1));
    }

    #[test]
    fn ranks_better_matches_first() {
        let mut engine = SearchEngine::new();
        engine.add(&[
            Item::app("1", "My Code Editor Helper"),
            Item::app("2", "Code"),
        ]);
        engine.search("code");
        assert_eq!(engine.results()[0], 1);
    }

    #[test]
    fn no_match_returns_empty() {
        let mut engine = SearchEngine::new();
        engine.add(&items());
        engine.search("zzzznotfound");
        assert!(engine.results().is_empty());
    }

    #[test]
    fn clear_removes_all_items() {
        let mut engine = SearchEngine::new();
        engine.add(&items());
        engine.clear();
        engine.search("chrome");
        assert!(engine.results().is_empty());
    }
}
