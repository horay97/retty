use std::collections::HashSet;
use std::path::PathBuf;

/// A file of the Unicode Character Database pinned in `third_party`.
pub fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("third_party/unicode-17.0.0").join(name)
}

/// The code points whose property in `name` is one of `values`.
pub fn property(name: &str, values: &[&str]) -> HashSet<u32> {
    let text = std::fs::read_to_string(path(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
    let mut points = HashSet::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let mut fields = line.split(';').map(str::trim);
        let (Some(range), Some(value)) = (fields.next(), fields.next()) else { continue };
        if !values.contains(&value) {
            continue;
        }
        let (first, last) = range.split_once("..").unwrap_or((range, range));
        let (first, last) = (u32::from_str_radix(first, 16).unwrap(), u32::from_str_radix(last, 16).unwrap());
        points.extend(first..=last);
    }
    points
}

/// Sorted code points as compact hexadecimal ranges, for failure messages.
pub fn ranges(mut points: Vec<u32>, limit: usize) -> String {
    points.sort_unstable();
    let mut ranges = Vec::new();
    let mut i = 0;
    while i < points.len() {
        let mut j = i;
        while j + 1 < points.len() && points[j + 1] == points[j] + 1 {
            j += 1;
        }
        ranges.push(if i == j { format!("{:X}", points[i]) } else { format!("{:X}..{:X}", points[i], points[j]) });
        i = j + 1;
    }
    let total = ranges.len();
    if total > limit {
        ranges.truncate(limit);
        ranges.push(format!("... {} more ranges", total - limit));
    }
    ranges.join(" ")
}
