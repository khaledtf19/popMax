/// Selection transitions used by the launcher list.
///
/// The list is always treated as wrapping: moving past the end returns to the
/// first item and moving before the start returns to the last.

pub fn next_index(current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match current {
        Some(ix) if ix + 1 < len => Some(ix + 1),
        _ => Some(0),
    }
}

pub fn previous_index(current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match current {
        Some(0) | None => Some(len - 1),
        Some(ix) => Some(ix - 1),
    }
}

/// Normalise a selection after the visible list changes size.
pub fn clamp_index(current: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        None
    } else {
        current.filter(|&ix| ix < len).or(Some(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_wraps_to_first() {
        assert_eq!(next_index(Some(2), 3), Some(0));
    }

    #[test]
    fn previous_wraps_to_last() {
        assert_eq!(previous_index(Some(0), 3), Some(2));
    }

    #[test]
    fn empty_list_has_no_selection() {
        assert_eq!(next_index(None, 0), None);
        assert_eq!(previous_index(Some(0), 0), None);
        assert_eq!(clamp_index(Some(0), 0), None);
    }

    #[test]
    fn no_selection_starts_at_first_or_last() {
        assert_eq!(next_index(None, 3), Some(0));
        assert_eq!(previous_index(None, 3), Some(2));
    }

    #[test]
    fn clamp_repairs_an_out_of_range_selection() {
        assert_eq!(clamp_index(Some(9), 3), Some(0));
        assert_eq!(clamp_index(Some(1), 3), Some(1));
    }
}
