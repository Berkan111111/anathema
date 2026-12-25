//! Turkish. The screens are written in English; this turns a line into Turkish as it is painted, so nothing else (the
//! logic, the debug port, the tests) sees another language. A line with no entry stays English.

use std::sync::atomic::{AtomicBool, Ordering};

static TURKISH: AtomicBool = AtomicBool::new(false);
/// English, a tab, Turkish. `{}` marks what changes; the Turkish side refers to those parts as `{0}`, `{1}`, …
const TABLE: &str = include_str!("../assets/tr.tsv");

pub fn turkish() -> bool {
    TURKISH.load(Ordering::Relaxed)
}

pub fn set_turkish(on: bool) {
    TURKISH.store(on, Ordering::Relaxed)
}

pub fn tr(s: &str) -> String {
    if turkish() { translate(s, 0) } else { s.to_string() }
}

/// The parts of `s` that stand where the `{}` of `pattern` are.
fn fill<'a>(pattern: &str, s: &'a str) -> Option<Vec<&'a str>> {
    let mut pieces = pattern.split("{}");
    let mut rest = s.strip_prefix(pieces.next()?)?;
    let pieces: Vec<&str> = pieces.collect();
    let mut found = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let at = match (piece.is_empty(), i + 1 == pieces.len()) {
            (_, true) => rest.ends_with(piece).then(|| rest.len() - piece.len())?,
            (true, false) => return None,
            _ => rest.find(piece)?,
        };
        found.push(&rest[..at]);
        rest = &rest[at + piece.len()..];
    }
    rest.is_empty().then_some(found)
}

fn translate(s: &str, depth: u8) -> String {
    let table = || TABLE.lines().filter_map(|l| l.split_once('\t'));
    if let Some((_, t)) = table().find(|(e, _)| *e == s) {
        return t.to_string();
    }
    if depth > 1 {
        return s.to_string();
    }
    // the most specific pattern wins: the one with the most fixed text
    let best = table()
        .filter(|(e, _)| e.contains("{}") && e.replace("{}", "").chars().filter(|c| c.is_alphabetic()).count() >= 3)
        .filter_map(|(e, t)| fill(e, s).map(|parts| (e.len(), t, parts)))
        // "a and b" joins two names, never two halves of a sentence
        .filter(|(_, t, parts)| *t != "{0} ve {1}" || parts.iter().all(|p| p.len() < 30))
        .max_by_key(|(n, _, _)| *n);
    match best {
        Some((_, t, parts)) => parts.iter().enumerate().fold(t.to_string(), |out, (i, p)| out.replace(&format!("{{{i}}}"), &translate(p, depth + 1))),
        // a row of facts, "model  /  kind  /  state"
        None if s.contains("  /  ") => s.split("  /  ").map(|p| translate(p, depth + 1)).collect::<Vec<_>>().join("  /  "),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_patterns_are_translated_and_the_rest_is_left() {
        assert_eq!(translate("Next", 0), "İleri");
        assert_eq!(translate("Anathema on WDC (sda)", 0), "WDC (sda) üzerindeki Anathema");
        assert_eq!(translate("Step 2 of 5", 0), "Adım 2 / 5");
        assert_eq!(translate("something nobody wrote down", 0), "something nobody wrote down");
    }

    #[test]
    fn every_entry_is_well_formed() {
        for line in TABLE.lines() {
            let (e, t) = line.split_once('\t').unwrap_or_else(|| panic!("no tab: {line}"));
            for i in 0..e.matches("{}").count() {
                assert!(t.contains(&format!("{{{i}}}")), "{line}");
            }
        }
    }
}
