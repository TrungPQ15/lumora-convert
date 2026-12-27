//! Word and PowerPoint store lists as flat paragraphs with a level.

use crate::model::Block;

/// One list paragraph as Office files store it.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub level: usize,
    pub ordered: bool,
    pub start: u64,
    pub blocks: Vec<Block>,
}

/// Turn consecutive list paragraphs into nested lists.
pub fn nest(items: Vec<Item>) -> Vec<Block> {
    let Some(base) = items.iter().map(|item| item.level).min() else {
        return Vec::new();
    };
    let mut lists: Vec<Block> = Vec::new();
    let mut deeper: Vec<Item> = Vec::new();

    for item in items {
        if item.level > base {
            deeper.push(item);
            continue;
        }
        attach(&mut lists, std::mem::take(&mut deeper));
        match lists.last_mut() {
            Some(Block::List { ordered, items, .. }) if *ordered == item.ordered => {
                items.push(item.blocks);
            }
            _ => lists.push(Block::List {
                ordered: item.ordered,
                start: item.start,
                items: vec![item.blocks],
            }),
        }
    }
    attach(&mut lists, deeper);
    lists
}

/// Put nested lists inside the last item, or on their own when a list starts
/// at a deeper level.
fn attach(lists: &mut Vec<Block>, deeper: Vec<Item>) {
    if deeper.is_empty() {
        return;
    }
    let nested = nest(deeper);
    if let Some(Block::List { items, .. }) = lists.last_mut()
        && let Some(last) = items.last_mut()
    {
        last.extend(nested);
    } else {
        lists.extend(nested);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Inline;

    fn item(level: usize, ordered: bool, text: &str) -> Item {
        Item {
            level,
            ordered,
            start: 1,
            blocks: vec![Block::paragraph(vec![Inline::text(text)])],
        }
    }

    #[test]
    fn nests_by_level_and_splits_by_kind() {
        let lists = nest(vec![
            item(0, false, "a"),
            item(1, false, "a.a"),
            item(2, false, "a.a.a"),
            item(0, false, "b"),
            item(0, true, "1"),
        ]);
        assert_eq!(lists.len(), 2);
        let Block::List { items, .. } = &lists[0] else {
            panic!("not a list");
        };
        assert_eq!(items.len(), 2);
        let Block::List { items: inner, .. } = &items[0][1] else {
            panic!("no nested list");
        };
        assert!(matches!(inner[0][1], Block::List { .. }));
    }
}
