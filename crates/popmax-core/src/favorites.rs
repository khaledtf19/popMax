use crate::types::Item;

pub const MAX_FAVORITES: usize = 6;

/// Pure favorite collection. Persistence and UI notifications stay in the
/// platform/UI layers.
#[derive(Debug, Default)]
pub struct Favorites {
    items: Vec<Item>,
}

impl Favorites {
    pub fn new(items: Vec<Item>) -> Self {
        let mut favorites = Self::default();
        for item in items {
            favorites.add(item);
        }
        favorites
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn ids(&self) -> Vec<String> {
        self.items.iter().map(|item| item.id.clone()).collect()
    }

    pub fn is_favorite(&self, id: &str) -> bool {
        self.items.iter().any(|item| item.id == id)
    }

    /// Adds an item and returns whether the collection changed.
    pub fn add(&mut self, item: Item) -> bool {
        if self.items.len() >= MAX_FAVORITES || self.is_favorite(&item.id) {
            return false;
        }
        self.items.push(item);
        true
    }

    /// Removes an item by id and returns whether the collection changed.
    pub fn remove(&mut self, id: &str) -> bool {
        let before = self.items.len();
        self.items.retain(|item| item.id != id);
        self.items.len() != before
    }

    pub fn toggle(&mut self, item: Item) -> bool {
        if self.is_favorite(&item.id) {
            self.remove(&item.id)
        } else {
            self.add(item)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_and_removes_by_id() {
        let mut favorites = Favorites::default();
        assert!(favorites.add(Item::app("a", "A")));
        assert!(favorites.is_favorite("a"));
        assert!(favorites.remove("a"));
        assert!(!favorites.is_favorite("a"));
    }

    #[test]
    fn duplicate_add_is_ignored() {
        let mut favorites = Favorites::default();
        assert!(favorites.add(Item::app("a", "A")));
        assert!(!favorites.add(Item::app("a", "A")));
        assert_eq!(favorites.items().len(), 1);
    }

    #[test]
    fn respects_the_six_item_limit() {
        let mut favorites = Favorites::default();
        for i in 0..MAX_FAVORITES {
            assert!(favorites.add(Item::app(i.to_string(), format!("App {i}"))));
        }
        assert!(!favorites.add(Item::app("seventh", "Seventh")));
        assert_eq!(favorites.items().len(), MAX_FAVORITES);
    }

    #[test]
    fn toggle_switches_state() {
        let mut favorites = Favorites::default();
        assert!(favorites.toggle(Item::app("a", "A")));
        assert!(favorites.toggle(Item::app("a", "A")));
        assert!(favorites.items().is_empty());
    }
}
