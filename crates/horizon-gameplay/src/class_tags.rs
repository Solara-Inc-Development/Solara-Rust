//! Class membership derived from the first state of each registered block.
use horizon_world::level::classes::Class;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

/// Nested recipe ingredients can reference a generated class tag.
pub fn refers_to_class(value: &Value, prefix: &str) -> bool {
    let mut stack = vec![value];
    while let Some(current) = stack.pop() {
        match current {
            Value::String(text) if text.trim_start_matches('#').starts_with(prefix) => {
                return true;
            }
            Value::Array(values) => stack.extend(values.iter()),
            Value::Object(entries) => stack.extend(entries.values()),
            _ => {}
        }
    }
    false
}

/// Start each class empty, including those with no blocks. State properties
/// cannot change class membership, so visit a block's inheritance chain once.
pub fn add_memberships<'a>(
    tags: &mut HashMap<String, HashSet<String>>,
    states: impl IntoIterator<Item = (&'a str, impl IntoIterator<Item = &'a str>)>,
) {
    for class in Class::ALL {
        tags.insert(class.tag().to_owned(), HashSet::new());
    }
    let mut seen = HashSet::new();
    for (block, chain) in states {
        if !seen.insert(block) {
            continue;
        }
        for name in chain {
            if let Some(class) = Class::from_java(name)
                && let Some(set) = tags.get_mut(class.tag())
            {
                set.insert(block.to_owned());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refers_to_class_handles_deep_nesting_iteratively() {
        let mut val = Value::String("#solara:leaves".into());
        for _ in 0..512 {
            val = Value::Array(vec![val]);
        }
        assert!(refers_to_class(&val, "solara:"));
        assert!(!refers_to_class(&val, "other:"));
    }
}
