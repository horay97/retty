//! Reading settings so that a wrong value costs only itself: each value is
//! checked on its own, and one that is unknown or invalid is reported and
//! left as it was.

use serde::Serialize;
use serde::de::DeserializeOwned;
use toml::{Table, Value};

/// `T` from `input` over `base`, with a problem for each value left out.
pub(crate) fn read_over<T: Serialize + DeserializeOwned>(base: &T, input: &Table, problems: &mut Vec<String>) -> T {
    let mut root = Table::try_from(base).expect("settings serialize to a table");
    let mut leaves = Vec::new();
    collect(&root, input, &mut Vec::new(), &mut leaves);
    for (path, value) in leaves {
        let mut candidate = root.clone();
        set(&mut candidate, &path, value.clone());
        match T::deserialize(Value::Table(candidate.clone())) {
            Ok(_) => root = candidate,
            Err(error) if error.message().starts_with("unknown field") => {
                problems.push(format!("{}: unknown setting", path.join(".")));
            }
            Err(error) => problems.push(format!("{}: {}", path.join("."), error.message())),
        }
    }
    T::deserialize(Value::Table(root)).expect("only accepted values were merged")
}

/// `T` from `input` over `T::default()`.
pub(crate) fn read<T: Serialize + DeserializeOwned + Default>(input: &Table, problems: &mut Vec<String>) -> T {
    read_over(&T::default(), input, problems)
}

/// The values in `input` by path, down to the tables `base` has.
fn collect(base: &Table, input: &Table, path: &mut Vec<String>, leaves: &mut Vec<(Vec<String>, Value)>) {
    for (key, value) in input {
        path.push(key.clone());
        match (base.get(key), value) {
            (Some(Value::Table(inner)), Value::Table(values)) => collect(inner, values, path, leaves),
            _ => leaves.push((path.clone(), value.clone())),
        }
        path.pop();
    }
}

fn set(root: &mut Table, path: &[String], value: Value) {
    let (key, parents) = path.split_last().expect("a path has a key");
    let mut table = root;
    for parent in parents {
        table = table
            .entry(parent.clone())
            .or_insert_with(|| Value::Table(Table::new()))
            .as_table_mut()
            .expect("a parent of a value is a table");
    }
    table.insert(key.clone(), value);
}
