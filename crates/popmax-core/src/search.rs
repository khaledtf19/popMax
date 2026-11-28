use std::sync::Arc;

use nucleo::{
    Config, Nucleo,
    pattern::{CaseMatching, Normalization},
};

use crate::types::Item;

/// Fuzzy matcher over item names. Platform-independent; item indices are
/// relative to the slice passed to `add`.
pub struct SearchEngine {
    nucleo: Nucleo<(usize, String)>,
}

impl Default for SearchEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SearchEngine {
    pub fn new() -> Self {
        Self {
            nucleo: Nucleo::new(Config::DEFAULT, Arc::new(|| {}), None, 1),
        }
    }

    pub fn clear(&mut self) {
        self.nucleo = Nucleo::new(Config::DEFAULT, Arc::new(|| {}), None, 1);
    }

    pub fn add(&mut self, items: &[Item]) {
        let injector = self.nucleo.injector();
        for (i, item) in items.iter().enumerate() {
            injector.push((i, item.name.clone()), |(_, name), columns| {
                columns[0] = name.clone().into();
            });
        }
    }

    pub fn search(&mut self, query: &str) {
        self.nucleo
            .pattern
            .reparse(0, query, CaseMatching::Ignore, Normalization::Smart, false);
        loop {
            let status = self.nucleo.tick(10);
            if !status.running {
                break;
            }
        }
    }

    pub fn results(&self) -> Vec<usize> {
        self.nucleo
            .snapshot()
            .matched_items(0..)
            .map(|item| item.data.0)
            .collect()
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
        assert_eq!(engine.results().len(), 4);
    }

    #[test]
    fn matches_subsequence_case_insensitively() {
        let mut engine = SearchEngine::new();
        engine.add(&items());
        engine.search("zen");
        assert!(engine.results().contains(&1));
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
