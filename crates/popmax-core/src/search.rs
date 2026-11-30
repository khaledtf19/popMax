use crate::types::Item;

#[cfg(not(target_family = "wasm"))]
mod backend {
    use std::sync::Arc;

    use nucleo::{
        Config, Nucleo,
        pattern::{CaseMatching, Normalization},
    };

    use super::Item;

    pub struct Engine {
        nucleo: Nucleo<(usize, String)>,
    }

    impl Default for Engine {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Engine {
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
            self.nucleo.pattern.reparse(
                0,
                query,
                CaseMatching::Ignore,
                Normalization::Smart,
                false,
            );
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
}

#[cfg(target_family = "wasm")]
mod backend {
    use super::Item;

    /// Browsers cannot spawn OS threads, so use a simple case-insensitive
    /// subsequence matcher instead of nucleo's threadpool.
    pub struct Engine {
        entries: Vec<(usize, String)>,
        matches: Vec<usize>,
    }

    impl Default for Engine {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Engine {
        pub fn new() -> Self {
            Self {
                entries: Vec::new(),
                matches: Vec::new(),
            }
        }

        pub fn clear(&mut self) {
            self.entries.clear();
            self.matches.clear();
        }

        pub fn add(&mut self, items: &[Item]) {
            for (index, item) in items.iter().enumerate() {
                self.entries.push((index, item.name.clone()));
            }
        }

        pub fn search(&mut self, query: &str) {
            let needle: String = query.chars().filter(|c| !c.is_whitespace()).collect();
            self.matches = if needle.is_empty() {
                self.entries.iter().map(|(index, _)| *index).collect()
            } else {
                let needle = needle.to_lowercase();
                self.entries
                    .iter()
                    .filter(|(_, name)| is_subsequence(&needle, &name.to_lowercase()))
                    .map(|(index, _)| *index)
                    .collect()
            };
        }

        pub fn results(&self) -> Vec<usize> {
            self.matches.clone()
        }
    }

    fn is_subsequence(needle: &str, haystack: &str) -> bool {
        let mut haystack = haystack.chars();
        needle.chars().all(|c| haystack.any(|h| h == c))
    }
}

pub use backend::Engine as SearchEngine;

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
